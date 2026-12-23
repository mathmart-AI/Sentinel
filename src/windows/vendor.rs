//! Only update existing products matching a signed recipe. Keep the
//! original user for per-user installs. No command line is accepted via IPC.
use super::{err, http, known_folder, system_dir, trust, updates};
use crate::{
    distribution::{App, Arch, Engine, Scope, numeric},
    model::{Level, Progress, ResultSet},
    vendors::Installed,
    winget::{Attempt, Package},
};
use ::windows::Win32::{
    System::Threading::CREATE_NO_WINDOW,
    UI::Shell::{FOLDERID_ProgramFiles, IsUserAnAdmin},
};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::Seek,
    os::windows::process::CommandExt,
    path::Path,
    process::{Command, Stdio},
};
use winreg::{RegKey, enums::*};

const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";

pub(super) fn installed(apps: &[App]) -> Vec<Installed> {
    let mut keys = std::collections::BTreeSet::new();
    let mut result = vec![];
    for a in apps {
        if !keys.insert(a.product.to_ascii_lowercase()) {
            continue;
        }
        for (hive, scope) in [
            (HKEY_LOCAL_MACHINE, Scope::Machine),
            (HKEY_CURRENT_USER, Scope::User),
        ] {
            for (view, arch) in [(KEY_WOW64_64KEY, Arch::X64), (KEY_WOW64_32KEY, Arch::X86)] {
                // HKCU\Software is shared between views. It cannot prove
                // bitness: accept a user recipe only for our x64-only app.
                if scope == Scope::User && arch != Arch::X64 {
                    continue;
                }
                let Ok(k) = RegKey::predef(hive).open_subkey_with_flags(
                    format!(r"{UNINSTALL}\{}", a.product),
                    KEY_QUERY_VALUE | view,
                ) else {
                    continue;
                };
                let read = |s: &str| k.get_value::<String, _>(s).unwrap_or_default();
                if k.get_value::<u32, _>("SystemComponent")
                    .is_ok_and(|v| v != 0)
                    || !read("ParentKeyName").is_empty()
                {
                    continue;
                }
                let name = read("DisplayName");
                let publisher = read("Publisher");
                let version = read("DisplayVersion");
                if crate::winget::Software::new(&name, &version, &publisher).is_none() {
                    continue;
                }
                let mut language = k
                    .get_value::<u32, _>("Language")
                    .ok()
                    .and_then(|v| u16::try_from(v).ok());
                if a.engine == Engine::Winrar && scope == Scope::Machine && arch == Arch::X64 {
                    language = winrar_language(&version, language);
                }
                result.push(Installed {
                    name,
                    publisher,
                    product: a.product.clone(),
                    version,
                    arch,
                    scope,
                    language,
                });
            }
        }
    }
    result
}

// Read an embedded version resource as data, not code. Callers verify the local path.
pub(super) fn version_data(path: &Path) -> Option<(u16, String)> {
    use windows::{
        Win32::Storage::FileSystem::{
            GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
        },
        core::HSTRING,
    };
    let name = HSTRING::from(path.as_os_str());
    let size = unsafe { GetFileVersionInfoSizeW(&name, None) };
    if !(1..=4_000_000).contains(&size) {
        return None;
    }
    let mut buffer = vec![0u32; (size as usize).div_ceil(4)];
    unsafe {
        GetFileVersionInfoW(&name, None, size, buffer.as_mut_ptr().cast()).ok()?;
    }
    let query = |field: &str, unit: usize| {
        let mut ptr = std::ptr::null_mut();
        let mut count = 0;
        unsafe {
            VerQueryValueW(
                buffer.as_ptr().cast(),
                &HSTRING::from(field),
                &mut ptr,
                &mut count,
            )
        }
        .ok()
        .ok()?;
        let base = buffer.as_ptr() as usize;
        let offset = (ptr as usize).checked_sub(base)?;
        let bytes = (count as usize).checked_mul(unit)?;
        if bytes == 0
            || offset.checked_add(bytes)? > size as usize
            || bytes % 2 != 0
            || offset % 2 != 0
        {
            return None;
        }
        // SAFETY: size, address and alignment checked against our u32 buffer.
        Some(unsafe { std::slice::from_raw_parts(ptr.cast::<u16>(), bytes / 2) }.to_vec())
    };
    let table = query(r"\VarFileInfo\Translation", 1)?;
    let &[language, page] = table.as_slice() else {
        return None;
    };
    let value = query(
        &format!(r"\StringFileInfo\{language:04x}{page:04x}\ProductVersion"),
        2,
    )?;
    let v = String::from_utf16(&value)
        .ok()?
        .trim_end_matches('\0')
        .trim()
        .to_owned();
    numeric(&v)?;
    Some((language, v))
}

