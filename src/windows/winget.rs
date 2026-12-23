//! Resolve the registered App Installer for this account, never an executable
//! from PATH or a user-controlled alias. No shell or custom command line.
use super::{err, known_folder, system_dir, trust, updates, vendor};
use crate::{
    model::{Level, Progress, ResultSet},
    winget::{self, Options, Package, Preview},
};
use ::windows::{
    Win32::{
        Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS},
        Storage::Packaging::Appx::{GetPackagePathByFullName, GetPackagesByPackageFamily},
        System::Threading::CREATE_NO_WINDOW,
        UI::Shell::{FOLDERID_ProgramFiles, IsUserAnAdmin},
    },
    core::{HSTRING, PWSTR, w},
};
use std::{
    io::Read,
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio},
};

const MISSING: &str = "WinGet introuvable pour ce compte. Installez ou actualisez « Programme d’installation d’application » de Microsoft dans le Store.";

const FAMILY: ::windows::core::PCWSTR = w!("Microsoft.DesktopAppInstaller_8wekyb3d8bbwe");

// Missing is not the same thing as disabled, untrusted or inaccessible.
// Conservatively keep WinGet in control if user data (including pins) may exist.
fn unregistered() -> bool {
    let (mut count, mut length) = (0, 0);
    let result = unsafe { GetPackagesByPackageFamily(FAMILY, &mut count, None, &mut length, None) };
    if result != ERROR_SUCCESS || count != 0 || length != 0 {
        return false;
    }
    let Ok(local) = super::local() else {
        return false;
    };
    let parent = local.join("Packages");
    if crate::cleanup::safe_directory(&parent).is_err() {
        return false;
    }
    std::fs::symlink_metadata(parent.join("Microsoft.DesktopAppInstaller_8wekyb3d8bbwe"))
        .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
}

fn executable() -> Result<PathBuf, String> {
    let family = FAMILY;
    let root = known_folder(&FOLDERID_ProgramFiles)?.join("WindowsApps");
    let (mut count, mut length) = (0, 0);
    // SAFETY: size query, then arrays of the requested sizes. The names point
    // inside buffer, which is held until the names have been copied.
    unsafe {
        let status = GetPackagesByPackageFamily(family, &mut count, None, &mut length, None);
        if status != ERROR_INSUFFICIENT_BUFFER
            || !(1..=128).contains(&count)
            || !(1..=65536).contains(&length)
        {
            return Err(MISSING.into());
        }
        let mut names = vec![PWSTR::null(); count as usize];
        let mut buffer = vec![0u16; length as usize];
        GetPackagesByPackageFamily(
            family,
            &mut count,
            Some(names.as_mut_ptr()),
            &mut length,
            Some(PWSTR(buffer.as_mut_ptr())),
        )
        .ok()
        .map_err(err)?;
        for ptr in names
            .into_iter()
            .take(count as usize)
            .filter(|p| !p.is_null())
        {
            let name = ptr.to_string().map_err(err)?;
            if !name.starts_with("Microsoft.DesktopAppInstaller_")
                || !name.ends_with("_x64__8wekyb3d8bbwe")
            {
                continue;
            }
            let mut path = vec![0u16; 32768];
            let mut len = path.len() as u32;
            GetPackagePathByFullName(
                &HSTRING::from(&name),
                &mut len,
                Some(PWSTR(path.as_mut_ptr())),
            )
            .ok()
            .map_err(err)?;
            let dir = PathBuf::from(
                String::from_utf16(&path[..len.saturating_sub(1) as usize]).map_err(err)?,
            );
            if dir != root.join(&name) {
                continue;
            }
            let file = dir.join("winget.exe");
            if file.is_file() {
                return Ok(file);
            }
        }
    }
    Err(MISSING.into())
}

