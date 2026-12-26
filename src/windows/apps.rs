//! Windows inventory and a narrowly scoped Windows Installer operation.
//! Never consume command lines or file associations from application metadata.
use super::{Apartment, err, inventory, known_folder, storage};
use crate::apps::*;
use crate::model::{AdminTask, Level, ResultSet};
use ::windows::{
    Management::Deployment::PackageManager,
    System::ProcessorArchitecture,
    Win32::{
        Foundation::ERROR_UNKNOWN_PRODUCT,
        System::{ApplicationInstallationAndServicing::*, Com::COINIT_MULTITHREADED},
        UI::Shell::{FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86},
    },
    core::{HSTRING, PCWSTR, PWSTR},
};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use winreg::{RegKey, enums::*};

const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";

fn msi_property(code: &str, context: MSIINSTALLCONTEXT, key: &str) -> Result<String, u32> {
    let mut buffer = [0u16; 2048];
    let mut len = buffer.len() as u32;
    // SAFETY: NUL-terminated inputs and a bounded writable UTF-16 buffer.
    let result = unsafe {
        MsiGetProductInfoExW(
            &HSTRING::from(code),
            PCWSTR::null(),
            context,
            &HSTRING::from(key),
            Some(PWSTR(buffer.as_mut_ptr())),
            Some(&mut len),
        )
    };
    if result != 0 || len as usize >= buffer.len() {
        return Err(result);
    }
    String::from_utf16(&buffer[..len as usize]).map_err(|_| u32::MAX)
}

fn absent(code: &str) -> bool {
    [
        MSIINSTALLCONTEXT_MACHINE,
        MSIINSTALLCONTEXT_USERMANAGED,
        MSIINSTALLCONTEXT_USERUNMANAGED,
    ]
    .into_iter()
    .all(|context| msi_property(code, context, "State") == Err(ERROR_UNKNOWN_PRODUCT.0))
}

fn managed_folder(path: &Path) -> bool {
    if !storage::local(path) || crate::cleanup::safe_directory(path).is_err() {
        return false;
    }
    [FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86]
        .iter()
        .filter_map(|id| known_folder(id).ok())
        .filter_map(|root| path.strip_prefix(root).ok())
        .any(|rest| {
            rest.components().next().is_some_and(|p| {
                !matches!(
                    p.as_os_str()
                        .to_string_lossy()
                        .to_ascii_lowercase()
                        .as_str(),
                    "common files"
                        | "windowsapps"
                        | "windows defender"
                        | "windows nt"
                        | "windows security"
                        | "modifiablewindowsapps"
                        | "sentinel maintenance"
                )
            })
        })
}

fn verify_msi(p: &Product) -> Option<[u8; 32]> {
    let Identity::Desktop {
        machine: true,
        x86_view,
        key,
    } = &p.id
    else {
        return None;
    };
    if !valid_code(key) || !known_version(&p.version) || !safe_text(&p.publisher) {
        return None;
    }
    let path = p.location.as_deref()?;
    if !managed_folder(path) {
        return None;
    }
    let code = key.to_ascii_uppercase();
    let value = |k| msi_property(&code, MSIINSTALLCONTEXT_MACHINE, k).ok();
    if value("State")? != "5"
        || value("InstalledProductName")? != p.name
        || value("VersionString")? != p.version
        || value("Publisher")? != p.publisher
        || Path::new(&value("InstallLocation")?) != path
        || [
            MSIINSTALLCONTEXT_USERMANAGED,
            MSIINSTALLCONTEXT_USERUNMANAGED,
        ]
        .into_iter()
        .any(|ctx| msi_property(&code, ctx, "State") != Err(ERROR_UNKNOWN_PRODUCT.0))
    {
        return None;
    }
    let package = value("PackageCode")?;
    if !valid_code(&package) {
        return None;
    }
    let bytes = serde_json::to_vec(&(
        &code,
        package,
        x86_view,
        &p.name,
        &p.publisher,
        &p.version,
        path,
        p.repair,
        p.remove,
    ))
    .ok()?;
    Some(Sha256::digest(bytes).into())
}

