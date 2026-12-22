//! Resolve the registered App Installer for this account, never an executable
//! from PATH or a user-controlled alias. No shell, no elevation helper.
use super::{err, known_folder, system_dir, trust, updates};
use crate::{
    model::{Level, Progress, ResultSet},
    winget::{self, Options, Package, Preview},
};
use ::windows::{
    Win32::{
        Foundation::ERROR_INSUFFICIENT_BUFFER,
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

fn executable() -> Result<PathBuf, String> {
    let family = w!("Microsoft.DesktopAppInstaller_8wekyb3d8bbwe");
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

pub(super) fn search(out: &mut ResultSet, progress: &Progress) -> Result<(), String> {
    progress("Applications · vérification de WinGet".into());
    let version = current_version()?;
    progress(format!("Applications · recherche WinGet {version}"));
    let (code, text) = invoke(&Options::default().args(false), true)?;
    let (mut status, _) = winget::outcome(code, false);
    let mut packages = winget::rows(&text, None);
    if (winget::needs_agreement(code) || code == Some(0))
        && (packages.is_empty()
            || packages
                .iter()
                .any(|p| p.source.is_empty() || p.id.contains('…')))
    {
        progress("Applications · aperçu de la source winget sans accord automatique".into());
        match invoke(&Options::default().community_preview(), true) {
            Ok((fallback, text)) => {
                if fallback == Some(0) {
                    let extra = winget::rows(&text, Some("winget"));
                    if !extra.is_empty() {
                        packages.retain(|p| p.source != "winget" && !p.source.is_empty());
                        packages.extend(extra);
                        status
                            .detail
                            .push_str(" Source winget interrogée séparément.");
                    }
                }
                status.detail.push_str(&format!(
                    " Source winget : {}.",
                    fallback.map_or_else(|| "interrompue".into(), |n| format!("0x{n:08X}"))
                ));
            }
            Err(_) => status
                .detail
                .push_str(" Aperçu de la source winget indisponible."),
        }
    }
    let can_upgrade = winget::can_upgrade(code);
    if can_upgrade && (packages.is_empty() || packages.iter().any(|p| !p.is_exact())) {
        progress("Applications · vérification des identifiants complets".into());
        if let Ok((Some(0), text)) = invoke(
            &[
                "list",
                "--upgrade-available",
                "--include-unknown",
                "--include-pinned",
                "--details",
                "--source",
                "winget",
                "--disable-interactivity",
            ],
            true,
        ) {
            winget::complete(&mut packages, winget::detailed(&text));
        }
    }
    let count = packages.len();
    progress(format!("Applications · {count} lignes WinGet reconnues"));
    status
        .detail
        .push_str(&format!(" {count} lignes détectées."));
    if count == 0 && can_upgrade {
        status
            .detail
            .push_str(" Liste vide ou illisible. Le lot complet reste disponible.");
    }
    out.push(
        Level::Info,
        "WinGet",
        format!("{version} · aperçu avant installation. Les sources peuvent changer."),
    );
    out.findings.push(status.clone());
    for package in packages.iter().filter(|p| p.is_exact()).take(200) {
        out.push(
            Level::Info,
            format!("Application · {}", package.id),
            format!(
                "{} · {} → {}",
                package.source, package.current, package.available
            ),
        );
    }
    out.applications = Some(Preview {
        version,
        packages,
        status,
        can_upgrade,
    });
    Ok(())
}

pub(super) fn upgrade(
    options: Options,
    out: &mut ResultSet,
    progress: &Progress,
) -> Result<(), String> {
    if unsafe { IsUserAnAdmin().as_bool() } {
        return Err("Pour WinGet, ouvrez Sentinel normalement, sans « Exécuter en tant qu’administrateur ».".into());
    }
    if updates::pending()? {
        out.restart = true;
        return Err("Applications différées. Redémarrez avant de poursuivre.".into());
    }
    let version = current_version()?;
    progress(format!(
        "WinGet {version} · mise à jour des applications. Suivez les éventuelles demandes de Windows."
    ));
    out.push(
        Level::Info,
        "Options WinGet",
        format!(
            "{version} · versions inconnues : {} · épinglages non bloquants : {}",
            if options.unknown { "oui" } else { "non" },
            if options.pinned { "oui" } else { "non" }
        ),
    );
    let (code, _) = invoke(&options.args(true), false)?;
    let (status, restart) = winget::outcome(code, true);
    out.restart |= restart;
    out.findings.push(status);
    out.restart |= updates::pending()?;
    Ok(())
}

// A manual selection is never translated to "upgrade --all". Re-query once,
// skip stale/ambiguous targets, keep unrelated apps going after an installer
// error and stop at the reboot boundary.
pub(super) fn selected(
    packages: &[Package],
    out: &mut ResultSet,
    progress: &Progress,
) -> Result<(), String> {
    if unsafe { IsUserAnAdmin().as_bool() } {
        return Err("Ouvrez Sentinel depuis le menu Démarrer, sans élévation manuelle.".into());
    }
    let mut check = ResultSet::default();
    search(&mut check, progress)?;
    let preview = check.applications.ok_or("Catalogue WinGet indisponible.")?;
    for (i, p) in packages.iter().enumerate() {
        if updates::pending()? || out.restart {
            out.restart = true;
            out.push(
                Level::Warning,
                "Applications différées",
                format!("{} restantes · redémarrage nécessaire.", packages.len() - i),
            );
            break;
        }
        let label = format!("{} · {}", p.name, p.id);
        if !preview.contains(p) {
            out.push(
                Level::Warning,
                label,
                "Offre absente, modifiée ou ambiguë. Refaites une recherche.",
            );
            continue;
        }
        let args = p
            .args()
            .ok_or("Identifiant ou version WinGet non vérifiable.")?;
        progress(format!(
            "{}/{} · Mise à jour de {}",
            i + 1,
            packages.len(),
            p.name
        ));
        match invoke(&args, false) {
            Ok((code, _)) => {
                let (status, restart) = winget::outcome(code, true);
                out.push(
                    status.level,
                    label,
                    format!("{} → {} · {}", p.current, p.available, status.detail),
                );
                out.restart |= restart;
            }
            Err(e) => out.error(label, e),
        }
    }
    out.restart |= updates::pending()?;
    Ok(())
}