// Keep draining the pipe but bound memory and never persist raw CLI output.
// Installation output can include URLs and paths; retain only the exit code.
fn invoke(args: &[&str], preview: bool) -> Result<(Option<i32>, String), String> {
    let path = executable()?;
    let guard = trust::winget(&path)?;
    let mut child = Command::new(&path)
        .current_dir(system_dir()?)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW.0)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(if preview {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .spawn()
        .map_err(err)?;
    drop(guard);
    let mut bytes = Vec::new();
    if let Some(mut output) = child.stdout.take() {
        let read = (&mut output)
            .take(2 * 1024 * 1024)
            .read_to_end(&mut bytes)
            .and_then(|_| std::io::copy(&mut output, &mut std::io::sink()));
        if let Err(e) = read {
            drop(output);
            let _ = child.wait();
            return Err(err(e));
        }
    }
    let status = child.wait().map_err(err)?;
    Ok((status.code(), String::from_utf8_lossy(&bytes).into_owned()))
}

pub(super) fn installed() -> Result<Vec<crate::apps::Listing>, String> {
    verify_source()?;
    let (code, text) = invoke(
        &["list", "--source", "winget", "--disable-interactivity"],
        true,
    )?;
    if code != Some(0) || text.len() >= 2 * 1024 * 1024 {
        return Err("Relevé des logiciels WinGet indisponible ou incomplet.".into());
    }
    let list = crate::apps::parse_list(&text);
    if list.is_empty() {
        return Err("Aucune correspondance fiable dans la liste WinGet.".into());
    }
    Ok(list)
}

fn current_version() -> Result<String, String> {
    let (code, text) = invoke(&["--version"], true)?;
    if code == Some(0)
        && let Some(v) = winget::version(&text)
    {
        return Ok(v);
    }
    Err(format!(
        "Version WinGet non reconnue (code {code:?}). Actualisez le programme d’installation d’application."
    ))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Query {
    Search,
    ApprovedBatch,
    Worker,
}

fn store_verified() -> bool {
    let args = ["source", "export", "msstore", "--disable-interactivity"];
    matches!(invoke(&args, true), Ok((Some(0), text)) if winget::official_store(&text))
}

fn pin_status() -> Result<(), &'static str> {
    let (code, text) = invoke(
        &[
            "pin",
            "list",
            "--source",
            "winget",
            "--disable-interactivity",
        ],
        true,
    )
    .map_err(|_| "épinglages WinGet indisponibles")?;
    if !crate::vendors::unpinned(code, &text) {
        return Err("épinglages WinGet présents ou non vérifiables");
    }
    Ok(())
}

pub(super) fn vendor_policy() -> Result<(), &'static str> {
    use winreg::{RegKey, enums::*};
    if !super::drivers::allowed().map_err(|_| "gestion du poste non vérifiable")? {
        return Err("stratégie Windows Update active ou poste géré");
    }
    for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        for path in [
            r"Software\Policies\Microsoft\Windows\AppInstaller",
            r"Software\Policies\Microsoft\Windows\DesktopAppInstaller",
        ] {
            match RegKey::predef(hive)
                .open_subkey_with_flags(path, KEY_QUERY_VALUE | KEY_WOW64_64KEY)
            {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
                _ => return Err("stratégie App Installer présente ou inaccessible"),
            }
        }
    }
    if unregistered() {
        return Ok(());
    }
    verify_source().map_err(|_| "source WinGet non vérifiée")?;
    pin_status()
}

fn preview(options: Options, query: Query, progress: &Progress) -> Result<Preview, String> {
    let community_only = query == Query::Worker;
    if unregistered() {
        let view = Preview {
            notes: vec![],
            version: "absent".into(),
            packages: Vec::new(),
            can_upgrade: false,
            store_pending: false,
            status: crate::model::Finding::new(
                Level::Warning,
                "Applications · WinGet",
                "WinGet absent de ce compte. Seules les mises à jour éditeur vérifiables sont proposées.",
            ),
        };
        let result = with_vendors(view, community_only, progress)?;
        if result.packages.is_empty() {
            return Err(MISSING.into());
        }
        return Ok(result);
    }
    let version = current_version()?;
    progress(format!("Applications · recherche WinGet {version}"));
    let args = if community_only {
        options.community_preview()
    } else {
        options.preview()
    };
    let (code, text) = invoke(&args, true)?;
    let (mut status, _) = winget::outcome(code, false);
    let mut packages = if code == Some(0) {
        winget::rows(&text, community_only.then_some("winget"))
    } else {
        Vec::new()
    };
    let mut can_upgrade = code == Some(0);
    let mut store_pending = false;
    if !community_only {
        let store = store_verified();
        store_pending = store && winget::needs_agreement(code) && query == Query::Search;
        if !store {
            packages.retain(|p| p.source != "msstore");
        } else if query == Query::ApprovedBatch || code == Some(0) {
            progress("Applications · vérification du catalogue Microsoft Store".into());
            let args = options.store_preview(query == Query::ApprovedBatch);
            if let Ok((Some(0), text)) = invoke(&args, true) {
                let extra = winget::rows(&text, Some("msstore"))
                    .into_iter()
                    .filter(|p| p.source == "msstore")
                    .collect();
                winget::complete(&mut packages, extra);
                can_upgrade = true;
            }
        }
        progress("Vérification séparée du catalogue winget".into());
        if let Ok((Some(0), text)) = invoke(&options.community_preview(), true) {
            let extra: Vec<_> = winget::rows(&text, Some("winget"))
                .into_iter()
                .filter(|p| p.source == "winget")
                .collect();
            if !extra.is_empty() {
                packages.retain(|p| !p.source.is_empty());
                winget::complete(&mut packages, extra);
            }
            can_upgrade = true;
        }
    }
    // Even a seemingly complete table can have dropped lines (column
    // alignment, unsupported characters, localised headings, long IDs).
    progress("Applications · contrôle des identifiants complets".into());
    if let Ok((Some(0), text)) = invoke(&options.details(), true) {
        let detailed: Vec<_> = winget::detailed(&text)
            .into_iter()
            .filter(|p| p.source == "winget")
            .collect();
        let before = packages.len();
        winget::complete(&mut packages, detailed);
        can_upgrade = true;
        if packages.len() > before {
            status.detail.push_str(&format!(
                " {} offre(s) récupérée(s) dans la liste détaillée.",
                packages.len() - before
            ));
        }
    }
    if community_only {
        packages.retain(|p| p.source == "winget");
    }
    packages.sort_by_cached_key(|p| p.name.to_lowercase());
    let view = Preview {
        notes: vec![],
        version,
        packages,
        status,
        can_upgrade,
        store_pending,
    };
    with_vendors(view, community_only, progress)
}

