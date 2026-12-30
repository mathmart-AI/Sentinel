use super::{err, http, known_folder};
use crate::{
    model::{Level, Progress, ResultSet},
    release::{self, Lookup, Release},
};
use ::windows::Win32::UI::Shell::{FOLDERID_Downloads, IsUserAnAdmin};
use sha2::{Digest, Sha256};
use std::io::Write;

pub(crate) fn latest() -> Result<Option<Release>, String> {
    static PROBES: std::sync::LazyLock<release::probes::Probes> =
        std::sync::LazyLock::new(Default::default);
    PROBES.read(query_latest)
}

fn query_latest() -> Result<Option<Release>, String> {
    let mut buffer = Vec::new();
    http::get(
        "api.github.com",
        release::LATEST,
        1_000_000,
        &mut buffer,
        |_| {},
    )?;
    release::check(&buffer, env!("CARGO_PKG_VERSION"))
}

pub(super) fn check(out: &mut ResultSet, progress: &Progress) {
    progress("Sentinel · recherche d’une version stable sur GitHub".into());
    match latest() {
        Ok(Some(update)) => {
            out.push(
                Level::Info,
                "Sentinel",
                format!("Version {} disponible sur GitHub.", update.version),
            );
            out.release = Lookup::Available(update);
        }
        Ok(None) => {
            out.release = Lookup::Current;
            out.push(
                Level::Info,
                "Sentinel",
                "Aucune version stable plus récente sur GitHub.",
            );
        }
        Err(e) => out.push(Level::Info, "Version Sentinel non vérifiée", e),
    }
}

pub(super) fn fetch(
    expected: &Release,
    install: bool,
    out: &mut ResultSet,
    progress: &Progress,
) -> Result<(), String> {
    if unsafe { IsUserAnAdmin().as_bool() } {
        return Err("Téléchargez depuis une session normale de Sentinel.".into());
    }
    progress("Vérification de la dernière version de Sentinel".into());
    let release = query_latest()?
        .filter(|v| v == expected)
        .ok_or("La version disponible a changé. Actualisez.")?;
    let folder = known_folder(&FOLDERID_Downloads)?;
    crate::cleanup::safe_directory(&folder).map_err(err)?;
    let path = folder.join(release.file());
    if !path.try_exists().map_err(err)? {
        download(&release, &folder, progress)?;
    }
    let _guard = verified_file(&path, &release)?;
    if install {
        progress("Setup vérifié · autorisez la mise à jour dans Windows".into());
        launch(&path)?;
        super::elevation::disconnect_for_update();
        out.setup_launched = true;
        out.push(
            Level::Info,
            "Mise à jour lancée",
            format!(
                "Setup {} vérifié. Sentinel se rouvrira à la fin de l’installation.",
                release.version
            ),
        );
        return Ok(());
    }
    out.push(
        Level::Ok,
        "Setup vérifié",
        format!(
            "{} · SHA-256 : {}. Fermez Sentinel avant de lancer ce fichier depuis Téléchargements.",
            release.file(),
            release.sha256
        ),
    );
    Ok(())
}

// Launch only via the desktop shell, never through the elevated worker.
// Keep a non-shareable-for-write/delete handle through ShellExecuteEx.
// Recheck even a pre-existing, identically named file, including its MOTW.
fn verified_file(path: &std::path::Path, expected: &Release) -> Result<std::fs::File, String> {
    use ::windows::Win32::Storage::FileSystem::{FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ};
    use std::{io::Read, os::windows::fs::OpenOptionsExt};
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
        .share_mode(FILE_SHARE_READ.0)
        .open(path)
        .map_err(err)?;
    let meta = file.metadata().map_err(err)?;
    let invalid = "Setup existant non vérifiable. Aucun lancement ni écrasement. Vérifiez le dossier Téléchargements.";
    if !meta.is_file() || crate::cleanup::is_link(&meta) || meta.len() != expected.bytes {
        return Err(invalid.into());
    }
    let mut hash = Sha256::new();
    if std::io::copy(&mut file, &mut hash).map_err(err)? != expected.bytes
        || format!("{:x}", hash.finalize()) != expected.sha256
    {
        return Err(invalid.into());
    }
    let mut zone = path.as_os_str().to_os_string();
    zone.push(":Zone.Identifier");
    let mut content = String::new();
    std::fs::File::open(zone)
        .and_then(|f| f.take(4096).read_to_string(&mut content))
        .map_err(|_| invalid)?;
    if content.lines().next() != Some("[ZoneTransfer]")
        || content
            .lines()
            .filter(|l| l.starts_with("ZoneId="))
            .collect::<Vec<_>>()
            != ["ZoneId=3"]
    {
        return Err(invalid.into());
    }
    Ok(file)
}