fn program_version(folder: &str, exe: &str, org: &str) -> Option<(u16, String)> {
    let dir = known_folder(&FOLDERID_ProgramFiles).ok()?.join(folder);
    crate::cleanup::safe_directory(&dir).ok()?;
    let path = dir.join(exe);
    let (_guard, signer) = trust::signed_file(&path).ok()?;
    if signer != org {
        return None;
    }
    version_data(&path)
}

fn winrar_language(version: &str, registered: Option<u16>) -> Option<u16> {
    use std::io::Read;
    let (language, file) = program_version("WinRAR", "WinRAR.exe", "win.rar GmbH")?;
    if numeric(&file) != numeric(version) {
        return None;
    }
    let path = known_folder(&FOLDERID_ProgramFiles)
        .ok()?
        .join("WinRAR")
        .join("winrar.lng");
    let observed = match std::fs::symlink_metadata(&path) {
        Ok(meta)
            if meta.is_file() && !crate::cleanup::is_link(&meta) && meta.len() <= 1_000_000 =>
        {
            let mut raw = Vec::new();
            File::open(path)
                .ok()?
                .take(1_000_001)
                .read_to_end(&mut raw)
                .ok()?;
            crate::vendors::translation(&raw)?
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            // Some localizations are built in. An English version resource
            // alone does not distinguish an English installation from those.
            if language == 1033 {
                return registered;
            }
            language
        }
        _ => return None,
    };
    registered.is_none_or(|v| v == observed).then_some(observed)
}

pub(super) fn hub_version() -> Option<String> {
    program_version("LGHUB", "lghub.exe", "Logitech Inc").map(|(_, version)| version)
}

fn matches_local(a: &App, expected: &str) -> bool {
    let entries = installed(std::slice::from_ref(a));
    matches!(entries.as_slice(),[item] if item.matches(a)&&numeric(&item.version)==numeric(expected))
}

fn download(
    a: &App,
    root: &Path,
    progress: &Progress,
) -> Result<(std::path::PathBuf, File), String> {
    let (host, path) = a.location.endpoint();
    let target = root.join("update.exe");
    let mut buffer = File::create_new(&target).map_err(err)?;
    progress(format!(
        "{} · téléchargement éditeur · {}",
        a.id,
        crate::model::bytes(a.bytes)
    ));
    http::get(host, &path, a.bytes, &mut buffer, |_| {})?;
    buffer.sync_all().map_err(err)?;
    drop(buffer);
    let zone = root.join("update.exe:Zone.Identifier");
    std::fs::write(&zone, b"[ZoneTransfer]\r\nZoneId=3\r\n").map_err(err)?;
    let (mut guard, signer) = trust::downloaded(&target)?;
    let mut hash = Sha256::new();
    guard.rewind().map_err(err)?;
    if signer != a.signer
        || std::io::copy(&mut guard, &mut hash).map_err(err)? != a.bytes
        || format!("{:x}", hash.finalize()) != a.sha256
        || std::fs::read_to_string(zone).map_err(err)? != "[ZoneTransfer]\r\nZoneId=3\r\n"
    {
        return Err("Signature, origine ou empreinte du paquet non confirmée.".into());
    }
    Ok((target, guard))
}