fn with_vendors(
    mut view: Preview,
    community_only: bool,
    progress: &Progress,
) -> Result<Preview, String> {
    if view
        .packages
        .iter()
        .any(|p| p.id.eq_ignore_ascii_case("Logitech.GHUB"))
        && let Some(file) = vendor::hub_version()
    {
        crate::vendors::check_hub(&mut view, &file);
    }
    let remote = if community_only {
        super::feed::authoritative().ok().map(std::sync::Arc::new)
    } else {
        super::feed::snapshot()
    };
    if let Some(index) = remote {
        let installed = vendor::installed(&index.apps);
        if !installed.is_empty() {
            let policy = vendor_policy();
            crate::vendors::enrich(&mut view, &index.apps, &installed, policy.is_ok());
            if let Err(why) = policy {
                view.notes.push(format!("Accès éditeur désactivé : {why}."));
            }
        }
    }
    let count = view.packages.len();
    let exact = view.packages.iter().filter(|p| view.selectable(p)).count();
    view.can_upgrade = exact > 0 || view.store_pending;
    let summary = format!("{count} offre(s) détectée(s) · {exact} ciblable(s).");
    view.status.detail.push(' ');
    view.status.detail.push_str(&summary);
    if count == 0 && view.status.level < Level::Warning {
        view.status
            .detail
            .push_str(" L’absence d’offre ne garantit pas que tous les logiciels sont à jour.");
    }
    progress(format!("Applications · {summary}"));
    Ok(view)
}

pub(super) fn search(out: &mut ResultSet, progress: &Progress) -> Result<(), String> {
    let view = preview(Options::default(), Query::Search, progress)?;
    out.push(
        Level::Info,
        "WinGet",
        format!("{} · catalogue et identifiants du compte.", view.version),
    );
    out.findings.push(view.status.clone());
    for msg in &view.notes {
        out.push(Level::Info, "Applications · Éditeurs", msg);
    }
    for p in view.packages.iter().filter(|p| p.is_exact()).take(200) {
        out.push(
            Level::Info,
            format!("Application · {}", p.id),
            format!("{} · {} → {}", p.source, p.current, p.available),
        );
    }
    out.applications = Some(view);
    Ok(())
}

fn run_package(
    p: &Package,
    options: Options,
    elevated: bool,
    out: &mut ResultSet,
    progress: &Progress,
) -> Result<(), String> {
    if p.route.as_ref().is_some_and(|r| r.direct) {
        vendor::run(p, out, progress);
        return Ok(());
    }
    let args = p
        .command(options)
        .ok_or("Identifiant ou version WinGet non vérifiable.")?;
    let label = format!("Application · {}", p.id);
    let code = match invoke(&args, false) {
        Ok((code, _)) => code,
        Err(e) => {
            progress(format!("{} · échec du lancement de WinGet", p.id));
            out.app_attempts.push(winget::Attempt::new(p, None));
            out.error(label, e);
            return Ok(());
        }
    };
    let display = code.map_or_else(|| "interrompu".into(), |n| format!("0x{n:08X}"));
    progress(format!(
        "{} · {} → {} · WinGet {display}",
        p.id, p.current, p.available
    ));
    if elevated && code.map(|n| n as u32) == Some(0x8a150056) {
        // Only this explicit "prohibits elevation" result permits a second
        // attempt under the original user. No new runas prompt is launched.
        out.user_installs.push(p.fingerprint());
        out.push(
            Level::Info,
            label,
            "L’éditeur exige le mode utilisateur. Reprise avec votre compte.",
        );
        return Ok(());
    }
    if crate::vendors::fallback_allowed(code) && p.route.is_some() {
        out.push(
            Level::Info,
            format!("Relais · {}", p.id),
            format!("WinGet {display} · contrôle du paquet éditeur autorisé."),
        );
        vendor::run(p, out, progress);
        return Ok(());
    }
    out.app_attempts.push(winget::Attempt::new(p, code));
    let (result, reboot) = winget::outcome(code, true);
    if winget::retryable(code) {
        out.retry_apps.push(p.fingerprint());
    }
    out.push(
        result.level,
        label,
        format!("{} → {} · {}", p.current, p.available, result.detail),
    );
    out.restart |= reboot;
    Ok(())
}

