//! Read Microsoft's most recent *formal* result or request exactly one
//! formal run. No command line, path or assessment options enter the worker.
mod conditions;

use crate::{
    benchmark::{Report, Score, Stamp},
    model::{AdminTask, Level, Progress, ResultSet},
};
use ::windows::Win32::{
    System::{
        AssessmentTool::*,
        Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
        Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS},
    },
    UI::WindowsAndMessaging::{GetSystemMetrics, SM_REMOTESESSION},
};
use std::{
    sync::{
        Arc, OnceLock,
        atomic::{AtomicU32, Ordering},
    },
    time::{Duration, Instant},
};
use windows_core::{BSTR, HRESULT, PCWSTR, implement};

const UNAVAILABLE: &str =
    "WinSAT n’est pas disponible sur ce système. Aucun composant à installer depuis Sentinel.";
const MISSING: &str = "Aucun bilan formel exploitable. Lancez le test sur un PC compatible.";
const UNCERTAIN: &str = "Date du bilan WinSAT indisponible ou incohérente.";

fn query() -> Result<IQueryRecentWinSATAssessment, &'static str> {
    unsafe { CoCreateInstance(&CQueryWinSAT, None, CLSCTX_INPROC_SERVER) }.map_err(|_| UNAVAILABLE)
}

fn stamp(q: &IQueryRecentWinSATAssessment) -> Option<Stamp> {
    // Win32_WinSAT.TimeTaken is a selector, not the assessment time.
    unsafe {
        let nodes = q
            .get_XML(
                &BSTR::from("WinSAT/SystemEnvironment/ExecDateTOD"),
                &BSTR::new(),
            )
            .ok()?;
        if nodes.length().ok()? != 1 {
            return None;
        }
        let text = nodes.nextNode().ok()?.text().ok()?;
        Stamp::parse(&text.to_string())
    }
}

fn latest() -> Result<Report, &'static str> {
    let q = query()?;
    let before = stamp(&q);
    let info = unsafe { q.Info() }.map_err(|_| MISSING)?;
    match unsafe { info.AssessmentState() }.map_err(|_| MISSING)? {
        WINSAT_ASSESSMENT_STATE_VALID => {}
        WINSAT_ASSESSMENT_STATE_INCOHERENT_WITH_HARDWARE => {
            return Err("Le matériel a changé depuis le bilan. Lancez un nouveau test.");
        }
        _ => return Err(MISSING),
    }
    let when = before.ok_or(UNCERTAIN)?;
    let score = |kind| unsafe {
        info.GetAssessmentInfo(kind)
            .ok()?
            .Score()
            .ok()
            .and_then(Score::parse)
    };
    let scores = [
        unsafe { info.SystemRating() }.ok().and_then(Score::parse),
        score(WINSAT_ASSESSMENT_CPU),
        score(WINSAT_ASSESSMENT_MEMORY),
        score(WINSAT_ASSESSMENT_DISK),
        score(WINSAT_ASSESSMENT_GRAPHICS),
    ];
    if stamp(&query()?) != Some(when) {
        return Err(UNCERTAIN);
    }
    Ok(Report { when, scores })
}

pub(super) fn read(out: &mut ResultSet) -> Result<(), String> {
    let report = latest()?;
    if report.complete() {
        out.push(
            Level::Info,
            "Consultation seule",
            "Ce bilan Windows n’est pas ajouté à vos mesures.",
        );
    } else {
        out.push(
            Level::Warning,
            "Bilan incomplet",
            "Les valeurs manquantes ne sont ni estimées ni remplacées par zéro.",
        );
    }
    out.winsat = Some(report);
    Ok(())
}

fn check_pc() -> Result<(), &'static str> {
    if !super::system_dir().is_ok_and(|dir| dir.join("WinSAT.exe").is_file()) {
        return Err(UNAVAILABLE);
    }
    if unsafe { GetSystemMetrics(SM_REMOTESESSION) } != 0 {
        return Err(
            "Ouvrez une session locale. WinSAT ne prend pas en charge le Bureau à distance.",
        );
    }
    if !plugged_in() {
        return Err("Branchez le PC sur secteur et vérifiez l’alimentation avant le test.");
    }
    Ok(())
}

fn plugged_in() -> bool {
    let mut power = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut power) }.is_ok() && power.ACLineStatus == 1
}

