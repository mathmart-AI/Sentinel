use super::{err, http, known_folder};
use crate::{
    model::{Level, Progress, ResultSet},
    release::{self, Release},
};
use ::windows::Win32::UI::Shell::{FOLDERID_Downloads, IsUserAnAdmin};
use sha2::{Digest, Sha256};
use std::io::Write;

pub(super) fn latest() -> Result<Option<Release>, String> {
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
            out.release = Some(update);
        }
        Ok(None) => out.push(
            Level::Info,
            "Sentinel",
            "Aucune version stable plus récente sur GitHub.",
        ),
        Err(e) => out.push(Level::Info, "Version Sentinel non vérifiée", e),
    }
}

pub(super) fn fetch(
    expected: &Release,
    out: &mut ResultSet,
    progress: &Progress,
) -> Result<(), String> {
    if unsafe { IsUserAnAdmin().as_bool() } {
        return Err("Téléchargez depuis une session normale de Sentinel.".into());
    }
    progress("Vérification de la dernière version de Sentinel".into());
    let release = latest()?
        .filter(|v| v == expected)
        .ok_or("La version disponible a changé. Actualisez.")?;
    let folder = known_folder(&FOLDERID_Downloads)?;
    download(&release, &folder, progress)?;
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
        "github.com",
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
#[ignore = "CDN publics ; aucune exécution ni installation"]
fn live_downloads() {
    use crate::{drivers::Family, packages};
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path();
    let setup = Release {
        version: "5.2.0".into(),
        bytes: 2801608,
        sha256: "1c6b726432f4033c6d7c3d824263928afeb10d871c4192b1aa01df3e7dd4c084".into(),
    };
    download(&setup, folder, &|_| {}).unwrap();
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