fn launch(path: &std::path::Path) -> Result<(), String> {
    use ::windows::{
        Win32::{
            Foundation::CloseHandle,
            UI::{
                Shell::{
                    SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
                },
                WindowsAndMessaging::SW_SHOWNORMAL,
            },
        },
        core::{HSTRING, PCWSTR, w},
    };
    let setup = HSTRING::from(path.as_os_str());
    let system = HSTRING::from(super::system_dir()?.as_os_str());
    let mut launch = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC | SEE_MASK_NOCLOSEPROCESS,
        lpVerb: w!("open"),
        lpFile: PCWSTR(setup.as_ptr()),
        lpParameters: w!("/SENTINELUPDATE"),
        lpDirectory: PCWSTR(system.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe {
        ShellExecuteExW(&mut launch)
            .map_err(|e| format!("Lancement annulé ou refusé par Windows · {e}"))?;
        if launch.hProcess.is_invalid() {
            return Err("Ouverture de l’assistant non confirmée.".into());
        }
        let _ = CloseHandle(launch.hProcess);
    }
    Ok(())
}

fn download(
    release: &Release,
    folder: &std::path::Path,
    progress: &Progress,
) -> Result<(), String> {
    let target = folder.join(release.file());
    if target.try_exists().map_err(err)? {
        return Err("Ce Setup existe déjà dans Téléchargements. Rien n’a été écrasé.".into());
    }
    let mut file = tempfile::Builder::new()
        .prefix("Sentinel-")
        .suffix(".part")
        .tempfile_in(folder)
        .map_err(err)?;
    progress(format!("Téléchargement de Sentinel {}", release.version));
    http::get(
        "api.github.com",
        &release.path(),
        release.bytes,
        &mut file,
        |_| {},
    )?;
    file.flush().map_err(err)?;
    use std::io::Seek;
    file.rewind().map_err(err)?;
    let mut hash = Sha256::new();
    if std::io::copy(&mut file, &mut hash).map_err(err)? != release.bytes
        || format!("{:x}", hash.finalize()) != release.sha256
    {
        return Err("Téléchargement invalide : empreinte ou taille différente.".into());
    }
    // Preserve Mark of the Web. Fail closed on volumes without ADS support.
    let mut zone = file.path().as_os_str().to_os_string();
    zone.push(":Zone.Identifier");
    std::fs::write(zone, b"[ZoneTransfer]\r\nZoneId=3\r\n")
        .map_err(|_| "Impossible de marquer le fichier comme téléchargement Internet.")?;
    file.persist_noclobber(target)
        .map_err(|_| "Enregistrement impossible. Vérifiez le dossier Téléchargements.")?;
    Ok(())
}

#[test]
fn installer_must_match_size_digest_and_internet_zone_and_remain_locked() {
    let temp = tempfile::tempdir().unwrap();
    let data = b"fixture: never run";
    let setup = Release {
        asset_id: 42,
        version: "5.4.0".into(),
        bytes: data.len() as u64,
        sha256: format!("{:x}", Sha256::digest(data)),
    };
    let path = temp.path().join(setup.file());
    std::fs::write(&path, data).unwrap();
    assert!(verified_file(&path, &setup).is_err());
    let zone = temp
        .path()
        .join(format!("{}:Zone.Identifier", setup.file()));
    std::fs::write(&zone, b"[ZoneTransfer]\r\nZoneId=3\r\n").unwrap();
    let guard = verified_file(&path, &setup).unwrap();
    assert!(std::fs::write(&path, b"altered").is_err());
    drop(guard);
    std::fs::write(&path, vec![0; data.len()]).unwrap();
    assert!(verified_file(&path, &setup).is_err());
    std::fs::write(&path, b"short").unwrap();
    assert!(verified_file(&path, &setup).is_err());
}

#[test]
#[ignore = "Canal stable public de Sentinel ; le Setup reste dans un dossier temporaire"]
fn live_stable_channel() {
    let mut metadata = Vec::new();
    http::get(
        "api.github.com",
        release::LATEST,
        1_000_000,
        &mut metadata,
        |_| {},
    )
    .unwrap();
    let published = release::check(&metadata, "5.6.0")
        .unwrap()
        .expect("Une version plus récente doit être détectée depuis la 5.6");
    if let Ok(expected) = std::env::var("SENTINEL_EXPECTED_TAG")
        && !expected.is_empty()
    {
        assert_eq!(format!("v{}", published.version), expected);
    }
    let remote = published
        .version
        .split('.')
        .map(|s| s.parse::<u32>().unwrap())
        .collect::<Vec<_>>();
    for (previous, expected) in [
        ("5.7.0", remote.as_slice() > &[5, 7, 0]),
        ("5.8.0-preview.1", remote.as_slice() >= &[5, 8, 0]),
        ("5.8.0", remote.as_slice() > &[5, 8, 0]),
        ("5.9.0", remote.as_slice() > &[5, 9, 0]),
        ("6.0.0", remote.as_slice() > &[6, 0, 0]),
        ("6.0.1", remote.as_slice() > &[6, 0, 1]),
        ("6.1.0", remote.as_slice() > &[6, 1, 0]),
        ("6.2.0", remote.as_slice() > &[6, 2, 0]),
        ("6.3.0", remote.as_slice() > &[6, 3, 0]),
        ("6.4.0-preview.1", remote.as_slice() >= &[6, 4, 0]),
        ("6.4.0", remote.as_slice() > &[6, 4, 0]),
        ("6.5.0-preview.1", remote.as_slice() >= &[6, 5, 0]),
        ("6.5.0", remote.as_slice() > &[6, 5, 0]),
        ("6.6.0-preview.1", remote.as_slice() >= &[6, 6, 0]),
        ("7.0.0-preview.1", remote.as_slice() >= &[7, 0, 0]),
    ] {
        assert_eq!(
            release::check(&metadata, previous).unwrap(),
            expected.then_some(published.clone())
        );
        println!("Client {previous}: mise à jour disponible = {expected}");
    }
    assert_eq!(
        release::check(&metadata, &published.version).unwrap(),
        None,
        "Ne pas reproposer la même version"
    );
    let temp = tempfile::tempdir().unwrap();
    download(&published, temp.path(), &|_| {}).unwrap();
    let _locked = verified_file(&temp.path().join(published.file()), &published).unwrap();
    println!(
        "Sentinel 5.6.0 -> {} : Setup et marquage Internet vérifiés, sans lancement.",
        published.version
    );
}

#[test]
#[ignore = "CDN publics ; aucune exécution ni installation"]
fn live_downloads() {
    use crate::{drivers::Family, packages};
    let mut metadata = Vec::new();
    http::get(
        "api.github.com",
        release::LATEST,
        1_000_000,
        &mut metadata,
        |_| {},
    )
    .unwrap();
    let published = release::check(&metadata, "0.0.0")
        .unwrap()
        .expect("Setup stable");
    println!(
        "Verified GitHub repository ID: latest {}",
        published.version
    );
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path();
    let setup = Release {
        asset_id: 922307330,
        version: "5.2.0".into(),
        bytes: 2801608,
        sha256: "1c6b726432f4033c6d7c3d824263928afeb10d871c4192b1aa01df3e7dd4c084".into(),
    };
    download(&setup, folder, &|_| {}).unwrap();
    verified_file(&folder.join(setup.file()), &setup).unwrap();
    assert!(
        std::fs::read_to_string(folder.join(format!("{}:Zone.Identifier", setup.file())))
            .unwrap()
            .contains("ZoneId=3")
    );
    assert!(download(&setup, folder, &|_| {}).is_err());
    let ethernet = Family::Ethernet.component();
    let cab = ethernet.bundle.source();
    let mut buffer = tempfile::tempfile_in(folder).unwrap();
    http::get(cab.host, cab.path, cab.bytes, &mut buffer, |_| {}).unwrap();
    let root = folder.join("ethernet");
    packages::unpack(ethernet.bundle, buffer, &root).unwrap();
    assert!(root.join(ethernet.inf).is_file());
}
