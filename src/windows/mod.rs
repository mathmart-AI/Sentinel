//! Windows APIs live here. Each operation runs on a dedicated worker thread.
#[cfg(not(test))]
pub(crate) mod appearance;
pub(crate) mod apps;
#[cfg(not(feature = "store"))]
mod benchmark;
#[cfg(not(feature = "store"))]
mod connectivity;
mod drivers;
mod elevation;
mod events;
#[cfg(not(any(test, feature = "store")))]
pub(crate) use events::timeline_events;
mod feed;
mod games;
mod http;
mod inventory;
pub(crate) mod monitor;
mod optimization;
pub(crate) use optimization::profile_interrupted;
mod protection;
mod registry;
pub(crate) use registry::options;
#[cfg(not(test))]
pub(crate) use registry::save_options;
#[cfg(all(not(test), not(feature = "store")))]
pub(crate) use registry::{save_reminder, save_watch, watch_settings};
mod relaunch;
mod release;
#[cfg(not(feature = "store"))]
pub(crate) mod tray;
pub(crate) use relaunch::relaunch;
#[cfg(not(test))]
pub(crate) use release::latest as latest_release;
mod servicing;
mod startup;
pub(crate) mod storage;
#[cfg(test)]
mod tests;
mod trust;
mod updates;
mod vendor;
mod winget;

pub(crate) fn catalog_status(force: bool) -> String {
    feed::status(force)
}

use crate::{
    cleanup,
    model::{AdminTask, Job, Level, Progress, ResultSet},
    profiles::{self, Backend},
};
use ::windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE},
        System::{
            Com::*,
            LibraryLoader::{LOAD_LIBRARY_SEARCH_DEFAULT_DIRS, SetDefaultDllDirectories},
            SystemInformation::GetSystemDirectoryW,
            Threading::CreateMutexW,
        },
        UI::{
            Shell::{
                FOLDERID_LocalAppData, KF_FLAG_DEFAULT, KF_FLAG_NO_PACKAGE_REDIRECTION,
                KNOWN_FOLDER_FLAG, SHGetKnownFolderPath, ShellExecuteW,
            },
            WindowsAndMessaging::{MB_ICONERROR, MessageBoxW, SW_SHOWNORMAL},
        },
    },
    core::{GUID, HSTRING, PCWSTR, w},
};
use std::{path::PathBuf, time::SystemTime};

pub(super) fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

struct Apartment;
impl Apartment {
    fn new(model: COINIT) -> Result<Self, String> {
        // SAFETY: this is a fresh thread and the guard balances successful calls.
        unsafe {
            CoInitializeEx(None, model).ok().map_err(err)?;
        }
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe {
            CoUninitialize();
        }
    }
}

pub struct Lock(HANDLE);
impl Drop for Lock {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

pub fn setup() -> Result<(), String> {
    unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_DEFAULT_DIRS).map_err(err) }
}

pub fn single_instance() -> Result<Lock, String> {
    if crate::store::ENABLED {
        return lock(w!("Local\\SentinelMaintenance-Store"));
    }
    lock(w!("Local\\SentinelMaintenance5-Desktop"))
}

fn lock(name: PCWSTR) -> Result<Lock, String> {
    // SAFETY: the name is a static UTF-16 string. A guard owns the handle.
    unsafe {
        let handle = Lock(CreateMutexW(None, false, name).map_err(err)?);
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Err("Sentinel est déjà en cours d’exécution.".into());
        }
        Ok(handle)
    }
}

pub fn show_error(message: &str) {
    unsafe {
        MessageBoxW(None, &HSTRING::from(message), w!("Sentinel"), MB_ICONERROR);
    }
}

fn known_folder(id: &GUID) -> Result<PathBuf, String> {
    folder_path(id, KF_FLAG_DEFAULT)
}

fn folder_path(id: &GUID, flags: KNOWN_FOLDER_FLAG) -> Result<PathBuf, String> {
    unsafe {
        let raw = SHGetKnownFolderPath(id, flags, None).map_err(err)?;
        let value = raw.to_string().map(PathBuf::from).map_err(err);
        CoTaskMemFree(Some(raw.0.cast()));
        value
    }
}
pub fn local() -> Result<PathBuf, String> {
    known_folder(&FOLDERID_LocalAppData)
}