#[derive(Default)]
struct Status {
    percent: AtomicU32,
    completed: OnceLock<i32>,
}

#[implement(IWinSATInitiateEvents)]
struct Events(Arc<Status>);

#[allow(non_snake_case)]
impl IWinSATInitiateEvents_Impl for Events_Impl {
    fn WinSATComplete(&self, result: HRESULT, _: &PCWSTR) -> windows_core::Result<()> {
        let _ = self.0.completed.set(result.0);
        Ok(())
    }
    fn WinSATUpdate(&self, current: u32, total: u32, _: &PCWSTR) -> windows_core::Result<()> {
        if total > 0 && current <= total {
            let pct = (100 * u64::from(current) / u64::from(total)) as u32;
            self.0.percent.fetch_max(pct.min(99), Ordering::Relaxed);
        }
        Ok(())
    }
}

fn completed(code: i32) -> Result<(), &'static str> {
    // InitiateFormalAssessment returning S_OK only means "started".
    match code as u32 {
        0x00040033 => Ok(()),
        0x80040034 => Err("Essai perturbé par une autre tâche. Fermez les applications lourdes."),
        0x80040036 => Err("Essai annulé. Aucune mesure ajoutée."),
        0x80040038 => Err("Accès refusé par Windows. Aucun essai enregistré."),
        0x80040039 => Err("Une autre évaluation WinSAT est en cours."),
        _ => Err("Windows n’a pas confirmé la réussite du test. Aucun essai enregistré."),
    }
}

fn now() -> Result<Stamp, &'static str> {
    time::OffsetDateTime::now_local()
        .map(Stamp::local)
        .map_err(|_| UNCERTAIN)
}

