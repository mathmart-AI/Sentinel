//! Opt-in checks against the Windows providers. These tests never invoke
//! the UAC worker, install updates, create restore points or run antivirus scans.
use super::*;
use crate::{model::Advice, profiles::Profile};

#[test]
#[ignore = "Requires a real Windows client. Reads the local WMI and Event Log providers."]
fn live_overview() {
    let result = execute(&Job::Overview, &|_| {}).expect("bilan Windows");
    let devices = result.devices.as_ref().expect("inventaire absent");
    assert!(!devices.is_empty());
    assert!(
        devices.iter().any(|d| d.problem.is_some()),
        "statuts PnP absents"
    );
    assert!(
        devices.iter().any(|d| !d.version.is_empty()),
        "versions absentes"
    );
    assert!(
        devices.iter().any(|d| !d.hardware.is_empty()),
        "identifiants de correspondance absents"
    );
    for title in [
        "Windows",
        "Processeur",
        "Mémoire vive",
        "Journal système · 7 jours",
        "Périphériques",
    ] {
        assert!(
            result
                .findings
                .iter()
                .any(|f| f.title == title && f.level != Level::Error),
            "contrôle non disponible · {title}"
        );
    }
    let missing = result
        .findings
        .iter()
        .filter(|f| f.level == Level::Error)
        .map(|f| &f.title)
        .collect::<Vec<_>>();
    println!(
        "{} périphériques. Vérifications indisponibles · {missing:?}",
        devices.len()
    );
    if result.advice.contains(&Advice::Threat) {
        println!("Consultez Sécurité Windows.");
    }
}

#[cfg(not(feature = "store"))]
#[test]
#[ignore = "Read-only inventory of backups available for the current Windows user."]
fn live_restore_inventory() {
    let result = execute(&Job::ReadBackups, &|_| {}).expect("lecture des sauvegardes");
    let env = result.environment.as_ref().expect("profil illisible");
    assert!(env.schemes.contains(&env.current.scheme));
    let startup = result.startup_report.as_ref().expect("démarrage illisible");
    assert!(
        startup
            .restorable()
            .all(|(_, c)| c.restore && startup.permits(c))
    );
    println!(
        "Sauvegardes · profil : {} · préférences : {} · démarrage : {}",
        env.backup.is_some(),
        result
            .preferences
            .iter()
            .filter(|c| c.before.backup.is_some())
            .count(),
        startup.restorable().count()
    );
}

#[test]
#[ignore = "Requires a real Windows client. Reads the current account and power schemes."]
fn live_profiles() {
    let result = execute(&Job::ReadProfiles, &|_| {}).expect("lecture profil");
    for metric in [
        "Mémoire vive",
        "Processus les plus présents en mémoire",
        "Démarrage ·",
    ] {
        assert!(
            result
                .findings
                .iter()
                .any(|f| f.title.starts_with(metric) && f.level < Level::Error),
            "{metric}"
        );
    }
    let env = result.environment.unwrap();
    assert!(env.schemes.contains(&env.current.scheme));
    if env.backup.is_none() {
        for p in [
            Profile::Gaming,
            Profile::Recording,
            Profile::Competitive,
            Profile::Lightweight,
            Profile::Battery,
            Profile::Balanced,
        ] {
            let plan = env.plan(p).unwrap();
            assert!(env.schemes.contains(&plan.target.scheme));
        }
    }
}