fn read_record(key: &RegKey, id: Identity) -> Option<Product> {
    // Absent flags have their normal MSI defaults. An unreadable or malformed
    // restriction is never permission to execute a repair or removal.
    let flag = |name: &str| match key.get_value::<u32, _>(name) {
        Ok(0) => Some(false),
        Ok(1) => Some(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(false),
        _ => None,
    };
    let present = |name: &str| !matches!(key.get_raw_value(name),Err(e) if e.kind()==std::io::ErrorKind::NotFound);
    let read = |name: &str| {
        key.get_value::<String, _>(name)
            .ok()
            .filter(|v| safe_text(v))
            .unwrap_or_default()
    };
    if flag("SystemComponent") != Some(false) || present("ParentKeyName") {
        return None;
    }
    let name = read("DisplayName");
    if name.is_empty() {
        return None;
    }
    let mut p = Product::new(id, name, read("DisplayVersion"));
    p.publisher = read("Publisher");
    p.size = key
        .get_value::<u32, _>("EstimatedSize")
        .ok()
        .filter(|n| *n > 0)
        .map(|n| Size::Estimated(u64::from(n) * 1024))
        .unwrap_or(Size::Unknown);
    let path = PathBuf::from(read("InstallLocation"));
    if storage::local(&path) {
        p.location = Some(path);
    }
    let Identity::Desktop {
        machine, x86_view, ..
    } = &p.id
    else {
        return None;
    };
    p.arch = if *machine {
        if *x86_view { "vue x86" } else { "vue x64" }
    } else {
        "vue du compte"
    }
    .into();
    if crate::store::ENABLED || !machine || flag("WindowsInstaller") != Some(true) {
        return Some(p);
    }
    let lower = format!("{} {}", p.name, p.publisher).to_lowercase();
    if [
        "sentinel",
        "runtime",
        "redistributable",
        "framework",
        "driver",
        "pilote",
        "firmware",
        "anti-virus",
        "antivirus",
        "security",
        "defender",
        "windows sdk",
        "windows installer",
        "update for",
        "hotfix",
        "anti-cheat",
        "anticheat",
        "endpoint",
        "vpn",
        "firewall",
        "common files",
        "shared component",
        "protection",
        "visual c++",
        "managed client",
        "sophos",
        "crowdstrike",
        "bitdefender",
        "kaspersky",
        "malwarebytes",
        "mcafee",
        "norton",
        "eset ",
        "système",
        "system component",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
        || present("ReleaseType")
    {
        p.reason = "Composant protégé ou partagé · lecture seule.";
        return Some(p);
    }
    p.repair = flag("NoRepair") == Some(false);
    p.remove = flag("NoRemove") == Some(false);
    p.msi = verify_msi(&p);
    p.reason = match (p.msi.is_some(), p.repair, p.remove) {
        (false, _, _) => "Produit MSI non confirmé, partagé ou emplacement non vérifiable.",
        (true, true, true) => "Windows Installer · produit machine vérifié.",
        (true, false, true) => "Windows Installer · réparation indisponible.",
        (true, true, false) => "Windows Installer · retrait indisponible.",
        _ => "Modifications désactivées par l’éditeur.",
    };
    Some(p)
}

fn desktop(data: &mut Inventory) {
    let mut skipped = 0;
    for (machine, x86_view) in [(true, false), (true, true), (false, false)] {
        // HKCU\Software is shared between the two views on supported Windows.
        let hive = if machine {
            HKEY_LOCAL_MACHINE
        } else {
            HKEY_CURRENT_USER
        };
        let view = if x86_view {
            KEY_WOW64_32KEY
        } else {
            KEY_WOW64_64KEY
        };
        let parent = match RegKey::predef(hive)
            .open_subkey_with_flags(UNINSTALL, view | KEY_ENUMERATE_SUB_KEYS)
        {
            Ok(k) => k,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => {
                skipped += 1;
                continue;
            }
        };
        for (i, key) in parent.enum_keys().enumerate() {
            if i >= 8192 {
                skipped += 1;
                break;
            }
            let Ok(key) = key else {
                skipped += 1;
                continue;
            };
            let Ok(handle) = parent.open_subkey_with_flags(&key, view | KEY_QUERY_VALUE) else {
                skipped += 1;
                continue;
            };
            if let Some(record) = read_record(
                &handle,
                Identity::Desktop {
                    machine,
                    x86_view,
                    key,
                },
            ) {
                data.rows.push(record);
            }
        }
    }
    let mut counts = BTreeMap::new();
    for p in &data.rows {
        if let Identity::Desktop { key, .. } = &p.id
            && valid_code(key)
        {
            *counts.entry(key.to_ascii_uppercase()).or_insert(0) += 1;
        }
    }
    for p in &mut data.rows {
        if let Identity::Desktop { key, .. } = &p.id
            && counts
                .get(&key.to_ascii_uppercase())
                .is_some_and(|n| *n > 1)
        {
            p.msi = None;
            p.reason = "Même référence dans plusieurs installations · lecture seule.";
        }
    }
    if skipped > 0 {
        data.notes.push(format!(
            "Bureau · {skipped} accès incomplet(s) ou limité(s)."
        ));
    }
}

fn packages(data: &mut Inventory) -> Result<(), String> {
    let manager = PackageManager::new().map_err(err)?;
    let installed = manager
        .FindPackagesByUserSecurityId(&HSTRING::new())
        .map_err(err)?;
    let mut skipped = 0;
    let iter = installed.First().map_err(err)?;
    while iter.HasCurrent().map_err(err)? {
        let pkg = iter.Current().map_err(err)?;
        iter.MoveNext().map_err(err)?;
        if pkg.IsFramework().unwrap_or(true)
            || pkg.IsResourcePackage().unwrap_or(true)
            || pkg.IsBundle().unwrap_or(true)
            || pkg.IsOptional().unwrap_or(false)
        {
            continue;
        }
        let Ok(id) = pkg.Id() else {
            skipped += 1;
            continue;
        };
        let Ok(key) = id.FullName() else {
            skipped += 1;
            continue;
        };
        let display = pkg.DisplayName().unwrap_or_default().to_string_lossy();
        let name = if safe_text(&display) {
            display
        } else {
            id.Name().unwrap_or_default().to_string_lossy()
        };
        if !safe_text(&name) {
            skipped += 1;
            continue;
        }
        let version = id
            .Version()
            .map(|v| format!("{}.{}.{}.{}", v.Major, v.Minor, v.Build, v.Revision))
            .unwrap_or_default();
        let mut p = Product::new(Identity::Package(key.to_string_lossy()), name, version);
        p.publisher = pkg
            .PublisherDisplayName()
            .unwrap_or_default()
            .to_string_lossy();
        if !safe_text(&p.publisher) {
            p.publisher.clear();
        }
        p.arch = match id.Architecture().ok() {
            Some(ProcessorArchitecture::X64) => "x64",
            Some(ProcessorArchitecture::X86) => "x86",
            Some(ProcessorArchitecture::Arm64) => "ARM64",
            Some(ProcessorArchitecture::Arm) => "ARM",
            Some(ProcessorArchitecture::Neutral) => "Neutre",
            _ => "",
        }
        .into();
        p.location = pkg
            .InstalledPath()
            .ok()
            .map(|s| PathBuf::from(s.to_string_lossy()))
            .filter(|p| storage::local(p));
        p.reason = "Paquet MSIX du compte · lecture seule.";
        data.rows.push(p);
    }
    if skipped > 0 {
        data.notes
            .push(format!("MSIX · {skipped} paquet(s) ignoré(s)."));
    }
    Ok(())
}

pub fn collect(portables: &[PathBuf], notify: &dyn Fn(String)) -> Result<Inventory, String> {
    let _com = Apartment::new(COINIT_MULTITHREADED)?;
    let mut data = Inventory::default();
    notify("Logiciels du PC et de votre compte".into());
    desktop(&mut data);
    notify("Applications du Store et paquets MSIX".into());
    if packages(&mut data).is_err() {
        data.notes
            .push("Lecture des applications MSIX indisponible sur ce système.".into());
    }
    for path in portables {
        if let Ok(p) = portable(path) {
            data.rows.push(p);
        } else {
            data.notes
                .push("Une application portable a été déplacée ou n’est plus lisible.".into());
        }
    }
    if crate::store::ENABLED {
        data.combine(vec![]);
        return Ok(data);
    }
    notify("Rapprochement avec la source WinGet".into());
    let listing = super::winget::installed().unwrap_or_else(|_| {
        data.notes.push(
            "WinGet absent ou liste non vérifiable. Les autres sources restent visibles.".into(),
        );
        vec![]
    });
    data.combine(listing);
    Ok(data)
}

pub fn pick() -> Result<Option<Product>, String> {
    storage::picker(storage::Choice::Program)?
        .as_deref()
        .map(portable)
        .transpose()
}

fn portable(path: &Path) -> Result<Product, String> {
    const REFUSED: &str = "Choisissez un .exe local, accessible, sans lien ni redirection.";
    if !storage::local(path)
        || !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
    {
        return Err(REFUSED.into());
    }
    crate::cleanup::safe_directory(path.parent().ok_or(REFUSED)?).map_err(err)?;
    let (meta, _held) = storage::info(path, true).map_err(err)?;
    if meta.directory || meta.links != 1 || meta.len == 0 {
        return Err(REFUSED.into());
    }
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| safe_text(s))
        .ok_or(REFUSED)?;
    let version = super::vendor::version_data(path)
        .map(|p| p.1)
        .unwrap_or_default();
    let mut p = Product::new(Identity::Portable(path.to_owned()), name.into(), version);
    p.size = Size::File(meta.len);
    p.location = Some(path.to_owned());
    p.publisher = super::trust::signed_file(path)
        .ok()
        .map(|(_, publisher)| publisher)
        .filter(|s| safe_text(s))
        .unwrap_or_default();
    p.reason = "Fichier choisi manuellement · ni exécution ni suppression.";
    Ok(p)
}

fn target(req: &Request) -> Result<Product, String> {
    const CHANGED: &str = "Produit modifié, absent ou ambigu. Actualisez l’inventaire.";
    if !req.valid() {
        return Err(CHANGED.into());
    }
    let mut record = None;
    for (machine, x86_view) in [(true, false), (true, true), (false, false)] {
        let hive = if machine {
            HKEY_LOCAL_MACHINE
        } else {
            HKEY_CURRENT_USER
        };
        let view = if x86_view {
            KEY_WOW64_32KEY
        } else {
            KEY_WOW64_64KEY
        };
        let path = format!(r"{UNINSTALL}\{}", req.code);
        let handle = match RegKey::predef(hive).open_subkey_with_flags(path, view | KEY_QUERY_VALUE)
        {
            Ok(k) => k,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => return Err(CHANGED.into()),
        };
        if !machine || record.is_some() {
            return Err(CHANGED.into());
        }
        let entry = read_record(
            &handle,
            Identity::Desktop {
                machine,
                x86_view,
                key: req.code.clone(),
            },
        )
        .ok_or(CHANGED)?;
        if entry.request(req.action).as_ref() != Some(req) {
            return Err(CHANGED.into());
        }
        record = Some(entry);
    }
    record.ok_or(CHANGED.into())
}

fn active(path: &Path) -> Result<bool, String> {
    let cim = wmi::WMIConnection::new().map_err(err)?;
    let active = inventory::query(&cim, "SELECT ExecutablePath FROM Win32_Process")?;
    let folder = path.to_string_lossy().trim_end_matches('\\').to_lowercase() + r"\";
    if active.is_empty() {
        return Err("État des processus non vérifiable.".into());
    }
    Ok(active.iter().any(|row| {
        inventory::field(row, "ExecutablePath")
            .to_lowercase()
            .starts_with(&folder)
    }))
}

pub(super) fn apply_checked(req: &Request, out: &mut ResultSet) -> Result<(), String> {
    let p = target(req)?;
    if super::updates::pending()? {
        return Err("Redémarrage déjà nécessaire. Relancez l’inventaire après redémarrage.".into());
    }
    let folder = p.location.as_deref().ok_or("Emplacement non vérifié.")?;
    if active(folder)? || files_in_use(folder)? {
        return Err(
            "Application ouverte ou fichiers utilisés. Fermez-la avant de réessayer.".into(),
        );
    }
    let dir = super::system_dir()?;
    let program = dir.join("msiexec.exe");
    let mode = match req.action {
        Action::Repair => "/fomus",
        Action::Remove => "/x",
    };
    // No shell and no UninstallString. Resolve the product again after the
    // process check; the sole variable argument is a strict MSI product GUID.
    target(req)?;
    let status = Command::new(program)
        .current_dir(dir)
        .args([
            mode,
            &req.code,
            "/qn",
            "/norestart",
            "REBOOT=ReallySuppress",
            "MSIRESTARTMANAGERCONTROL=DisableShutdown",
        ])
        .creation_flags(::windows::Win32::System::Threading::CREATE_NO_WINDOW.0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(err)?;
    let code = status
        .code()
        .ok_or("Windows Installer s’est arrêté sans résultat.")?;
    out.restart = matches!(code, 3010 | 1641);
    let status = crate::apps::installer_result(code)?;
    if out.restart {
        out.push(Level::Warning, "Redémarrage requis", status);
        return Ok(());
    }
    match req.action {
        Action::Repair => {
            target(req).map_err(
                |_| "Réparation annoncée, mais produit non confirmé au second inventaire.",
            )?;
            out.push(
                Level::Ok,
                "Réparation",
                "Windows Installer a terminé et le produit est toujours enregistré.",
            );
        }
        Action::Remove => {
            if !absent(&req.code) {
                return Err(
                    "Le produit est encore enregistré ou son retrait n’est pas vérifiable.".into(),
                );
            }
            out.push(
                Level::Ok,
                "Retrait",
                "Désinstallation confirmée par Windows Installer.",
            );
        }
    }
    Ok(())
}

pub fn apply(p: &Product, req: &Request) -> Result<(String, bool, Option<PathBuf>), String> {
    if crate::store::ENABLED {
        return Err(crate::store::READ_ONLY.into());
    }
    let _com = Apartment::new(COINIT_MULTITHREADED)?;
    if super::elevation::status() != Some(true) {
        return Err("Session administrateur du même compte requise.".into());
    }
    let out = super::elevation::run(&AdminTask::Product(req.clone()), &|_| {})?;
    let first = out
        .findings
        .first()
        .ok_or("Résultat absent. Actualisez l’inventaire.")?;
    if out.level() >= Level::Error {
        return Err(first.detail.clone());
    }
    let remainder = p
        .location
        .as_ref()
        .filter(|dir| {
            req.action == Action::Remove
                && !out.restart
                && managed_folder(dir)
                && std::fs::read_dir(dir)
                    .is_ok_and(|mut entries| entries.next().is_some_and(|e| e.is_ok()))
        })
        .cloned();
    Ok((first.detail.clone(), out.restart, remainder))
}

#[cfg(test)]
#[test]
#[ignore = "Read-only inventory on the disposable Windows runner."]
fn live_inventory() {
    let data = collect(&[], &|s| println!("{s}")).unwrap();
    let desktop = data
        .rows
        .iter()
        .filter(|p| p.source() == Source::Desktop)
        .count();
    let packages = data
        .rows
        .iter()
        .filter(|p| p.source() == Source::Store)
        .count();
    let winget = data.rows.iter().filter(|p| p.winget.is_some()).count();
    let verified = data.rows.iter().filter(|p| p.msi.is_some()).count();
    assert!(desktop > 0);
    assert!(
        data.rows
            .iter()
            .filter(|p| p.msi.is_some())
            .all(|p| matches!(p.id, Identity::Desktop { machine: true, .. }))
    );
    println!(
        "Desktop={desktop}; MSIX={packages}; WinGet={winget}; verified MSI={verified}; incomplete={}",
        data.notes.len()
    );
}

#[cfg(test)]
#[test]
#[ignore = "Only the Atlas fixture created by this GitHub-hosted CI job."]
fn live_fixture() {
    const CODE: &str = "{CBA392DE-9593-4E3A-911F-7C585E5358FC}";
    assert_eq!(std::env::var("GITHUB_ACTIONS").as_deref(), Ok("true"));
    assert_eq!(
        std::env::var("RUNNER_ENVIRONMENT").as_deref(),
        Ok("github-hosted")
    );
    assert_eq!(std::env::var("SENTINEL_TEST_PRODUCT").as_deref(), Ok(CODE));
    let dir = known_folder(&FOLDERID_ProgramFiles)
        .unwrap()
        .join("AtlasInventoryFixture-5358FC");
    let file = dir.join("fixture.txt");
    let content = include_str!("../../tests/fixtures/inventory.txt").trim();
    assert_eq!(std::fs::read_to_string(&file).unwrap().trim(), content);
    let load = || {
        let mut data = Inventory::default();
        desktop(&mut data);
        data.rows
            .into_iter()
            .find(|p| matches!(&p.id,Identity::Desktop{key,..} if key==CODE))
    };
    let p = load().expect("MSI absent de l’inventaire.");
    assert_eq!(p.name, "Atlas Inventory Fixture");
    assert_eq!(p.location.as_deref(), Some(dir.as_path()));
    assert!(matches!(measure(&p).unwrap(),Size::Folder{bytes,partial:false,..} if bytes>0));
    let portable_dir = tempfile::tempdir().unwrap();
    let local_copy = portable_dir.path().join("DemoPortable.exe");
    std::fs::copy(std::env::current_exe().unwrap(), &local_copy).unwrap();
    let portable_row = portable(&local_copy).unwrap();
    assert!(matches!(portable_row.size,Size::File(n) if n>0));
    assert!(portable_row.request(Action::Repair).is_none());
    assert!(portable(&file).is_err());
    println!("MSI folder measured; portable file inventoried without running it.");
    if p.msi.is_none() {
        for name in [
            "State",
            "PackageCode",
            "InstalledProductName",
            "InstallLocation",
            "Publisher",
            "VersionString",
        ] {
            println!(
                "Fixture: {name} {:?}",
                msi_property(CODE, MSIINSTALLCONTEXT_MACHINE, name)
            );
        }
    }
    let repair = p.request(Action::Repair).expect("MSI de test non vérifié");
    let mut stale = repair.clone();
    stale.fingerprint[0] ^= 1;
    assert!(target(&stale).is_err());
    // Test a locked data file, not executable code. This directory was
    // created by the disposable MSI above and checked by the workflow.
    let library = dir.join("fixture-locked.dll");
    let lock = std::fs::File::create_new(&library).unwrap();
    assert!(
        apply(&p, &repair)
            .unwrap_err()
            .contains("fichiers utilisés")
    );
    drop(lock);
    assert!(!files_in_use(&dir).unwrap());
    std::fs::remove_file(library).unwrap();
    println!("Locked fixture file: maintenance refused, lock released by test.");
    std::fs::remove_file(&file).unwrap();
    let (_, restart, _) = apply(&p, &repair).expect("Échec de la réparation de la fixture");
    assert!(!restart);
    assert_eq!(std::fs::read_to_string(&file).unwrap().trim(), content);
    let p = load().unwrap();
    let remove = p.request(Action::Remove).unwrap();
    let (_, restart, _) = apply(&p, &remove).expect("Échec du retrait de la fixture");
    assert!(!restart && !file.exists() && load().is_none());
    assert!(target(&remove).is_err());
    println!(
        "MSI fixture verified: stale preview refused, file repaired, product removed, replay refused."
    );
}

// Query only: no RmShutdown or restart. Limit file names and use one group
// per product. Windows Installer remains responsible for late locks.
fn files_in_use(path: &Path) -> Result<bool, String> {
    use ::windows::Win32::{
        Foundation::{ERROR_MORE_DATA, ERROR_SUCCESS},
        System::RestartManager::*,
    };
    const FAILED: &str =
        "Occupation des fichiers non vérifiable. Réessayez après fermeture des applications.";
    let tree = crate::storage::measure_folder(path, 4096, |_| true).map_err(|_| FAILED)?;
    let names = tree
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, n)| n.folder.is_none())
        .filter_map(|(i, _)| {
            let p = tree.path(i);
            let ext = p.extension()?.to_str()?;
            matches!(ext.to_ascii_lowercase().as_str(), "dll" | "exe" | "ocx").then_some(p)
        })
        .take(256)
        .collect::<Vec<_>>();
    if names.is_empty() {
        return Ok(false);
    }
    for path in &names {
        match storage::info(path, true) {
            Ok(_) => (),
            Err(e) if matches!(e.raw_os_error(), Some(32 | 33)) => return Ok(true),
            Err(_) => return Err(FAILED.into()),
        }
    }
    let names = names
        .iter()
        .map(|p| HSTRING::from(p.as_os_str()))
        .collect::<Vec<_>>();
    let files = names.iter().map(|s| PCWSTR(s.as_ptr())).collect::<Vec<_>>();
    let mut id = 0;
    let mut key = [0u16; CCH_RM_SESSION_KEY as usize + 1];
    // SAFETY: the session key buffer includes the trailing NUL, and the
    // HSTRING storage outlives the registration and query calls.
    unsafe {
        if RmStartSession(&mut id, None, PWSTR(key.as_mut_ptr())) != ERROR_SUCCESS {
            return Err(FAILED.into());
        }
        let mut needed = 0;
        let mut capacity = 0;
        let mut reason = 0;
        let result = if RmRegisterResources(id, Some(&files), None, None) == ERROR_SUCCESS {
            match RmGetList(id, &mut needed, &mut capacity, None, &mut reason) {
                ERROR_SUCCESS | ERROR_MORE_DATA => Ok(needed > 0 || reason != 0),
                _ => Err(FAILED.into()),
            }
        } else {
            Err(FAILED.into())
        };
        let _ = RmEndSession(id);
        result
    }
}

pub fn measure(product: &Product) -> Result<Size, String> {
    let path = product
        .location
        .as_deref()
        .ok_or("Emplacement non déclaré.")?;
    // Do not turn a software record into a scan of a whole disk, user
    // profile, Windows or a network location. This never runs elevated.
    if !managed_folder(path) {
        return Err("Mesure limitée aux dossiers locaux d’applications dans Program Files. Utilisez Stockage pour un autre emplacement.".into());
    }
    let tree = crate::storage::measure_folder(path, 100_000, |_| true)?;
    let size = tree.nodes[0].size;
    Ok(Size::Folder {
        bytes: size.bytes,
        allocated: size.allocated,
        partial: tree.skipped.partial() || tree.skipped.excluded > 0,
    })
}