fn system_dir() -> Result<PathBuf, String> {
    let mut buffer = [0; 512];
    let len = unsafe { GetSystemDirectoryW(Some(&mut buffer)) } as usize;
    if len == 0 || len >= buffer.len() {
        return Err("Dossier système introuvable.".into());
    }
    Ok(PathBuf::from(
        String::from_utf16(&buffer[..len]).map_err(err)?,
    ))
}

pub fn open(target: crate::Destination) -> Result<(), String> {
    use crate::Destination::*;
    if crate::store::ENABLED && !matches!(target, Defender | Privacy | Support) {
        return Err(crate::store::READ_ONLY.into());
    }
    let path = match target {
        Privacy => "https://github.com/mathmart-AI/Sentinel/blob/main/PRIVACY.md".into(),
        Support => "https://github.com/mathmart-AI/Sentinel/blob/main/SUPPORT.md".into(),
        EventViewer | DeviceManager | Reliability => {
            let system = system_dir()?;
            let (name, arg) = if target == Reliability {
                ("perfmon.exe", PathBuf::from("/rel"))
            } else if target == DeviceManager {
                ("mmc.exe", system.join("devmgmt.msc"))
            } else {
                ("mmc.exe", system.join("eventvwr.msc"))
            };
            std::process::Command::new(system.join(name))
                .current_dir(&system)
                .arg(arg)
                .spawn()
                .map_err(err)?;
            return Ok(());
        }
        Defender => "windowsdefender://threat".to_string(),
        NvidiaLicense => crate::drivers::NVIDIA_LICENSE.into(),
        IntelLicense => crate::drivers::INTEL_LICENSE.into(),
        Downloads => known_folder(&::windows::Win32::UI::Shell::FOLDERID_Downloads)?
            .to_string_lossy()
            .into_owned(),
        Reports => crate::history::directory(&local()?)
            .map_err(err)?
            .to_string_lossy()
            .into_owned(),
    };
    let code = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(path),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if code.0 as isize <= 32 {
        return Err("Impossible d’ouvrir cette page Windows.".into());
    }
    Ok(())
}

pub fn worker(args: &[String]) -> Result<(), String> {
    if crate::store::ENABLED {
        return Err(crate::store::READ_ONLY.into());
    }
    let _com = Apartment::new(COINIT_MULTITHREADED)?;
    elevation::worker(args)
}

#[cfg(not(test))]
pub fn session() -> Option<bool> {
    elevation::status()
}

pub fn execute(job: &Job, progress: &Progress) -> Result<ResultSet, String> {
    execute_with_holds(
        job,
        &crate::winget::Holds::new(),
        &Default::default(),
        #[cfg(not(feature = "store"))]
        None,
        progress,
    )
}

// Keep the Store entry point separate from the maintenance dispatcher. No
// WinGet, installer, elevated worker or download provider is reachable here.
fn diagnostic(job: &Job, progress: &Progress) -> Result<ResultSet, String> {
    let _com = Apartment::new(COINIT_MULTITHREADED)?;
    let mut out = ResultSet::default();
    match job {
        Job::Overview => {
            use crate::health::Area;
            progress("Matériel, Windows et stockage".into());
            inventory::overview(&mut out);
            progress("Journal système des sept derniers jours".into());
            let first = out.findings.len();
            if let Err(e) = events::recent(&mut out) {
                out.error("Journal système non vérifiable", e);
            }
            out.assess(Area::Reliability, first);
            progress("Protection et menaces signalées".into());
            let first = out.findings.len();
            protection::audit(&mut out);
            out.assess(Area::Security, first);
            let first = out.findings.len();
            if let Err(e) = inventory::devices(&mut out, progress) {
                out.error("Inventaire", e);
            }
            out.assess(Area::Reliability, first);
            out.health = Some(out.assessment.finish());
        }
        Job::Inventory => inventory::devices(&mut out, progress)?,
        Job::Protection => protection::audit(&mut out),
        Job::Startup => startup::inspect(&mut out, progress),
        Job::PreviewCleanup => {
            progress("Mesure des caches et fichiers temporaires du compte".into());
            // Read the account's fixed cache locations, not the MSIX private folder.
            // Keep the default known-folder behaviour for all app-owned storage.
            let base = if crate::store::ENABLED {
                folder_path(&FOLDERID_LocalAppData, KF_FLAG_NO_PACKAGE_REDIRECTION)?
            } else {
                local()?
            };
            if !storage::local(&base) {
                return Err("Les caches doivent être sur un disque local.".into());
            }
            let preview = cleanup::preview(&base, SystemTime::now()).map_err(err)?;
            out.push(
                if preview.truncated || preview.skipped > 0 {
                    Level::Warning
                } else {
                    Level::Info
                },
                "Estimation locale terminée",
                format!(
                    "Éléments ignorés : {}. {}",
                    preview.skipped,
                    if preview.truncated {
                        "Résultat partiel : limite de fichiers, de dossiers ou de profils atteinte."
                    } else {
                        "Les volumes indiqués ne garantissent pas un gain d’espace libre."
                    }
                ),
            );
            out.cleanup = Some(preview);
        }
        _ => return Err(crate::store::READ_ONLY.into()),
    }
    Ok(out)
}