#[test]
#[ignore = "Online WUA search only. The Windows Update service must be available."]
fn live_catalog() {
    let result = execute(&Job::Search, &|_| {}).expect("recherche Windows Update");
    if let Some(apps) = &result.applications {
        if apps.version == "absent" {
            assert!(!apps.packages.is_empty());
            assert!(
                apps.packages
                    .iter()
                    .all(|p| p.route.as_ref().is_some_and(|r| r.direct))
            );
        } else {
            winget::verify_source().expect("source officielle Microsoft WinGet");
            assert!(crate::winget::version(&apps.version).is_some());
        }
        println!(
            "Inventaire Windows · {} logiciels déclarés",
            result.software.len()
        );
        println!(
            "WinGet · {} · {} · aperçu : {} lignes",
            apps.version,
            apps.status.detail,
            apps.packages.len()
        );
        let precise = apps.packages.iter().filter(|p| apps.selectable(p)).count();
        println!("WinGet · {precise} identifiants sélectionnables");
        for package in apps.packages.iter().filter(|p| apps.selectable(p)) {
            if let Some(args) = package.command(Default::default()) {
                assert!(!args.contains(&"--all") && args.contains(&"--exact"));
            } else {
                assert!(package.route.as_ref().is_some_and(|route| route.direct));
            }
        }
    } else {
        let status = result
            .findings
            .iter()
            .find(|f| f.title == "Applications · WinGet")
            .expect("état WinGet manquant");
        println!("WinGet · {}", status.detail);
    }
    let error = result
        .findings
        .iter()
        .find(|f| f.title == "Windows Update" && f.level == Level::Error);
    assert!(error.is_none(), "Recherche indisponible : {error:?}");
    let offers = result.offers.expect("Résultat du catalogue absent");
    if let Some(info) = result
        .findings
        .iter()
        .find(|f| f.title.starts_with("Sentinel") || f.title.starts_with("Version Sentinel"))
    {
        println!("{} · {}", info.title, info.detail);
    }
    let eligible = offers.iter().filter(|o| o.blocked().is_none()).count();
    println!(
        "Catalogue · {} propositions, {eligible} sélectionnables",
        offers.len()
    );
    for o in offers.iter().filter(|o| o.blocked().is_none()) {
        assert!(crate::catalog::resolve(&offers, &[o.key()]).is_ok());
    }
}

#[test]
#[ignore = "Reads Windows account preferences, events and performance counters. Requires an elevated test VM."]
fn live_diagnostics() {
    let registry = execute(&Job::Registry, &|_| {}).expect("registre");
    assert!(registry.findings.len() >= crate::checks::SECURITY.len());
    assert!(
        registry
            .findings
            .iter()
            .any(|f| f.title == "UAC · contrôle de compte"
                && matches!(f.level, Level::Ok | Level::Warning))
    );
    let performance = execute(&Job::Tuning, &|_| {}).expect("performances");
    assert!(performance.findings.len() > crate::checks::TUNING.len());
    for name in ["Charge processeur", "Alimentation", "Mémoire vive"] {
        assert!(
            performance
                .findings
                .iter()
                .any(|f| f.title == name && f.level != Level::Error),
            "Mesure absente : {name}"
        );
    }
    let _com = Apartment::new(COINIT_MULTITHREADED).unwrap();
    let mut protection = ResultSet::default();
    protection::advanced(&mut protection, &|_| {});
    for name in ["Domaine", "Privé", "Public"] {
        let title = format!("Règles pare-feu · {name}");
        assert!(
            protection
                .findings
                .iter()
                .any(|f| f.title == title && f.level != Level::Error),
            "{title} indisponible"
        );
    }
    let unavailable = protection
        .findings
        .iter()
        .filter(|f| {
            f.level == Level::Error
                || f.detail.contains("non communiqu")
                || f.detail.contains("Indisponible")
        })
        .map(|f| &f.title)
        .collect::<Vec<_>>();
    println!(
        "Sécurité : {} résultats. Non vérifiables · {unavailable:?}",
        protection.findings.len()
    );
    assert!(
        !protection
            .findings
            .iter()
            .any(|f| f.title == "Contrôles avancés Defender non vérifiables")
    );
    let mut logs = ResultSet::default();
    events::audit(&mut logs, &|_| {}).unwrap();
    for channel in crate::diagnostics::Channel::ALL {
        let title = format!("{} · 7 jours", channel.label());
        let present = logs.findings.iter().any(|f| f.title == title);
        println!(
            "Journal {} : {}",
            channel.label(),
            if present { "lu" } else { "indisponible" }
        );
        if !matches!(channel, crate::diagnostics::Channel::Defender) {
            assert!(
                present,
                "Journal indisponible : {title} ({:?})",
                logs.findings
                    .iter()
                    .filter(|f| f.level == Level::Error)
                    .collect::<Vec<_>>()
            );
        }
    }
    println!(
        "Registre : {} résultats, performances : {} résultats, journaux : {} résultats.",
        registry.findings.len(),
        performance.findings.len(),
        logs.findings.len()
    );
}

#[test]
#[ignore = "Read-only defrag analysis and volume state. Requires a disposable elevated Windows VM."]
fn live_volume_analysis() {
    let _com = Apartment::new(COINIT_MULTITHREADED).unwrap();
    servicing::storage_clearance().expect("contrôles préalables de la VM");
    let mut out = ResultSet::default();
    servicing::run(&AdminTask::DiskAnalysis, &mut out, &|_| {}).unwrap();
    for item in &out.findings {
        println!("{} : {}", item.title, item.detail);
    }
    assert!(
        out.findings
            .iter()
            .any(|f| f.title.starts_with("Volume ") && f.level < Level::Error)
    );
    assert!(
        out.findings
            .iter()
            .any(|f| f.title.starts_with("Fragmentation · ")
                && f.level < Level::Error
                && f.detail.contains(" %"))
    );
}