fn ready(out: &mut ResultSet) -> Result<bool, String> {
    out.restart |= updates::pending()?;
    Ok(!out.restart)
}

pub(super) fn verify_source() -> Result<(), String> {
    let (code, json) = invoke(
        &["source", "export", "winget", "--disable-interactivity"],
        true,
    )?;
    if code != Some(0) || !winget::official_source(&json) {
        return Err(
            "Source winget Microsoft non vérifiée. Installation administrateur refusée.".into(),
        );
    }
    Ok(())
}

// The UI sends only fingerprints. Resolve each target again using the
// Microsoft-signed App Installer and an independently checked source.
pub(super) fn elevated(
    keys: &[String],
    options: Options,
    out: &mut ResultSet,
    progress: &Progress,
) -> Result<(), String> {
    crate::catalog::validate_keys(keys)?;
    if !unsafe { IsUserAnAdmin().as_bool() } {
        return Err("Session administrateur requise.".into());
    }
    let standalone = unregistered();
    if !standalone {
        verify_source()?;
    }
    let fresh = preview(options, Query::Worker, progress)?;
    if standalone && fresh.packages.iter().any(|p| p.source != "éditeur") {
        return Err("Source modifiée pendant la recherche.".into());
    }
    for (i, key) in keys.iter().enumerate() {
        if !ready(out)? {
            break;
        }
        let Some(p) = fresh
            .packages
            .iter()
            .find(|p| p.machine() && p.fingerprint() == *key && fresh.selectable(p))
        else {
            out.push(
                Level::Warning,
                "Offre ignorée",
                format!(
                    "Application {} : offre absente, modifiée ou ambiguë.",
                    i + 1
                ),
            );
            continue;
        };
        progress(format!(
            "{}/{} · Mise à jour de {}",
            i + 1,
            keys.len(),
            p.id
        ));
        run_package(p, options, true, out, progress)?;
    }
    ready(out)?;
    Ok(())
}

fn install_pass(
    batch: &[Package],
    options: Options,
    out: &mut ResultSet,
    progress: &Progress,
) -> Result<(), String> {
    let same_account = super::elevation::status().ok_or("Session administrateur inactive.")?;
    let mut standard = Vec::new();
    let mut elevated = Vec::new();
    for p in batch {
        if p.machine() && same_account {
            elevated.push(p.fingerprint());
        } else if p.machine() && p.route.is_some() {
            out.push(
                Level::Warning,
                &p.id,
                "Compte administrateur différent : mise à jour éditeur écartée.",
            );
        } else {
            standard.push(p);
        }
    }
    for keys in elevated.chunks(crate::catalog::MAX_BATCH) {
        if !ready(out)? {
            break;
        }
        let task = crate::model::AdminTask::Applications {
            keys: keys.to_vec(),
            options,
        };
        let mut result = super::elevation::run(&task, progress)?;
        out.restart |= result.restart;
        standard.extend(
            batch
                .iter()
                .filter(|p| result.user_installs.contains(&p.fingerprint())),
        );
        out.retry_apps.append(&mut result.retry_apps);
        out.app_attempts.append(&mut result.app_attempts);
        out.findings.append(&mut result.findings);
    }
    if !standard.is_empty() && ready(out)? {
        progress("Vérification des installations en mode utilisateur".into());
        let fresh = preview(options, Query::Search, progress)?;
        let _guard = super::lock(w!("Global\\SentinelMaintenance5-Operation"))?;
        for p in standard {
            if !ready(out)? {
                break;
            }
            if !fresh.contains(p) {
                out.push(
                    Level::Warning,
                    &p.id,
                    "Offre du compte modifiée ou indisponible.",
                );
            } else if unsafe { IsUserAnAdmin().as_bool() } {
                out.push(Level::Warning,&p.id,"Cette application nécessite l’ouverture normale de Sentinel, sans « Exécuter en tant qu’administrateur ».");
            } else {
                progress(format!("Mode utilisateur · {}", p.id));
                run_package(p, options, false, out, progress)?;
            }
        }
        ready(out)?;
    }
    Ok(())
}