pub fn execute_with_holds(
    job: &Job,
    held: &crate::winget::Holds,
    approved: &crate::vendors::Consent,
    #[cfg(not(feature = "store"))] journal: Option<&crate::benchmark::Work>,
    progress: &Progress,
) -> Result<ResultSet, String> {
    if crate::store::ENABLED || crate::store::job(job) {
        return diagnostic(job, progress);
    }
    let _com = Apartment::new(
        if matches!(
            job,
            Job::Connect
                | Job::InstallRelease(_)
                | Job::Admin(_)
                | Job::UpdateAll { .. }
                | Job::UpdateSelected { .. }
                | Job::RepairAll { .. }
        ) {
            COINIT_APARTMENTTHREADED
        } else {
            COINIT_MULTITHREADED
        },
    )?;
    let mut out = ResultSet::default();
    match job {
        Job::Connect => elevation::connect(progress)?,
        #[cfg(not(feature = "store"))]
        Job::ReadBenchmark => benchmark::read(&mut out)?,
        #[cfg(not(feature = "store"))]
        Job::EditBenchmark(_) => {
            return Err("L’historique appartient à la session interactive.".into());
        }
        #[cfg(not(feature = "store"))]
        Job::Admin(AdminTask::Benchmark) => {
            return benchmark::measure(
                journal.ok_or("Historique indisponible. Aucun test lancé.")?,
                progress,
            );
        }
        Job::Overview | Job::Inventory | Job::Protection | Job::Startup | Job::PreviewCleanup => {
            return Err("Diagnostic non pris en charge.".into());
        }
        Job::Search => {
            progress("Synchronisation du catalogue signé".into());
            out.push(Level::Info, "Catalogue Sentinel", catalog_status(true));
            if let Err(e) = inventory::devices(&mut out, progress) {
                out.error("Inventaire", e);
            }
            progress("Recherche des pilotes et mises à jour Windows".into());
            if let Err(e) = updates::search(&mut out) {
                out.error("Windows Update", e);
            }
            if let Err(e) = updates::history(&mut out) {
                out.push(Level::Info, "Historique Windows indisponible", err(e));
            }
            progress("Applications · inventaire des logiciels déclarés à Windows".into());
            registry::software(&mut out);
            if let Err(e) = winget::search(&mut out, progress) {
                out.push(Level::Warning, "Applications · WinGet", e);
            }
            release::check(&mut out, progress);
        }
        Job::CheckRelease => release::check(&mut out, progress),
        Job::FetchRelease(expected) | Job::InstallRelease(expected) => release::fetch(
            expected,
            matches!(job, Job::InstallRelease(_)),
            &mut out,
            progress,
        )?,
        Job::UpdateAll { keys, apps } => {
            if let Some(options) = apps
                && let Err(e) = winget::install(None, *options, held, approved, &mut out, progress)
            {
                out.error("Applications · WinGet", e);
            }
            install_system(keys, true, &mut out, progress)?;
        }
        Job::UpdateSelected { keys, packages } => {
            if !packages.is_empty()
                && let Err(e) = winget::install(
                    Some(packages),
                    Default::default(),
                    held,
                    approved,
                    &mut out,
                    progress,
                )
            {
                out.error("Applications · WinGet", e);
            }
            install_system(keys, false, &mut out, progress)?;
        }
        Job::RepairAll { quick_scan } => {
            out = elevation::run(
                &AdminTask::RepairAll {
                    quick_scan: *quick_scan,
                },
                progress,
            )?;
        }
        Job::ChangeStartup(change) => {
            progress("Contrôle de la sauvegarde et de l’application".into());
            match startup::apply(change) {
                Ok(()) => out.push(
                    Level::Ok,
                    job.title(),
                    "État vérifié. Le changement s’appliquera à la prochaine ouverture de session.",
                ),
                Err(e) => out.error(job.title(), e),
            }
            startup::inspect(&mut out, progress);
        }
        #[cfg(not(feature = "store"))]
        Job::Network => {
            progress("Mesure des liaisons locales sur une seconde".into());
            connectivity::network(&mut out);
        }
        #[cfg(not(feature = "store"))]
        Job::Lifecycle => {
            progress("Édition, build et calendrier Windows".into());
            connectivity::support(&mut out);
        }
        Job::Registry => {
            progress("Stratégies de sécurité et préférences du compte".into());
            registry::audit(&mut out);
        }
        Job::Preference(change) => {
            progress("Sauvegarde, écriture et vérification de la préférence".into());
            registry::apply(&mut out, change);
        }
        Job::Tuning => {
            progress("Paramètres de performance et charge du PC".into());
            out.findings.extend(crate::checks::inspect(
                crate::checks::TUNING,
                registry::read,
            ));
            inventory::tuning(&mut out);
        }
        #[cfg(not(feature = "store"))]
        Job::ReadBackups => {
            progress("Lecture des sauvegardes de profil et de préférences".into());
            registry::preferences(&mut out);
            match optimization::WindowsProfile.inspect() {
                Ok(env) => out.environment = Some(env),
                Err(e) => out.error("Profil non vérifiable", e),
            }
            startup::inspect(&mut out, progress);
        }
        Job::ReadProfiles | Job::GameWindows => {
            registry::preferences(&mut out);
            let env = optimization::WindowsProfile.inspect()?;
            if matches!(job, Job::GameWindows) {
                out.games = games::list()?;
                if out.games.is_empty() {
                    out.push(
                        Level::Info,
                        "Aucune fenêtre compatible",
                        "Ouvrez le jeu sur votre compte et actualisez les fenêtres.",
                    );
                }
            }
            out.push(
                Level::Info,
                "Plan d’alimentation",
                env.current.describe(profiles::LABELS.len()),
            );
            out.environment = Some(env);
            inventory::profile_overview(&mut out);
        }
        Job::Play(req) => {
            registry::preferences(&mut out);
            games::play(req, progress, &mut out);
        }
        Job::Apply(plan) => {
            registry::preferences(&mut out);
            let mut backend = optimization::WindowsProfile;
            #[cfg(feature = "store")]
            profiles::apply(&mut backend, plan)?;
            #[cfg(not(feature = "store"))]
            if let Err(reason) = profiles::apply(&mut backend, plan) {
                if plan.profile == profiles::Profile::Restore && !plan.temporary {
                    out.environment = backend.inspect().ok();
                    out.error("Restauration non confirmée", reason);
                    return Ok(out);
                }
                return Err(reason);
            }
            let after = backend.inspect()?;
            if after.current != plan.target
                || (plan.profile == profiles::Profile::Restore && after.backup.is_some())
            {
                out.environment = Some(after);
                out.error(
                    "État final non confirmé",
                    "Actualisez le centre de restauration.",
                );
                return Ok(out);
            }
            out.push(Level::Ok,plan.profile.name(), "Les réglages ont été relus et vérifiés. Relancez vos jeux pour prendre en compte les changements.");
            out.environment = Some(after);
            inventory::profile_overview(&mut out);
        }
        Job::Admin(task) => return elevation::run(task, progress),
        Job::Cleanup(preview) => {
            return Ok(cleanup::clean_checked(
                &local()?,
                preview,
                SystemTime::now(),
                |executable| {
                    let cim = wmi::WMIConnection::new().ok()?;
                    let active = inventory::query(&cim, "SELECT Name FROM Win32_Process").ok()?;
                    if active.is_empty() {
                        return None;
                    }
                    Some(
                        active.iter().any(|row| {
                            inventory::field(row, "Name").eq_ignore_ascii_case(executable)
                        }),
                    )
                },
            ));
        }
    }
    Ok(out)
}