#[test]
#[ignore = "DISM component analysis, no cleanup. Requires a disposable elevated Windows VM."]
fn live_component_analysis() {
    let _com = Apartment::new(COINIT_MULTITHREADED).unwrap();
    let mut out = ResultSet::default();
    let result = servicing::run(&AdminTask::InspectStore, &mut out, &|_| {});
    if out.restart {
        assert!(out.store.is_none() && result.is_err());
        println!("Analyse DISM différée : redémarrage demandé par Windows.");
        return;
    }
    result.expect("analyse DISM");
    println!(
        "DISM : {}",
        out.store.expect("recommandation absente").describe()
    );
}

#[test]
#[ignore = "Read-only local startup inventory. No startup target is launched or changed."]
fn live_startup() {
    use crate::startup::Source;
    let result = execute(&Job::Startup, &|_| {}).expect("démarrage Windows");
    let report = result.startup_report.as_ref().unwrap();
    let services = report
        .items
        .iter()
        .filter(|i| i.source == Source::Service)
        .count();
    let tasks = report
        .items
        .iter()
        .filter(|i| i.source == Source::Task)
        .count();
    println!(
        "Startup: {} entries, {services} services, {tasks} tasks, {} limitations",
        report.items.len(),
        report.notes.len()
    );
    assert!(services > 0, "No automatic services");
    assert!(tasks > 0, "No boot/logon tasks");
    for msg in &report.notes {
        println!("Startup limit: {msg}");
    }
    for i in &report.items {
        if let Some(change) = &i.change {
            assert!(report.permits(change));
            assert!(i.publisher.is_some());
            assert_eq!(i.source, Source::Account);
        }
    }
    assert!(
        serde_json::to_value(&result)
            .unwrap()
            .get("startup_report")
            .is_none()
    );
}

#[test]
#[ignore = "Reads local drive capacity and uses a disposable NTFS fixture only."]
fn live_storage() {
    use crate::storage::{Control, scan};
    use std::{fs, process::Command, time::Instant};

    let volumes = super::storage::volumes();
    assert!(volumes.iter().any(|v| v.total > 0 && v.free <= v.total));
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let system = super::system_dir().unwrap();
    fs::create_dir(root.join("data")).unwrap();
    fs::write(root.join("data/example.bin"), vec![1u8; 1024 * 1024]).unwrap();
    let compress = Command::new(system.join("compact.exe"))
        .current_dir(root)
        .args(["/C", "/I", "/Q", r"data\example.bin"])
        .output()
        .unwrap();
    assert!(compress.status.success());
    // Fixed relative names only. Create the junction outside the target.
    let link = Command::new(system.join("cmd.exe"))
        .current_dir(root)
        .args(["/D", "/C", "mklink", "/J", "alias", "data"])
        .output()
        .unwrap();
    assert!(link.status.success());
    let control = Control::default();
    let tree = scan(root.to_owned(), &control, |_| {}).unwrap();
    assert_eq!(tree.skipped.excluded, 1);
    assert!(!tree.skipped.partial());
    assert_eq!(tree.nodes[0].size.files, 1);
    assert_eq!(tree.nodes[0].size.bytes, 1024 * 1024);
    assert!(tree.nodes[0].size.allocated < tree.nodes[0].size.bytes);
    assert!(scan(root.join("alias"), &control, |_| {}).is_err());
    fs::remove_dir(root.join("alias")).unwrap();
    let deep = root.join("long".repeat(34)).join("path".repeat(34));
    fs::create_dir_all(&deep).unwrap();
    fs::write(deep.join("sentinel.bin"), b"fixture").unwrap();
    let start = Instant::now();
    for n in 0..1000 {
        fs::write(root.join(format!("test-{n}.tmp")), b"file").unwrap();
    }
    let tree = scan(root.to_owned(), &control, |_| {}).unwrap();
    assert_eq!(tree.nodes[0].size.files, 1002);
    assert!(!tree.skipped.partial());
    println!(
        "Storage fixture: 1002 files, scan: {:?}, including fixture creation: {:?}",
        tree.elapsed,
        start.elapsed()
    );
}