fn command(engine: Engine, path: &Path) -> Result<Command, String> {
    let mut c = Command::new(path);
    c.args(match engine {
        Engine::Inno => &[
            "/VERYSILENT",
            "/SUPPRESSMSGBOXES",
            "/NORESTART",
            "/RESTARTEXITCODE=3010",
            "/NOCLOSEAPPLICATIONS",
            "/NORESTARTAPPLICATIONS",
            "/SP-",
        ][..],
        Engine::Nullsoft => &["/S"],
        Engine::Winrar => &["-s1"],
        Engine::Geforce => &["-s", "-n", "-upgrade", "-skipGFNLaunch"],
    });
    c.current_dir(system_dir()?)
        .creation_flags(CREATE_NO_WINDOW.0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    Ok(c)
}

fn try_update(p: &Package, progress: &Progress) -> Result<i32, String> {
    let route = p.route.as_ref().ok_or("Fiche absente.")?;
    let a = &route.app;
    let elevated = unsafe { IsUserAnAdmin().as_bool() };
    if elevated != (a.scope == Scope::Machine)
        || !p.id.eq_ignore_ascii_case(&a.id)
        || numeric(&p.available) != numeric(&a.version)
        || numeric(&p.current).is_none()
        || numeric(&p.current) >= numeric(&a.version)
        || !matches_local(a, &p.current)
    {
        return Err("Produit, version ou portée modifiés. Actualisez le catalogue.".into());
    }
    let base = if elevated {
        known_folder(&FOLDERID_ProgramFiles)?
    } else {
        super::local()?
    };
    crate::cleanup::safe_directory(&base).map_err(err)?;
    let dir = tempfile::Builder::new()
        .prefix("Sentinel-Package-")
        .tempdir_in(base)
        .map_err(err)?;
    let (path, _guard) = download(a, dir.path(), progress)?;
    if updates::pending()?
        || !matches_local(a, &p.current)
        || super::winget::vendor_policy().is_err()
        || !super::feed::authoritative()?.apps.contains(a)
    {
        return Err("Redémarrage, règle ou offre modifiée avant installation.".into());
    }
    progress(format!("{} · installation signée · {}", a.id, a.signer));
    let code = command(a.engine, &path)?
        .status()
        .map_err(err)?
        .code()
        .ok_or("Installation interrompue.")?;
    Ok(code)
}

pub(super) fn run(p: &Package, out: &mut ResultSet, progress: &Progress) {
    let label = format!("Application · {}", p.id);
    let status = try_update(p, progress);
    let code = status.as_ref().ok().copied();
    out.app_attempts.push(Attempt::new(p, code));
    match status {
        Ok(0) => {
            let app = &p.route.as_ref().expect("verified recipe").app;
            for step in 0..=3 {
                if step > 0 {
                    std::thread::sleep(std::time::Duration::from_secs(2));
                }
                if matches_local(app, &app.version) {
                    out.push(
                        Level::Info,
                        label,
                        format!(
                            "{} → {} · Éditeur · version installée confirmée.",
                            p.current, app.version
                        ),
                    );
                    return;
                }
            }
            out.push(
                Level::Warning,
                label,
                format!(
                    "{} → {} · Éditeur : version non confirmée après installation.",
                    p.current, app.version
                ),
            );
        }
        Ok(3010 | 1641) => {
            out.restart = true;
            out.push(
                Level::Warning,
                label,
                "Éditeur · redémarrage demandé. Contrôlez la version après redémarrage.",
            );
        }
        Ok(code) => out.push(
            Level::Warning,
            label,
            format!("Éditeur · installation non confirmée (0x{code:08X})."),
        ),
        Err(e) => out.push(
            Level::Warning,
            label,
            format!("Éditeur · installation non lancée : {e}"),
        ),
    }
}

#[test]
#[ignore = "Read-only online check; verify and discard approved downloads, never run them."]
fn live_signed_catalog() {
    let index = super::feed::authoritative().expect("signed live catalog");
    assert!(!index.apps.is_empty() && !index.drivers.is_empty());
    let mut verified = 0;
    for app in &index.apps {
        let dir = tempfile::tempdir().unwrap();
        let (target, guard) = download(app, dir.path(), &|s| println!("{s}"))
            .unwrap_or_else(|e| panic!("{} {} · {e}", app.id, app.version));
        assert_eq!(std::fs::metadata(&target).unwrap().len(), app.bytes);
        assert!(File::options().write(true).open(&target).is_err());
        drop(guard);
        dir.close().unwrap();
        verified += 1;
    }
    println!(
        "{verified} packages verified and discarded · revision {}",
        index.issued
    );
}