// Manual selections stay exact. Only an explicit "all" requests bounded
// discovery of additional offers. Stop when nothing new is actionable.
pub(super) fn install(
    selected: Option<&[Package]>,
    options: Options,
    held: &winget::Holds,
    approved: &crate::vendors::Consent,
    out: &mut ResultSet,
    progress: &Progress,
) -> Result<(), String> {
    if !ready(out)? {
        return Err("Redémarrez avant d’installer les applications.".into());
    }
    let query = if selected.is_none() {
        Query::ApprovedBatch
    } else {
        Query::Search
    };
    let initial = preview(options, query, progress)?;
    let mut passes = winget::Passes::excluding(held);
    if selected.is_none() {
        let count = initial
            .packages
            .iter()
            .filter(|p| held.contains_key(&p.fingerprint()))
            .count();
        if count > 0 {
            out.push(Level::Info, "Applications déjà tentées", format!("{count} offre(s) inchangée(s) écartée(s) du lot. Réessai individuel dans Applications."));
        }
    }
    let mut batch = if let Some(selected) = selected {
        let mut batch = Vec::new();
        for p in selected {
            if initial.contains(p) {
                batch.push(p.clone());
            } else {
                out.push(
                    Level::Warning,
                    &p.id,
                    "Offre absente, modifiée ou ambiguë. Ignorée.",
                );
            }
        }
        batch
    } else {
        passes.next(&initial, &[])
    };
    let initial_count = batch.len();
    let mut attempts = 0;
    for pass in 1..=3 {
        batch.retain(|p| {
            if approved.allows(p) {
                return true;
            }
            out.push(
                Level::Warning,
                &p.id,
                "Fiche éditeur nouvelle ou modifiée : actualisez et confirmez de nouveau.",
            );
            false
        });
        if batch.is_empty() || out.restart {
            break;
        }
        progress(format!(
            "Applications · passage {pass} · {} logiciel(s)",
            batch.len()
        ));
        out.app_targets.extend(batch.iter().map(Package::key));
        attempts += batch.len();
        install_pass(&batch, options, out, progress)?;
        if out.restart || pass == 3 {
            break;
        }
        let retry = std::mem::take(&mut out.retry_apps);
        if selected.is_some() && retry.is_empty() {
            break;
        }
        if !retry.is_empty() {
            progress("Reprise des erreurs temporaires après vérification".into());
            std::thread::sleep(std::time::Duration::from_secs(4));
        }
        let next = preview(options, query, progress)?;
        if next.status.level >= Level::Warning && next.packages.is_empty() {
            out.findings.push(next.status);
            break;
        }
        if let Some(selected) = selected {
            // No new packages and at most one retry in an exact selection.
            if pass > 1 {
                break;
            }
            batch = selected
                .iter()
                .filter(|p| retry.contains(&p.fingerprint()) && next.contains(p))
                .cloned()
                .collect();
        } else {
            batch = passes.next(&next, &retry);
        }
    }
    out.push(
        Level::Info,
        "Lot applications",
        format!(
            "{} · {initial_count} offre(s) initiales · {attempts} demande(s), reprises comprises.",
            initial.version
        ),
    );
    Ok(())
}

#[test]
#[ignore = "Clean Windows runner only: no pins, untouched Store agreements, read-only."]
fn live_vendor_prerequisites() {
    let _com = super::Apartment::new(::windows::Win32::System::Com::COINIT_MULTITHREADED).unwrap();
    assert!(!unregistered());
    verify_source().unwrap();
    pin_status().expect("query without Store agreements");
    let policy = vendor_policy();
    println!("App policy: {policy:?}");
    if !super::drivers::allowed().unwrap() {
        assert_eq!(policy, Err("stratégie Windows Update active ou poste géré"));
    } else {
        policy.unwrap();
    }
    let index = super::feed::authoritative().unwrap();
    let installed = vendor::installed(&index.apps);
    let matched = index
        .apps
        .iter()
        .filter(|a| installed.iter().any(|i| i.matches(a)))
        .count();
    println!("Exact local matches: {matched}");
    assert!(matched > 0, "No recognized product on the Windows image");
}