fn wait_for_result(
    api: &IInitiateWinSATAssessment,
    status: &Status,
    clock: Instant,
    progress: &Progress,
) -> Result<(), &'static str> {
    use ::windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, TranslateMessage,
    };
    let mut last = 0;
    let mut stopping = None;
    loop {
        // Also service COM when called directly from an STA worker. This
        // never pumps the UI thread; the helper may instead be in the MTA.
        let mut msg = MSG::default();
        for _ in 0..32 {
            unsafe {
                if !PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    break;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if let Some((since, reason)) = stopping {
            if status.completed.get().is_some()
                || clock.elapsed() >= since + Duration::from_secs(15)
            {
                return Err(reason);
            }
        } else if !plugged_in() || clock.elapsed() >= Duration::from_secs(1200) {
            let reason = if !plugged_in() {
                "Alimentation interrompue. Mesure écartée."
            } else {
                "Délai de 20 minutes dépassé. Mesure écartée."
            };
            if status.completed.get().is_some() || unsafe { api.CancelAssessment() }.is_err() {
                return Err(reason);
            }
            stopping = Some((clock.elapsed(), reason));
            progress("Arrêt du test demandé à Windows…".into());
        } else if let Some(&code) = status.completed.get() {
            return completed(code);
        } else {
            let pct = status.percent.load(Ordering::Relaxed);
            if pct > last {
                progress(format!("Test WinSAT en cours · {pct} %"));
                last = pct;
            }
        }
        std::thread::sleep(Duration::from_millis(150));
    }
}

pub(super) fn formal(out: &mut ResultSet, progress: &Progress) -> Result<(), String> {
    // CI only exercises the parser, state transitions and synthetic callbacks.
    if cfg!(test) || !unsafe { ::windows::Win32::UI::Shell::IsUserAnAdmin() }.as_bool() {
        return Err("Une session administrateur Sentinel est nécessaire.".into());
    }
    check_pc()?;
    if super::updates::pending().map_err(|_| "Redémarrage en attente impossible à vérifier.")? {
        out.restart = true;
        return Err("Redémarrez d’abord Windows pour terminer les mises à jour.".into());
    }
    let previous = stamp(&query()?);
    let api: IInitiateWinSATAssessment =
        unsafe { CoCreateInstance(&CInitiateWinSAT, None, CLSCTX_INPROC_SERVER) }
            .map_err(|_| UNAVAILABLE)?;
    let status = Arc::new(Status::default());
    let events: IWinSATInitiateEvents = Events(status.clone()).into();
    progress("Démarrage de l’évaluation formelle WinSAT…".into());
    let start = now()?;
    let clock = Instant::now();
    if let Err(error) = unsafe { api.InitiateFormalAssessment(&events, None) } {
        return Err(completed(error.code().0)
            .err()
            .unwrap_or(UNAVAILABLE)
            .into());
    }
    wait_for_result(&api, &status, clock, progress)?;
    let end = now()?;
    let elapsed = clock.elapsed().as_millis() as i64;
    progress("Vérification de la date et des résultats…".into());
    let report = latest()?;
    report.check_new(previous, start, end, elapsed)?;
    out.winsat = Some(report);
    Ok(())
}

pub(super) fn measure(
    work: &crate::benchmark::Work,
    progress: &Progress,
) -> Result<ResultSet, String> {
    check_pc()?;
    progress("Vérification du profil et de la charge du PC…".into());
    let before = conditions::collect();
    work.preflight(now()?, &before)?;
    let mut out = super::elevation::run(&AdminTask::Benchmark, progress)?;
    if out.level() < Level::Error && out.winsat.is_some() {
        progress("Vérification des conditions de mesure…".into());
        if !plugged_in() || !conditions::unchanged(&before) {
            out.winsat = None;
            out.error(
                "Mesure écartée",
                "Alimentation, profil ou matériel modifié pendant la mesure. Recommencez dans des conditions stables.",
            );
        } else {
            out.measured = Some(Box::new(before));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "Read Windows context and an existing report only. Never start WinSAT."]
    fn live_read_only() {
        use crate::{model::Job, windows};

        // Exercise the same dispatcher as the UI. Server and fresh client
        // images often have no WinSAT component or no formal report.
        let previous = windows::execute(&Job::ReadBenchmark, &|_| {});
        match previous {
            Ok(out) => {
                assert!(out.winsat.is_some());
                assert!(out.measured.is_none() && out.benchmark.is_none());
                println!("WinSAT: existing report, read only");
            }
            Err(reason) if reason == MISSING || reason == UNAVAILABLE => {
                println!("WinSAT: no component or no usable formal report");
            }
            Err(reason) => panic!("Unexpected report status: {reason}"),
        }
        let _com = windows::Apartment::new(windows::COINIT_APARTMENTTHREADED).unwrap();
        let initial = conditions::collect();
        let ctx = &initial.context;
        assert!(ctx.build.is_some() && ctx.cpu.is_some());
        assert!(ctx.load.is_none_or(|n| n <= 100));
        assert!(ctx.disk_key.is_none() || ctx.disk.is_some());
        assert!(ctx.drivers.is_none() || ctx.graphics.is_some());
        assert!(ctx.scheme.is_some() || ctx.reason(ctx, 0).is_some());
        // Do not log the hardware labels, settings, scores or identifiers.
        println!(
            "Context present: load={} power={} RAM={} disk={} graphics={} stable={}",
            ctx.load.is_some(),
            ctx.scheme.is_some(),
            ctx.memory.is_some(),
            ctx.disk.is_some(),
            ctx.graphics.is_some(),
            conditions::unchanged(&initial)
        );
    }

    #[test]
    fn only_the_documented_completion_code_counts() {
        for code in [
            0,
            1,
            0x80040034,
            0x80040035,
            0x80040036,
            0x80040038,
            0x80040039,
            u32::MAX,
        ] {
            assert!(completed(code as i32).is_err());
        }
        assert_eq!(completed(0x40033), Ok(()));
    }

    #[test]
    fn callbacks_are_bounded_and_first_completion_wins() {
        let status = Arc::new(Status::default());
        let events: IWinSATInitiateEvents = Events(status.clone()).into();
        unsafe {
            for (cur, total) in [(1, 0), (5, 4), (5, 10), (1, 10)] {
                events.WinSATUpdate(cur, total, PCWSTR::null()).unwrap();
            }
            assert_eq!(status.percent.load(Ordering::Relaxed), 50);
            events
                .WinSATUpdate(u32::MAX, u32::MAX, PCWSTR::null())
                .unwrap();
            assert_eq!(status.percent.load(Ordering::Relaxed), 99);
            events.WinSATComplete(HRESULT(-1), PCWSTR::null()).unwrap();
            events
                .WinSATComplete(HRESULT(0x40033), PCWSTR::null())
                .unwrap();
        }
        assert_eq!(status.completed.get(), Some(&-1));
    }
}