fn install_system(
    keys: &[String],
    automatic: bool,
    out: &mut ResultSet,
    progress: &Progress,
) -> Result<(), String> {
    if keys.is_empty() {
        return Ok(());
    }
    if out.restart {
        out.push(
            Level::Warning,
            "Windows et pilotes différés",
            format!("{} offre(s) à reprendre après redémarrage.", keys.len()),
        );
        return Ok(());
    }
    let task = if automatic {
        AdminTask::InstallAll(keys.to_vec())
    } else {
        AdminTask::Install(keys.to_vec())
    };
    match elevation::run(&task, progress) {
        Ok(mut result) => {
            out.restart |= result.restart;
            out.system_installed = result.system_installed;
            out.findings.append(&mut result.findings);
        }
        Err(e) => out.error(task.title(), e),
    }
    Ok(())
}

fn elevated(task: &AdminTask, progress: &Progress) -> ResultSet {
    let mut result = ResultSet::default();
    let action = match task {
        #[cfg(not(feature = "store"))]
        AdminTask::Benchmark => benchmark::formal(&mut result, progress),
        AdminTask::Product(req) => apps::apply_checked(req, &mut result),
        AdminTask::Applications { keys, options } => {
            winget::elevated(keys, *options, &mut result, progress)
        }
        AdminTask::Diagnostics => {
            protection::advanced(&mut result, progress);
            if let Err(e) = events::audit(&mut result, progress) {
                result.error("Lecture des journaux", e);
            }
            servicing::run(&AdminTask::DiskAnalysis, &mut result, progress)
        }
        AdminTask::Install(keys) | AdminTask::InstallAll(keys) => updates::install(
            keys,
            matches!(task, AdminTask::InstallAll(_)),
            &mut result,
            progress,
        ),
        AdminTask::RepairAll { quick_scan } => repair(*quick_scan, &mut result, progress),
        AdminTask::SecurityAudit => {
            protection::advanced(&mut result, progress);
            Ok(())
        }
        AdminTask::Signatures | AdminTask::Antivirus(_) => {
            protection::scan(task, &mut result, progress)
        }
        AdminTask::Logs => events::audit(&mut result, progress),
        AdminTask::DiskAnalysis
        | AdminTask::InspectStore
        | AdminTask::CleanStore(_)
        | AdminTask::FileSystem
        | AdminTask::CheckSystem
        | AdminTask::RepairSystem
        | AdminTask::OptimizeDisk => servicing::run(task, &mut result, progress),
    };
    if let Err(e) = action {
        result.error(task.title(), e);
    }
    result
}

fn repair(quick_scan: bool, out: &mut ResultSet, progress: &Progress) -> Result<(), String> {
    progress("Vérification du stockage et du redémarrage".into());
    if updates::pending()? {
        out.restart = true;
        return Err("Redémarrez avant d’appliquer les corrections.".into());
    }
    servicing::storage_clearance()?;
    out.push(
        Level::Info,
        "Stockage",
        "Aucun blocage détecté par les contrôles préalables.",
    );
    let defender = if quick_scan {
        AdminTask::Antivirus(crate::model::Scan::Quick)
    } else {
        AdminTask::Signatures
    };
    if let Err(e) = protection::scan(&defender, out, progress) {
        out.push(Level::Warning, "Defender · étape non confirmée", e);
    }
    if out.level() == Level::Critical {
        return Err(
            "Une menace active a été signalée. Vérifiez Sécurité Windows avant de poursuivre."
                .into(),
        );
    }
    servicing::run(&AdminTask::RepairSystem, out, progress)
}
