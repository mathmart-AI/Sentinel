mod restore;
mod session;
use crate::{
    app::{App, Category, Message, Page},
    catalog::{Device, Driver, Offer},
    cleanup, history,
    model::{AdminTask, Job, Level, Protection, ResultSet, Scan, scan_outcome},
    profiles::{self, Backend, Backup, Environment, Profile, Settings},
    protocol, ui,
};
use std::{
    fs,
    path::PathBuf,
    time::{Duration, SystemTime},
};

pub(crate) fn environment() -> Environment {
    Environment {
        machine: "fixture".into(),
        current: Settings {
            scheme: profiles::BALANCED.into(),
            flags: [None, Some(1), None, Some(1), Some(1), None],
        },
        schemes: vec![
            profiles::BALANCED.into(),
            profiles::PERFORMANCE.into(),
            profiles::SAVER.into(),
        ],
        backup: None,
        desktop_ac: true,
    }
}

struct Mock {
    state: Environment,
    fail_write: Option<usize>,
    concurrent: Option<(usize, Option<u32>)>,
    fail_backup: bool,
    writes: usize,
}
impl Default for Mock {
    fn default() -> Self {
        Self {
            state: environment(),
            fail_write: None,
            fail_backup: false,
            writes: 0,
            concurrent: None,
        }
    }
}
impl Backend for Mock {
    fn inspect(&self) -> Result<Environment, String> {
        Ok(self.state.clone())
    }
    fn store(&mut self, backup: Option<&Backup>) -> Result<(), String> {
        if self.fail_backup {
            return Err("Erreur d’écriture".into());
        }
        self.state.backup = backup.cloned();
        Ok(())
    }
    fn write_flag(
        &mut self,
        index: usize,
        previous: Option<u32>,
        value: Option<u32>,
    ) -> Result<(), String> {
        assert!(self.state.backup.is_some());
        if self.state.current.flags[index] != previous {
            return Err("Réglage modifié.".into());
        }
        if self.fail_write == Some(index) {
            self.fail_write = None;
            return Err("Accès refusé".into());
        }
        self.writes += 1;
        self.state.current.flags[index] = value;
        if let Some((i, change)) = self.concurrent.take() {
            self.state.current.flags[i] = change;
        }
        Ok(())
    }
    fn write_scheme(&mut self, previous: &str, value: &str) -> Result<(), String> {
        assert!(self.state.backup.is_some());
        if self.state.current.scheme != previous {
            return Err("Plan modifié.".into());
        }
        self.writes += 1;
        self.state.current.scheme = value.to_owned();
        Ok(())
    }
}
fn apply_to(mock: &mut Mock, p: Profile) -> Result<(), String> {
    let plan = mock.state.plan(p)?;
    profiles::apply(mock, &plan)
}

#[test]
fn profiles_restore_absent_values_after_multiple_switches() {
    let mut m = Mock::default();
    let before = m.state.clone();
    assert!(m.state.plan(Profile::Restore).is_err());
    apply_to(&mut m, Profile::Gaming).unwrap();
    assert_eq!(
        m.state.current.flags,
        [Some(1), Some(0), Some(0), Some(1), Some(1), None]
    );
    assert_eq!(m.state.current.scheme, profiles::PERFORMANCE);
    let writes = m.writes;
    apply_to(&mut m, Profile::Gaming).unwrap();
    assert_eq!(writes, m.writes);
    apply_to(&mut m, Profile::Battery).unwrap();
    assert_eq!(m.state.current.scheme, profiles::SAVER);
    assert_eq!(
        m.state.current.flags,
        [None, Some(0), Some(0), Some(0), Some(0), Some(0)]
    );
    apply_to(&mut m, Profile::Balanced).unwrap();
    assert_eq!(m.state.current.scheme, profiles::BALANCED);
    apply_to(&mut m, Profile::Restore).unwrap();
    assert_eq!(m.state, before);
}

#[test]
fn recording_profile_preserves_the_original_capture_preferences() {
    let mut m = Mock::default();
    let original = m.state.clone();
    apply_to(&mut m, Profile::Gaming).unwrap();
    apply_to(&mut m, Profile::Recording).unwrap();
    assert_eq!(
        m.state.current.flags,
        [Some(1), Some(1), None, Some(1), Some(1), None]
    );
    apply_to(&mut m, Profile::Restore).unwrap();
    assert_eq!(m.state, original);
    m.state.current.flags[1] = Some(0);
    apply_to(&mut m, Profile::Recording).unwrap();
    assert_eq!(m.state.current.flags[1], Some(0));
}

#[test]
fn profiles_never_force_unavailable_or_laptop_performance() {
    let mut env = environment();
    env.desktop_ac = false;
    assert_eq!(
        env.plan(Profile::Gaming).unwrap().target.scheme,
        profiles::BALANCED
    );
    env.desktop_ac = true;
    env.schemes = vec![profiles::BALANCED.into()];
    assert_eq!(
        env.plan(Profile::Gaming).unwrap().target.scheme,
        profiles::BALANCED
    );
    assert_eq!(
        env.plan(Profile::Battery).unwrap().target.scheme,
        profiles::BALANCED
    );
}

#[test]
fn backup_failure_changes_nothing_and_write_failure_rolls_back() {
    let mut m = Mock {
        fail_backup: true,
        ..Mock::default()
    };
    assert!(apply_to(&mut m, Profile::Gaming).is_err());
    assert_eq!(m.writes, 0);
    assert_eq!(m.state, environment());
    m.fail_backup = false;
    m.fail_write = Some(1);
    assert!(apply_to(&mut m, Profile::Gaming).is_err());
    assert_eq!(m.state, environment());
    apply_to(&mut m, Profile::Battery).unwrap();
    let before = m.state.clone();
    m.fail_write = Some(2);
    assert!(apply_to(&mut m, Profile::Restore).is_err());
    assert_eq!(m.state, before);
}

#[test]
fn rollback_never_overwrites_a_concurrent_change() {
    let mut m = Mock {
        concurrent: Some((3, Some(0))),
        ..Mock::default()
    };
    assert!(apply_to(&mut m, Profile::Gaming).is_err());
    let mut expected = environment();
    expected.current.flags[3] = Some(0);
    assert_eq!(m.state, expected);

    let mut m = Mock {
        concurrent: Some((0, Some(42))),
        ..Mock::default()
    };
    let result = apply_to(&mut m, Profile::Gaming).unwrap_err();
    assert!(result.contains("incomplète"));
    assert_eq!(
        m.state.current.flags,
        [Some(42), Some(1), None, Some(1), Some(1), None]
    );
    assert_eq!(m.state.current.scheme, profiles::BALANCED);
    assert!(m.state.backup.unwrap().pending.is_some());
}

#[test]
fn reject_obsolete_preview_and_foreign_backups() {
    let mut m = Mock::default();
    let plan = m.state.plan(Profile::Gaming).unwrap();
    m.state.desktop_ac = false;
    assert!(profiles::apply(&mut m, &plan).is_err());
    assert_eq!(m.writes, 0);
    apply_to(&mut m, Profile::Gaming).unwrap();
    m.state.machine = "other".into();
    assert!(apply_to(&mut m, Profile::Restore).is_err());
}

#[test]
fn interrupted_journal_allows_only_restore() {
    let mut m = Mock::default();
    let target = m.state.plan(Profile::Gaming).unwrap().target;
    m.state.backup = Some(Backup {
        temporary: false,
        machine: m.state.machine.clone(),
        original: m.state.current.clone(),
        applied: m.state.current.clone(),
        pending: Some(target.clone()),
    });
    m.state.current.flags[0] = target.flags[0];
    assert!(apply_to(&mut m, Profile::Balanced).is_err());
    apply_to(&mut m, Profile::Restore).unwrap();
    assert_eq!(m.state, environment());
}

#[test]
fn antivirus_completion_must_be_new_in_range_and_of_the_requested_type() {
    let start = time::OffsetDateTime::now_utc();
    let end = start + time::Duration::minutes(10);
    let before = Protection {
        enabled: Some(true),
        mode: Some("Normal".into()),
        quick_end: Some(start - time::Duration::days(1)),
        ..Protection::default()
    };
    let mut after = Protection {
        quick_end: Some(end),
        ..before.clone()
    };
    assert!(after.confirms(&before, Scan::Quick, start, end));
    assert!(!after.confirms(&before, Scan::Full, start, end));
    for unconfirmed in [
        None,
        before.quick_end,
        Some(start - time::Duration::minutes(3)),
        Some(end + time::Duration::minutes(2)),
    ] {
        after.quick_end = unconfirmed;
        assert!(!after.confirms(&before, Scan::Quick, start, end));
    }
    after.full_end = Some(end);
    assert!(after.confirms(&before, Scan::Full, start, end));
    after.mode = Some("Passive Mode".into());
    assert!(!after.confirms(&before, Scan::Full, start, end));
}

#[test]
fn scan_is_inconclusive_without_all_three_checks() {
    assert_eq!(scan_outcome(Some(0), true, Some(0)).level, Level::Ok);
    for code in [None, Some(0), Some(2), Some(-1)] {
        assert_eq!(scan_outcome(code, true, Some(1)).level, Level::Critical);
        assert!(scan_outcome(code, false, Some(0)).level >= Level::Warning);
        assert!(scan_outcome(code, true, None).level >= Level::Warning);
    }
    assert!(scan_outcome(Some(2), true, Some(0)).level >= Level::Warning);
    for mode in ["Passive Mode", "EDR Block Mode", "SxS Passive Mode", ""] {
        assert!(
            !Protection {
                mode: Some(mode.into()),
                enabled: Some(true),
                ..Protection::default()
            }
            .active()
        );
    }
}

#[test]
fn worker_refuses_malformed_and_unlisted_requests() {
    for task in [
        AdminTask::Antivirus(Scan::Quick),
        AdminTask::Antivirus(Scan::Full),
        AdminTask::Install(vec!["d".repeat(64)]),
        AdminTask::InstallAll(vec!["a".repeat(64)]),
        AdminTask::RepairAll { quick_scan: false },
        AdminTask::RepairAll { quick_scan: true },
        AdminTask::CheckSystem,
        AdminTask::FileSystem,
        AdminTask::DiskAnalysis,
        AdminTask::Logs,
        AdminTask::Diagnostics,
    ] {
        let wire = protocol::encode(&task).unwrap();
        assert_eq!(protocol::decode(&wire).unwrap(), task);
    }
    for raw in [
        "",
        "echo",
        "000",
        "ff",
        "224578656322",
        "123€",
        "{}",
        "--run",
    ] {
        assert!(protocol::decode(raw).is_err());
    }
    assert!(protocol::decode(&"ff".repeat(6000)).is_err());
    assert!(protocol::encode(&AdminTask::Install(vec!["program.exe".into()])).is_err());
    assert!(protocol::encode(&AdminTask::InstallAll(Vec::new())).is_err());
}

pub(crate) fn tmp() -> (tempfile::TempDir, PathBuf) {
    let root = tempfile::tempdir().unwrap();
    #[cfg(not(windows))]
    let path = root.path().canonicalize().unwrap();
    #[cfg(windows)]
    let path = root.path().to_owned();
    (root, path)
}

#[test]
fn cleanup_only_deletes_previewed_unchanged_files() {
    let (_keep, path) = tmp();
    fs::create_dir(path.join("Temp")).unwrap();
    let temp = path.join("Temp");
    let file = temp.join("old.tmp");
    let changed = temp.join("changed.tmp");
    let cookie = path.join("Google/Chrome/User Data/Default/Network/Cookies");
    fs::create_dir_all(cookie.parent().unwrap()).unwrap();
    for f in [&file, &changed, &cookie] {
        fs::write(f, "1234").unwrap();
    }
    let now = SystemTime::now();
    assert_eq!(cleanup::preview(&path, now).unwrap().count(), 0);
    let later = now + Duration::from_secs(8 * 86400);
    let preview = cleanup::preview(&path, later).unwrap();
    assert_eq!(preview.count(), 2);
    assert_eq!(preview.size(), 8);
    assert!(file.exists());
    fs::write(&changed, "12345").unwrap();
    fs::write(temp.join("added.tmp"), "later").unwrap();
    let result = cleanup::clean(&path, &preview, later);
    assert_eq!(result.level(), Level::Warning);
    assert!(!file.exists());
    assert!(changed.exists() && cookie.exists() && temp.join("added.tmp").exists());
}

#[test]
fn cleanup_only_removes_selected_categories_after_preview() {
    let (_keep, path) = tmp();
    let sample = |i: usize| {
        let root = path.join(cleanup::TARGETS[i].0);
        match i {
            0 => root.join("cached.tmp"),
            5 => root.join(
                "1a2b3c4d.default-release/cache2/entries/0123456789ABCDEF0123456789ABCDEF01234567",
            ),
            _ => root.join("Default/Cache/Cache_Data/8899aabbccddeeff_0"),
        }
    };
    for i in 0..cleanup::TARGETS.len() {
        let file = sample(i);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, "abc").unwrap();
    }
    let later = SystemTime::now() + Duration::from_secs(8 * 86400);
    let mut app = App::default();
    app.page = Page::Maintenance;
    app.busy = Some(Job::PreviewCleanup);
    let preview = cleanup::preview(&path, later).unwrap();
    assert_eq!(preview.count(), cleanup::TARGETS.len());
    let _ = app.update(Message::Completed(
        ResultSet {
            cleanup: Some(preview.clone()),
            ..ResultSet::default()
        }
        .into(),
    ));
    assert_eq!(app.cleanup_enabled, [false; 6]);
    let _ = app.update(Message::CleanupAll(true));
    assert_eq!(app.cleanup_enabled, [true; 6]);
    let _ = app.update(Message::CleanupAll(false));
    let _ = app.update(Message::CleanupTarget(1, true));
    let _ = app.update(Message::Request(Job::Cleanup(preview)));
    assert!(app.confirmation.is_none());
    let _ = app.update(Message::RequestCleanup);
    let Some(Job::Cleanup(selected)) = &app.confirmation else {
        panic!("missing confirmation")
    };
    assert_eq!(selected.count(), 1);
    assert_eq!(selected.size(), 3);
    assert_eq!(cleanup::clean(&path, selected, later).level(), Level::Ok);
    for i in 0..cleanup::TARGETS.len() {
        assert_eq!(sample(i).exists(), i != 1);
    }
}

#[test]
#[cfg(windows)]
fn cleanup_never_removes_open_or_readonly_files() {
    let (_keep, path) = tmp();
    let temp = path.join("Temp");
    fs::create_dir(&temp).unwrap();
    let file = temp.join("Essai protégé.tmp");
    fs::write(&file, b"sentinel").unwrap();
    let later = SystemTime::now() + Duration::from_secs(8 * 86400);
    let preview = cleanup::preview(&path, later).unwrap();
    assert_eq!(preview.count(), 1);
    let lock = fs::File::open(&file).unwrap();
    assert_eq!(
        cleanup::clean(&path, &preview, later).level(),
        Level::Warning
    );
    assert!(file.exists());
    drop(lock);
    let original = fs::metadata(&file).unwrap().permissions();
    let mut protected = original.clone();
    protected.set_readonly(true);
    fs::set_permissions(&file, protected).unwrap();
    assert_eq!(
        cleanup::clean(&path, &preview, later).level(),
        Level::Warning
    );
    assert!(file.exists());
    fs::set_permissions(&file, original).unwrap();
    assert_eq!(cleanup::clean(&path, &preview, later).level(), Level::Ok);
    assert!(!file.exists());
}

#[test]
fn cleanup_refuses_hardlinks() {
    let (_keep, path) = tmp();
    fs::create_dir(path.join("Temp")).unwrap();
    fs::write(path.join("keep"), "real").unwrap();
    fs::hard_link(path.join("keep"), path.join("Temp/link.tmp")).unwrap();
    assert_eq!(
        cleanup::preview(&path, SystemTime::now() + Duration::from_secs(8 * 86400))
            .unwrap()
            .count(),
        0
    );
}

#[cfg(unix)]
#[test]
fn cleanup_refuses_redirected_ancestor_root_and_child() {
    let (_keep, path) = tmp();
    let outside = path.join("Other");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("keep"), "outside").unwrap();
    std::os::unix::fs::symlink(&outside, path.join("Temp")).unwrap();
    let later = SystemTime::now() + Duration::from_secs(8 * 86400);
    let summary = cleanup::preview(&path, later).unwrap();
    assert_eq!(summary.count(), 0);
    assert!(summary.skipped > 0);
    fs::remove_file(path.join("Temp")).unwrap();
    fs::create_dir(path.join("Temp")).unwrap();
    std::os::unix::fs::symlink(&outside, path.join("Temp/link.tmp")).unwrap();
    assert_eq!(cleanup::preview(&path, later).unwrap().count(), 0);
    assert!(outside.join("keep").exists());
}

#[test]
fn history_is_bounded_and_excludes_device_identifiers() {
    let (_keep, path) = tmp();
    let dir = history::directory(&path).unwrap();
    let time = crate::dates::local_now();
    fs::write(dir.join("notes.txt"), "keep").unwrap();
    fs::write(dir.join("bilan-00000000000000000000000.json"), "keep").unwrap();
    fs::write(dir.join("bilan-99999999999999999999999.json"), "invalid").unwrap();
    for i in 0..32 {
        let data = ResultSet {
            devices: Some(vec![Device {
                hardware: vec!["serial".into()],
                ..Device::default()
            }]),
            ..ResultSet::default()
        };
        let mut entry = history::Entry::from_result(&i.to_string(), &data);
        entry.when = time + time::Duration::seconds(i);
        history::record(&dir, &entry).unwrap();
        assert!(history::record(&dir, &entry).is_err());
    }
    let entries = history::read(&dir).unwrap();
    assert_eq!(entries.len(), 30);
    assert_eq!(entries[0].task, "31");
    assert!(!entries[0].text().contains("serial"));
    assert!(dir.join("notes.txt").exists());
    assert!(dir.join("bilan-00000000000000000000000.json").exists());
    assert!(dir.join("bilan-99999999999999999999999.json").exists());
}

fn demo_app() -> App {
    let mut app = App::default();
    use crate::startup::{Change, Item, Metrics, Report, Source, State};
    app.startup_report = Some(Report {
        notes: vec![],
        items: vec![
            Item {
                name: "Steam".into(),
                source: Source::Account,
                state: State::Enabled,
                target: r"C:\Program Files (x86)\Steam\steam.exe".into(),
                publisher: Some("Valve Corp.".into()),
                review: None,
                detail: None,
                metrics: Metrics {
                    memory: Some(149_985_280),
                    boot_ms: Some(1234),
                },
                change: Some(Change {
                    name: "Steam".into(),
                    stamp: [1; 32],
                    restore: false,
                }),
            },
            Item {
                name: "Assistant de synchronisation".into(),
                source: Source::Task,
                state: State::Unknown,
                target: r"%USERPROFILE%\Downloads\assistant.exe".into(),
                publisher: None,
                review: Some("Dossier de téléchargement"),
                detail: None,
                metrics: Metrics::default(),
                change: None,
            },
            Item {
                name: "Audio Windows".into(),
                source: Source::Service,
                state: State::Enabled,
                target: r"C:\Windows\System32\svchost.exe".into(),
                publisher: None,
                review: None,
                detail: None,
                metrics: Metrics::default(),
                change: None,
            },
        ],
    });
    app.environment = Some(environment());
    app.applications = Some(crate::winget::Preview {
        notes: vec![],
        version: "v1.12.0".into(),
        status: crate::winget::outcome(Some(0), false).0,
        packages: [
            ("VLC media player", "VideoLAN.VLC", "3.0.20", "3.0.24"),
            (
                "Mozilla Firefox (x64)",
                "Mozilla.Firefox",
                "156.0",
                "162.0.1",
            ),
            (
                "Google Chrome",
                "Google.Chrome",
                "159.0.8154.108",
                "159.0.8154.113",
            ),
        ]
        .into_iter()
        .map(|(name, id, current, available)| crate::winget::Package {
            route: None,
            name: name.into(),
            id: id.into(),
            current: current.into(),
            available: available.into(),
            source: "winget".into(),
        })
        .collect(),
        can_upgrade: true,
        store_pending: false,
    });
    app.offers = Some(vec![
        Offer {
            id: "1".into(),
            title: "Intel Corporation – Display – 32.0.101.6557".into(),
            driver: Some(Driver {
                class: "Display".into(),
                model: "Iris Xe Graphics".into(),
                hardware: "test".into(),
                vendor: "Intel".into(),
                date: "15/10/2025".into(),
                ..Driver::default()
            }),
            ..Offer::default()
        },
        Offer {
            id: "2".into(),
            title: "Realtek – Net – 10.74.1001.2025".into(),
            optional: true,
            driver: Some(Driver {
                class: "Net".into(),
                model: "Ethernet Controller".into(),
                hardware: "other".into(),
                vendor: "Realtek".into(),
                ..Driver::default()
            }),
            license: Some("Contrat de licence de test".into()),
            ..Offer::default()
        },
        Offer {
            id: "3".into(),
            title: "System Firmware Update".into(),
            driver: Some(Driver {
                class: "Firmware".into(),
                hardware: "uefi".into(),
                ..Driver::default()
            }),
            ..Offer::default()
        },
        Offer {
            id: "4".into(),
            title: "Mise à jour cumulative pour Windows".into(),
            ..Offer::default()
        },
    ]);
    app.devices = Some(vec![
        Device {
            name: "Intel Iris Xe Graphics".into(),
            hardware: vec!["TEST".into()],
            version: "31.0.101.4502".into(),
            signed: Some(true),
            problem: Some(0),
            class: "Display".into(),
            provider: "Intel".into(),
            inf: "oem21.inf".into(),
            ..Device::default()
        },
        Device {
            name: "Périphérique PCI".into(),
            class: "Système".into(),
            problem: Some(28),
            ..Device::default()
        },
    ]);
    app
}

#[test]
fn older_driver_is_not_bulk_selected_and_date_parsing_is_unambiguous() {
    use crate::catalog::driver_date;
    assert_eq!(driver_date("20251217000000.000000+***"), "17/12/2025");
    assert_eq!(driver_date("2025-12-17"), "17/12/2025");
    for bad in ["", "17/12/2025", "20250229", "inconnu"] {
        assert!(driver_date(bad).is_empty());
    }
    let mut app = demo_app();
    app.devices.as_mut().unwrap()[0].date = "20/02/2026".into();
    let _ = app.update(Message::SelectRecommended);
    assert!(app.selected.is_empty());
    let driver = &app.offers.as_ref().unwrap()[0];
    assert!(driver.older_than_installed(app.devices.as_deref().unwrap()));
    let _ = app.update(Message::Select(driver.key(), true));
    assert_eq!(app.selected.len(), 1);
}

#[test]
fn ui_recommended_excludes_optional_firmware_and_other_tab() {
    let mut app = demo_app();
    app.page = Page::Updates;
    let _ = app.update(Message::SelectRecommended);
    assert_eq!(app.keys().len(), 1);
    let firmware = app.offers.as_ref().unwrap()[2].key();
    let _ = app.update(Message::Select(firmware, true));
    assert_eq!(app.keys().len(), 1);
    let _ = app.update(Message::Category(Category::Windows));
    let _ = app.update(Message::SelectRecommended);
    assert_eq!(app.keys().len(), 2);
    let _ = app.update(Message::Request(Job::Admin(AdminTask::Install(app.keys()))));
    assert!(app.confirmation.is_some() && app.busy.is_none());
    let _ = app.update(Message::Cancel);
    assert!(app.confirmation.is_none() && app.busy.is_none());
    app.restart = true;
    let _ = app.update(Message::Request(Job::Admin(AdminTask::Install(app.keys()))));
    assert!(app.confirmation.is_none() && app.busy.is_none());
}

#[test]
fn bulk_choice_keeps_only_one_driver_for_the_same_device() {
    let mut app = demo_app();
    let updates = app.offers.as_mut().unwrap();
    updates.push(Offer {
        id: "competing driver".into(),
        ..updates[0].clone()
    });
    let _ = app.update(Message::SelectRecommended);
    assert_eq!(app.selected.len(), 1);
    assert_eq!(app.notice.as_ref().unwrap().level, Level::Warning);
}

#[test]
fn ui_license_requires_positive_consent_and_resets_it_on_cancel() {
    let mut app = demo_app();
    app.page = Page::Updates;
    let optional = app.offers.as_ref().unwrap()[1].key();
    let _ = app.update(Message::Select(optional, true));
    let _ = app.update(Message::Request(Job::Admin(AdminTask::Install(app.keys()))));
    assert!(app.needs_license());
    let _ = app.update(Message::Confirm);
    assert!(app.confirmation.is_some() && app.busy.is_none());
    let mut ui = iced_test::simulator(app.view());
    ui.click("Accepter et installer").unwrap();
    assert!(matches!(
        ui.into_messages().next(),
        Some(Message::AcceptAndInstall)
    ));
    let _ = app.update(Message::Cancel);
    let _ = app.update(Message::AcceptAndInstall);
    assert!(app.confirmation.is_none() && app.busy.is_none());
}

#[test]
fn overview_prioritizes_detections_and_surfaces_partial_failures() {
    use crate::model::Advice;
    let mut app = App::default();
    app.busy = Some(Job::Overview);
    let mut result = ResultSet::default();
    result.advise(Advice::Storage);
    result.advise(Advice::Security);
    result.advise(Advice::Threat);
    result.advise(Advice::Security);
    result.advise(Advice::Storage);
    result.push(Level::Ok, "Test A", "OK");
    result.error("Test B", "Erreur");
    result.push(Level::Critical, "Test C", "Alerte");
    let _ = app.update(Message::Completed(result.into()));
    assert_eq!(
        app.advice.into_iter().collect::<Vec<_>>(),
        [Advice::Threat, Advice::Storage]
    );
    assert_eq!(app.last[&Page::Home].details[0].level, Level::Critical);
    assert_eq!(app.entries[0].status, Level::Critical);
}

#[test]
fn ui_navigation_and_preview_are_interactive() {
    let mut app = demo_app();
    let mut ui = iced_test::simulator(app.view());
    ui.click("Profils").unwrap();
    let events = ui.into_messages().collect::<Vec<_>>();
    for message in events {
        let _ = app.update(message);
    }
    assert_eq!(app.page, Page::Profiles);
    let mut ui = iced_test::simulator(app.view());
    ui.click("Appliquer ce profil").unwrap();
    let events = ui.into_messages().collect::<Vec<_>>();
    for message in events {
        let _ = app.update(message);
    }
    assert!(app.confirmation.is_some() && app.busy.is_none());
    let mut ui = iced_test::simulator(app.view());
    ui.click("Annuler").unwrap();
    let events = ui.into_messages().collect::<Vec<_>>();
    for message in events {
        let _ = app.update(message);
    }
    assert!(app.confirmation.is_none() && app.busy.is_none());
}

#[test]
fn rendering_important_operation_states() {
    use crate::{health::Area, model::Advice};
    let target = std::env::var_os("SENTINEL_UI_TEST_DIR").map(PathBuf::from);
    let render = |name: &str, app: &App| {
        let mut sim = iced_test::Simulator::with_size(
            iced::Settings::default(),
            iced::Size::new(880., 580.),
            app.view(),
        );
        let png = sim.snapshot(&ui::theme()).unwrap();
        if let Some(dir) = &target {
            png.matches_image(dir.join(format!("{name}-880"))).unwrap();
        }
    };
    let mut app = App::default();
    app.admin = Some(true);
    app.startup = crate::release::Startup::Checking;
    let _ = app.update(Message::StartupChecked(Ok(Some(next_release()))));
    render("StartupRelease", &app);
    let mut app = demo_app();
    let mut result = ResultSet::default();
    result.push(
        Level::Warning,
        "Périphériques",
        "Un périphérique sans pilote.",
    );
    result.assess(Area::Reliability, 0);
    result.push(Level::Ok, "Mémoire vive", "32 Go · 34 % utilisés");
    result.assess(Area::Performance, 1);
    result.push(
        Level::Ok,
        "Microsoft Defender",
        "Protection en temps réel active.",
    );
    result.assess(Area::Security, 2);
    result.error("État du disque", "Aucun disque physique lisible.");
    result.assess(Area::Storage, 3);
    result.advise(Advice::Drivers);
    result.health = Some(result.assessment.finish());
    app.busy = Some(Job::Overview);
    let _ = app.update(Message::Completed(result.into()));
    render("Bilan", &app);
    app.page = Page::History;
    app.detail = Some(0);
    render("Report", &app);
    app.page = Page::Updates;
    app.selected.insert(app.offers.as_ref().unwrap()[1].key());
    let _ = app.update(Message::Request(Job::Admin(AdminTask::Install(app.keys()))));
    render("Consent", &app);
    let _ = app.update(Message::Cancel);
    let _ = app.update(Message::UpdateAll);
    render("All", &app);
    let _ = app.update(Message::Cancel);
    app.offers.as_mut().unwrap()[1].license =
        Some("Une longue licence de démonstration. ".repeat(120));
    let _ = app.update(Message::UpdateAll);
    render("LongLicense", &app);
    let _ = app.update(Message::Cancel);
    app.category = Category::Apps;
    render("Apps", &app);
    {
        let mut verified = demo_app();
        verified.page = Page::Updates;
        verified.category = Category::Apps;
        verified.catalog_status =
            "Catalogue signé · 22/12/2026 23:17 UTC · 10 fiches d’applications · 8 pilotes".into();
        let view = verified.applications.as_mut().unwrap();
        let app:crate::distribution::App=serde_json::from_value(serde_json::json!({
            "id":"e2eSoft.iVCam","version":"7.4.2","name":"iVCam","publisher":"e2eSoft",
            "product":"iVCam_is1","engine":"inno","arch":"x64","scope":"machine","language":null,
            "signer":"Shanghai Yitu Information Technology Co., Ltd.","bytes":46352648,"sha256":"a".repeat(64),
            "location":{"site":"github","repository":256907860,"asset":470110570}
        })).unwrap();
        let local = crate::vendors::Installed {
            name: app.name.clone(),
            publisher: app.publisher.clone(),
            product: app.product.clone(),
            version: "7.0.4".into(),
            language: None,
            scope: app.scope,
            arch: app.arch,
        };
        crate::vendors::enrich(view, &[app], &[local], true);
        let Some(p) = view.packages.iter().find(|p| p.route.is_some()) else {
            panic!("editor missing")
        };
        let key = p.key();
        let _ = verified.update(Message::SelectPackage(key.clone(), true));
        render("OffersSigned", &verified);
        let _ = verified.update(Message::InstallSelected);
        assert!(verified.needs_license());
        assert!(
            matches!(verified.confirmation, Some(Job::UpdateSelected{ref packages,..}) if packages.len()==1 && packages[0].key()==key)
        );
        render("ConsentSigned", &verified);
        let _ = verified.update(Message::Cancel);
        assert!(verified.selected_apps.contains(&key));
    }
    {
        let mut held = demo_app();
        held.page = Page::Updates;
        held.category = Category::Apps;
        for p in &held.applications.as_ref().unwrap().packages {
            held.held_apps.insert(
                p.fingerprint(),
                crate::winget::Attempt::new(p, Some(0x8a150010u32 as i32)),
            );
        }
        render("AppsHeld", &held);
        held.page = Page::Home;
        held.review_on_open = true;
        render("ReviewAfterReboot", &held);
        held.busy = Some(Job::Admin(AdminTask::Antivirus(Scan::Full)));
        held.origin = Some(Page::Protection);
        held.step = "Microsoft Defender · analyse complète".into();
        render("Background", &held);
        held.busy = None;
        held.page = Page::Startup;
        let row = &mut held.startup_report.as_mut().unwrap().items[0];
        row.state = crate::startup::State::Disabled;
        row.change.as_mut().unwrap().restore = true;
        let change = row.change.clone().unwrap();
        render("StartupRestore", &held);
        let _ = held.update(Message::Request(Job::ChangeStartup(change)));
        render("StartupConfirm", &held);
    }
    app.admin = Some(true);
    app.software =
        vec![crate::winget::Software::new("Exemple Lecteur", "1.2.3", "Exemple").unwrap()];
    let _ = app.update(Message::ShowSoftware(true));
    render("Software", &app);
    let _ = app.update(Message::ShowSoftware(false));
    app.release = Some(crate::release::Release {
        asset_id: 123,
        version: "5.7.0".into(),
        bytes: 3000000,
        sha256: "ab".repeat(32),
    });
    render("NewRelease", &app);
    let _ = app.update(Message::Repair);
    render("Repair", &app);
    let _ = app.update(Message::Cancel);
    app.page = Page::Diagnostics;
    app.busy = Some(Job::Admin(AdminTask::Diagnostics));
    let mut result = ResultSet::default();
    crate::checks::registry(&mut result, |rule| {
        if rule.name == "HideFileExt" {
            crate::checks::Reading::Value(1)
        } else {
            crate::checks::Reading::Missing
        }
    });
    result.push(
        Level::Warning,
        "Journal système · 7 jours",
        "Trois événements à examiner dans Windows.",
    );
    result.push(
        Level::Info,
        "Fragmentation · C:",
        "Fichiers fragmentés · 2 %.",
    );
    result.error(
        "Lecture des compteurs",
        "État non vérifiable sur ce matériel.",
    );
    for setting in crate::preferences::Setting::ALL {
        result.preferences.push(
            crate::preferences::State {
                current: Some(1 - setting.target()),
                backup: None,
            }
            .plan(setting)
            .unwrap()
            .unwrap(),
        );
    }
    let changes = result.preferences.clone();
    let _ = app.update(Message::Completed(result.into()));
    assert!(app.diagnostics_issues);
    render("DiagnosticReport", &app);
    app.page = Page::Profiles;
    app.preferences = changes;
    render("Preferences", &app);
    let _ = app.update(Message::Request(Job::Preference(app.preferences[0])));
    render("RegistryConfirm", &app);
    let _ = app.update(Message::Cancel);
    app.page = Page::Maintenance;
    app.busy = Some(Job::Admin(AdminTask::CheckSystem));
    let _ = app.update(Message::Progress("Autorisation Windows en attente".into()));
    let _ = app.update(Message::Progress(
        "1/2 · Magasin de composants Windows (DISM)".into(),
    ));
    render("Progress", &app);
    let _ = app.update(Message::Close);
    assert!(app.busy.is_some() && app.notice.is_some());
}

#[test]
fn navigation_keeps_the_update_counter_and_history_in_view() {
    let mut app = demo_app();
    app.page = Page::Updates;
    let packages = &mut app.applications.as_mut().unwrap().packages;
    let template = packages[0].clone();
    for k in 0..100 {
        let mut package = template.clone();
        package.id = format!("Example.App{k}");
        packages.push(package);
    }
    for height in [580., 749., 750., 775.] {
        let mut sim = iced_test::Simulator::with_size(
            iced::Settings::default(),
            iced::Size::new(880., height),
            app.view(),
        );
        let title = sim.find("Mises à jour").unwrap().bounds();
        let count = sim.find("99+").unwrap().bounds();
        assert!(title.height < 25. && title.x + title.width <= count.x + 0.5);
        let history = sim.find("Historique").unwrap();
        assert_eq!(history.visible_bounds(), Some(history.bounds()));
        sim.click("Historique").unwrap();
        assert!(matches!(
            sim.into_messages().next(),
            Some(Message::Go(Page::History))
        ));
    }
}

#[test]
fn dashboard_opens_activity_without_starting_a_journal_or_losing_an_operation() {
    let mut app = App::default();
    app.monitor.activity.loaded = true;
    for (width, height) in [(880., 580.), (1150., 775.)] {
        let mut sim = iced_test::Simulator::with_size(
            iced::Settings::default(),
            iced::Size::new(width, height),
            app.view(),
        );
        sim.click("Températures et applications").unwrap();
        let actions = sim.into_messages().collect::<Vec<_>>();
        assert!(matches!(&actions[..], [Message::OpenActivity]));
        let _ = app.update(actions.into_iter().next().unwrap());
        assert_eq!(app.page, Page::Monitor);
        assert!(app.monitor.activity_open());
        assert!(!app.monitor.background());
        assert!(app.idle());
        let _ = app.update(Message::Go(Page::Home));
    }

    app.confirmation = Some(Job::Overview);
    let _ = app.update(Message::OpenActivity);
    assert_eq!(app.page, Page::Home);
    assert_eq!(app.confirmation, Some(Job::Overview));
    app.confirmation = None;
    app.busy = Some(Job::Search);
    app.origin = Some(Page::Updates);
    let _ = app.update(Message::OpenActivity);
    assert_eq!(app.page, Page::Monitor);
    assert_eq!(app.operation_page(), Page::Updates);
    assert_eq!(app.busy, Some(Job::Search));
    assert!(!app.monitor.background());
}

#[test]
fn dashboard_uses_only_complete_health_scores() {
    use crate::{health, model::Finding};
    let mut app = App::default();
    let mut data = ResultSet::default();
    let target = std::env::var_os("SENTINEL_UI_TEST_DIR").map(PathBuf::from);
    for (index, (area, _, _)) in health::AREAS.into_iter().enumerate() {
        let level = if index == 0 {
            Level::Warning
        } else {
            Level::Ok
        };
        data.assessment
            .include(area, &[Finding::new(level, "Témoin", "")]);
        let scores = data.assessment.finish();
        let total = scores.total();
        data.health = Some(scores);
        app.last.insert(
            Page::Home,
            history::Entry::from_result("Bilan du PC", &data),
        );
        let mut sim = iced_test::Simulator::with_size(
            iced::Settings::default(),
            iced::Size::new(880., 580.),
            app.view(),
        );
        if index < 3 {
            assert!(total.is_none());
            sim.find("Bilan incomplet").unwrap();
            assert!(sim.find("sur 100").is_err());
        } else {
            assert_eq!(total, Some(95));
            sim.find("Indice de santé").unwrap();
            sim.find("95/100").unwrap();
            sim.find("sur 100").unwrap();
            for dark in [false, true] {
                let shot = sim.snapshot(&ui::palette::theme(dark)).unwrap();
                if let Some(dir) = &target {
                    shot.matches_image(dir.join(format!("health-880-{dark}")))
                        .unwrap();
                }
            }
        }
    }
}

#[test]
fn all_pages_render_at_minimum_and_normal_sizes() {
    let mut app = demo_app();
    let target = std::env::var_os("SENTINEL_UI_TEST_DIR").map(PathBuf::from);
    for page in [
        Page::Home,
        Page::Diagnostics,
        Page::Devices,
        Page::Monitor,
        Page::Benchmark,
        Page::Updates,
        Page::Profiles,
        Page::Protection,
        Page::Startup,
        Page::Storage,
        Page::Programs,
        Page::Maintenance,
        Page::History,
    ] {
        app.page = page;
        for (w, h) in [(880, 580), (1150, 775)] {
            let mut sim = iced_test::Simulator::with_size(
                iced::Settings::default(),
                iced::Size::new(w as f32, h as f32),
                app.view(),
            );
            for (dark, suffix) in [(false, ""), (true, "-dark")] {
                let png = sim.snapshot(&ui::palette::theme(dark)).unwrap();
                if let Some(dir) = &target {
                    png.matches_image(dir.join(format!("{page:?}-{w}{suffix}")))
                        .unwrap();
                }
            }
        }
    }
}

#[test]
fn diagnostic_findings_cannot_launch_repairs_after_reload() {
    use crate::model::{Finding, FollowUp};
    use crate::preferences::{Setting, State};
    let mut app = App::default();
    app.page = Page::Diagnostics;
    let mut ui = iced_test::simulator(app.view());
    ui.click("Diagnostic complet").unwrap();
    let messages = ui.into_messages().collect::<Vec<_>>();
    for message in messages {
        let _ = app.update(message);
    }
    assert_eq!(app.confirmation, Some(Job::Admin(AdminTask::Diagnostics)));
    let _ = app.update(Message::Cancel);
    assert!(app.busy.is_none());
    let change = State {
        current: None,
        backup: None,
    }
    .plan(Setting::Extensions)
    .unwrap()
    .unwrap();
    let _ = app.update(Message::Request(Job::Preference(change)));
    assert!(app.confirmation.is_none());
    let mut result = ResultSet::default();
    result.preferences.push(change);
    result.findings.push(
        Finding::new(Level::Info, "Ancienne détection", "Consulter les détails.")
            .suggest(FollowUp::Security),
    );
    let mut logs = ResultSet::default();
    logs.push(
        Level::Critical,
        "Erreur disque",
        "Sauvegarder avant toute action.",
    );
    result.include_diagnostic(logs);
    assert_eq!(result.findings[0].level, Level::Critical);
    assert!(
        serde_json::from_slice::<ResultSet>(&serde_json::to_vec(&result).unwrap())
            .unwrap()
            .preferences
            .is_empty()
    );
    app.busy = Some(Job::Registry);
    let _ = app.update(Message::Completed(result.into()));
    let _ = app.update(Message::Request(Job::Preference(change)));
    assert!(app.confirmation.is_none());
    assert!(app.busy.is_none());
    let _ = app.update(Message::Cancel);
    let _ = app.update(Message::DiagnosticsFilter("X".repeat(120)));
    assert_eq!(app.diagnostics_filter.len(), 100);
    let _ = app.update(Message::DiagnosticsIssues(true));
    assert!(app.diagnostics_issues);
    assert!(app.busy.is_none());
    let mut ui = iced_test::simulator(app.view());
    ui.click("Nouveau diagnostic").unwrap();
    for message in ui.into_messages().collect::<Vec<_>>() {
        let _ = app.update(message);
    }
    assert!(!app.diagnostics_issues);
    assert!(app.diagnostics_filter.is_empty());
    assert!(!app.last.contains_key(&Page::Diagnostics));
    assert!(app.preferences.is_empty());
    assert_eq!(app.entries.len(), 1);
    let _ = app.update(Message::Request(Job::Preference(change)));
    assert!(app.confirmation.is_none());
}

#[test]
fn store_cleanup_needs_matching_preview_and_explicit_confirmation() {
    let store = crate::components::Store {
        packages: 2,
        recommended: true,
    };
    let requested = Job::Admin(AdminTask::CleanStore(store));
    assert!(
        protocol::encode(&AdminTask::CleanStore(crate::components::Store {
            packages: 0,
            ..store
        }))
        .is_err()
    );
    let mut app = App::default();
    app.page = Page::Maintenance;
    let _ = app.update(Message::Request(requested.clone()));
    assert!(app.confirmation.is_none());
    app.busy = Some(Job::Admin(AdminTask::InspectStore));
    let mut result = ResultSet {
        store: Some(store),
        ..ResultSet::default()
    };
    result.push(Level::Info, "Store", "ok");
    let _ = app.update(Message::Completed(result.into()));
    let _ = app.update(Message::Request(requested.clone()));
    assert_eq!(app.confirmation, Some(requested));
    app.restart = true;
    let _ = app.update(Message::Confirm);
    assert!(app.busy.is_none());
}

#[test]
fn one_batch_includes_optional_drivers_and_apps_but_not_firmware() {
    let mut app = demo_app();
    app.page = Page::Updates;
    let _ = app.update(Message::SelectAll);
    assert_eq!(app.keys().len(), 2);
    assert!(app.selection().iter().all(|o| o.driver.is_some()));
    let _ = app.update(Message::UpdateAll);
    assert_eq!(app.keys().len(), 3);
    assert!(
        app.selection()
            .iter()
            .all(|o| !o.title.contains("Firmware"))
    );
    assert!(matches!(
        app.confirmation,
        Some(Job::UpdateAll { apps: Some(_), .. })
    ));
    assert!(app.needs_license());
    let _ = app.update(Message::Confirm);
    assert!(app.busy.is_none());
    let _ = app.update(Message::Unknown(false));
    assert!(app.needs_license());
    let _ = app.update(Message::Pinned(false));
    assert!(matches!(
        app.confirmation,
        Some(Job::UpdateAll {
            apps: Some(crate::winget::Options {
                unknown: true,
                pinned: true
            }),
            ..
        })
    ));
    let _ = app.update(Message::IncludeApps(false));
    assert!(app.needs_license()); // Windows EULA still applies
    let _ = app.update(Message::Cancel);
    assert!(!app.needs_license());
    assert_eq!(app.keys().len(), 2);
    let original = app.keys();
    let _ = app.update(Message::AppsOnly);
    assert!(app.keys().is_empty());
    let _ = app.update(Message::Close);
    assert_eq!(app.keys(), original);
}

#[test]
fn rechecks_automatic_selection_before_start_and_supports_independent_providers() {
    let mut app = demo_app();
    app.page = Page::Updates;
    app.applications = None;
    let _ = app.update(Message::UpdateAll);
    assert!(matches!(
        app.confirmation,
        Some(Job::UpdateAll { apps: None, .. })
    ));
    app.devices.as_mut().unwrap()[0].date = "01/12/2026".into();
    let _ = app.update(Message::AcceptAndInstall);
    assert!(app.busy.is_none() && app.notice.is_some());

    let mut app = demo_app();
    app.page = Page::Updates;
    app.offers = None;
    let _ = app.update(Message::UpdateAll);
    assert!(
        matches!(&app.confirmation, Some(Job::UpdateAll { keys, apps:Some(_) }) if keys.is_empty())
    );
    assert!(app.needs_license());
    let _ = app.update(Message::Cancel);
    app.restart = true;
    let _ = app.update(Message::AppsOnly);
    assert!(app.confirmation.is_none() && app.busy.is_none());
}

#[test]
fn repair_batch_uses_profile_options_and_never_touches_personal_preferences() {
    let mut app = demo_app();
    app.page = Page::Home;
    let _ = app.update(Message::Repair);
    assert_eq!(app.confirmation, Some(Job::RepairAll { quick_scan: true }));
    let _ = app.update(Message::Cancel);
    app.page = Page::Profiles;
    let _ = app.update(Message::QuickScan(false));
    let _ = app.update(Message::Optional(false));
    let _ = app.update(Message::Unknown(false));
    let _ = app.update(Message::Pinned(false));
    assert!(!app.options.apps.unknown && !app.options.apps.pinned);
    assert!(app.automatic_keys().iter().all(|k| {
        app.offers
            .as_ref()
            .unwrap()
            .iter()
            .any(|o| o.key() == *k && !o.optional)
    }));
    let _ = app.update(Message::Repair);
    assert_eq!(app.confirmation, Some(Job::RepairAll { quick_scan: false }));
    assert!(app.busy.is_none());
}
#[test]
fn search_explains_each_exclusion_without_recording_hardware_ids_or_licenses() {
    let app = demo_app();
    let mut offers = app.offers.unwrap();
    let private = "private-serial-0001";
    offers[0].driver.as_mut().unwrap().hardware = private.into();
    offers.push(offers[0].clone());
    let mut out = ResultSet::default();
    crate::catalog::report(&offers, &[], true, &mut out);
    assert_eq!(out.findings.len(), offers.len() + 1);
    let text = history::Entry::from_result("test", &out).text();
    assert!(text.contains("dupliquée") && text.contains("BIOS"));
    assert!(!text.contains(private) && !text.contains("Contrat de licence de test"));
    let mut custom = ResultSet::default();
    offers.iter_mut().for_each(|o| o.optional = true);
    crate::catalog::report(&offers, &[], false, &mut custom);
    assert!(custom.findings[0].detail.contains("· 0 dans le lot"));
    assert!(
        custom
            .findings
            .iter()
            .any(|f| f.detail.contains("désactivées dans Profils"))
    );
}

#[test]
fn interrupted_logs_remain_readable_and_retention_only_removes_owned_files() {
    let (_keep, path) = tmp();
    let dir = history::directory(&path).unwrap();
    let foreign = dir.join("operation-00000000000000000000000.log");
    fs::write(&foreign, "keep").unwrap();
    let mut log = history::Trace::start(&dir, "Test").unwrap();
    log.step("Étape\ninterrompue").unwrap();
    drop(log);
    let path = fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|f| f.path())
        .find(|p| p != &foreign)
        .unwrap();
    let log = fs::read_to_string(path).unwrap();
    assert!(log.contains("Étapeinterrompue") && !log.contains("Fin ·"));
    for _ in 0..31 {
        // Trace names use wall time, which can have coarse granularity.
        std::thread::sleep(Duration::from_millis(18));
        let trace = history::Trace::start(&dir, "Essai").unwrap();
        let name = trace.finish(&ResultSet::default()).unwrap();
        assert!(
            fs::read_to_string(dir.join(name))
                .unwrap()
                .contains("Fin ·")
        );
    }
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 31);
    assert_eq!(fs::read_to_string(foreign).unwrap(), "keep");
}

#[test]
fn legacy_json_before_52_can_still_be_loaded() {
    let data = r#"{"when":"2024-12-01T10:00:00+01:00","task":"Ancien","status":"Info","restart":false,"details":[]}"#;
    let entry: history::Entry = serde_json::from_str(data).unwrap();
    assert!(entry.version.is_none() && entry.trace.is_none());
    assert!(entry.text().contains("Ancien"));
}

#[test]
fn old_profile_backup_preserves_previously_unmanaged_settings() {
    let mut m = Mock::default();
    let original = m.state.clone();
    let settings = serde_json::json!({"scheme":profiles::BALANCED,"flags":[null,1,null,1]});
    let mut legacy = serde_json::json!({"machine":"fixture","original":settings,"applied":settings,"pending":null});
    let restored = profiles::decode_backup(&legacy.to_string(), &m.state.current.flags).unwrap();
    assert_eq!(restored.original, m.state.current);
    m.state.backup = Some(restored);
    apply_to(&mut m, Profile::Competitive).unwrap();
    assert_eq!(
        m.state.current.flags,
        [Some(1), Some(0), Some(0), Some(0), Some(0), Some(0)]
    );
    apply_to(&mut m, Profile::Lightweight).unwrap();
    assert_eq!(
        m.state.current.flags,
        [None, Some(1), None, Some(0), Some(0), Some(0)]
    );
    apply_to(&mut m, Profile::Restore).unwrap();
    assert_eq!(m.state, original);
    legacy["applied"]["flags"] = serde_json::json!([1, 0]);
    assert!(profiles::decode_backup(&legacy.to_string(), &m.state.current.flags).is_err());
}

#[test]
fn background_install_does_not_redirect_or_overwrite_another_page() {
    let mut app = demo_app();
    app.page = Page::Updates;
    app.busy = Some(Job::UpdateAll {
        keys: app.keys(),
        apps: Some(crate::winget::Options::default()),
    });
    let _ = app.update(Message::Go(Page::Diagnostics));
    let _ = app.update(Message::Request(Job::Overview));
    assert!(matches!(app.busy, Some(Job::UpdateAll { .. })));
    let _ = app.update(Message::Close);
    assert!(app.busy.is_some());
    let _ = app.update(Message::Completed(ResultSet::default().into()));
    assert_eq!(app.page, Page::Diagnostics);
    assert!(!app.last.contains_key(&Page::Diagnostics));
    assert!(app.last.contains_key(&Page::Updates));
    assert!(app.notice.is_some());
}

#[test]
fn one_unchecked_app_stays_out_of_a_large_cross_tab_selection() {
    let mut app = demo_app();
    app.page = Page::Updates;
    let preview = app.applications.as_mut().unwrap();
    let base = preview.packages[0].clone();
    preview.packages = (0..71)
        .map(|i| crate::winget::Package {
            name: format!("Application {i}"),
            id: format!("Test.Example{i}"),
            ..base.clone()
        })
        .collect();
    let omitted = preview.packages[22].key();
    let _ = app.update(Message::SelectGroup("Affichage", true));
    let _ = app.update(Message::Category(Category::Apps));
    let _ = app.update(Message::SelectAll);
    assert_eq!(app.selected_apps.len(), 71);
    let _ = app.update(Message::SelectPackage(omitted.clone(), false));
    let _ = app.update(Message::SearchUpdates("Example21".into()));
    let _ = app.update(Message::SelectAll);
    let _ = app.update(Message::Category(Category::Windows));
    let _ = app.update(Message::SelectAll);
    let _ = app.update(Message::InstallSelected);
    let Some(Job::UpdateSelected { keys, packages }) = &app.confirmation else {
        panic!("missing manual confirmation")
    };
    assert_eq!(keys.len(), 2);
    assert_eq!(packages.len(), 70);
    assert!(!packages.iter().any(|p| p.key() == omitted));
    assert!(
        packages
            .iter()
            .all(|p| !p.command(Default::default()).unwrap().contains(&"--all"))
    );
    assert!(app.needs_license());
    app.applications.as_mut().unwrap().packages[0].available = "99".into();
    let _ = app.update(Message::AcceptAndInstall);
    assert!(app.busy.is_none() && app.notice.is_some());
}

#[test]
fn interactive_wua_offers_are_eligible_for_quiet_attempt_but_not_firmware() {
    let mut app = demo_app();
    let offers = app.offers.as_mut().unwrap();
    let first = offers[0].key();
    for offer in offers.iter_mut() {
        offer.interactive = true;
    }
    assert_ne!(first, offers[0].key());
    assert_eq!(app.automatic_keys().len(), 3);
    assert!(app.offers.as_ref().unwrap()[2].blocked().is_some());
}

#[test]
fn the_same_device_cannot_receive_two_drivers_via_different_ids() {
    let mut app = demo_app();
    app.page = Page::Updates;
    let device = Device {
        name: "GeForce".into(),
        class: "Display".into(),
        version: "32.0.15.6590".into(),
        hardware: vec![
            r"PCI\VEN_10DE&DEV_1C03&SUBSYS_00000000".into(),
            r"PCI\VEN_10DE&DEV_1C03".into(),
        ],
        signed: Some(true),
        problem: Some(0),
        ..Device::default()
    };
    let devices = vec![device];
    let mut offers = crate::drivers::offers(&devices, 19045, true);
    let alternative = Offer {
        id: "alternative".into(),
        optional: true,
        title: "Windows Display 32.0.15.7210".into(),
        driver: Some(Driver {
            class: "Display".into(),
            hardware: devices[0].hardware[0].clone(),
            ..Driver::default()
        }),
        ..Offer::default()
    };
    let manual = alternative.key();
    offers.insert(0, alternative);
    let best = offers[1].key();
    app.offers = Some(offers);
    app.devices = Some(devices);
    assert_eq!(app.automatic_keys(), std::slice::from_ref(&best));
    let _ = app.update(Message::SelectAll);
    assert_eq!(app.keys(), [best]);
    let _ = app.update(Message::Clear);
    let _ = app.update(Message::Select(manual.clone(), true));
    let _ = app.update(Message::SelectGroup("Affichage", true));
    assert_eq!(app.keys(), [manual]);
    assert!(app.notice.is_some());
}

#[test]
fn session_shortcuts_do_not_apply_to_installations_or_deletion() {
    for task in [
        AdminTask::Antivirus(Scan::Quick),
        AdminTask::Signatures,
        AdminTask::Diagnostics,
    ] {
        let job = Job::Admin(task);
        assert!(job.needs_admin() && job.direct());
    }
    for job in [
        Job::Admin(AdminTask::RepairSystem),
        Job::RepairAll { quick_scan: true },
        Job::UpdateAll {
            keys: Vec::new(),
            apps: Some(Default::default()),
        },
    ] {
        assert!(job.needs_admin() && !job.direct() && job.confirm());
    }
    assert!(
        protocol::encode(&AdminTask::Applications {
            keys: vec!["--all".into()],
            options: Default::default()
        })
        .is_err()
    );
    let keys = (0..64).map(|i| format!("{i:064x}")).collect();
    let task = AdminTask::Applications {
        keys,
        options: Default::default(),
    };
    assert_eq!(
        protocol::decode(&protocol::encode(&task).unwrap()).unwrap(),
        task
    );
}

#[test]
fn sentinel_launch_requires_its_own_current_release_and_consent() {
    let mut app = demo_app();
    app.page = Page::Updates;
    let release = crate::release::Release {
        asset_id: 123,
        version: "5.7.0".into(),
        bytes: 3000000,
        sha256: "01".repeat(32),
    };
    let request = Message::Request(Job::InstallRelease(release.clone()));
    let _ = app.update(request.clone());
    assert!(app.confirmation.is_none());
    app.release = Some(release.clone());
    let _ = app.update(request);
    assert_eq!(app.confirmation, Some(Job::InstallRelease(release)));
    let _ = app.update(Message::AcceptAndInstall);
    assert!(app.busy.is_none());
    let _ = app.update(Message::Cancel);
    assert!(app.busy.is_none() && app.confirmation.is_none());
}

#[test]
fn profile_actions_are_only_offered_after_reading_the_current_account() {
    let mut app = demo_app();
    let change = crate::preferences::State {
        current: None,
        backup: None,
    }
    .plan(crate::preferences::Setting::AutoPlay)
    .unwrap()
    .unwrap();
    app.page = Page::Profiles;
    app.busy = Some(Job::ReadProfiles);
    let result = ResultSet {
        preferences: vec![change],
        ..Default::default()
    };
    let _ = app.update(Message::Completed(result.into()));
    let _ = app.update(Message::Request(Job::Preference(change)));
    assert_eq!(app.confirmation, Some(Job::Preference(change)));
    let _ = app.update(Message::Cancel);
    let _ = app.update(Message::Go(Page::Diagnostics));
    let _ = app.update(Message::Request(Job::Preference(change)));
    assert!(app.confirmation.is_none());
}

fn next_release() -> crate::release::Release {
    crate::release::Release {
        asset_id: 123,
        version: "5.7.0".into(),
        bytes: 3_120_000,
        sha256: "ab".repeat(32),
    }
}

#[test]
fn startup_lookup_is_read_only_and_does_not_replace_an_in_flight_job() {
    use crate::release::Startup;
    let mut app = App::default();
    app.busy = Some(Job::Connect);
    let (sender, receiver) = std::sync::mpsc::channel();
    let task = app.check_on_open(move || {
        sender.send(std::thread::current().id()).unwrap();
        Ok(Some(next_release()))
    });
    let worker = receiver.recv_timeout(Duration::from_secs(3)).unwrap();
    assert_ne!(worker, std::thread::current().id());
    assert_eq!(app.startup, Startup::Checking);
    use iced::futures::{StreamExt, executor::block_on};
    use iced_test::runtime::{Action, task::into_stream};
    let mut replies = into_stream(task).unwrap();
    let Some(Action::Output(checked @ Message::StartupChecked(_))) = block_on(replies.next())
    else {
        panic!("Expected a startup check, not an installer or exit");
    };
    assert!(block_on(replies.next()).is_none());
    let _ = app.update(checked);
    assert!(app.startup_offer().is_none());
    assert_eq!(app.busy, Some(Job::Connect));
    let _ = app.update(Message::Completed(Default::default()));
    assert_eq!(app.startup_offer(), Some(&next_release()));
    assert!(app.entries.is_empty() && app.busy.is_none() && app.confirmation.is_none());
}

#[test]
fn offer_has_direct_consent_and_can_be_deferred_without_losing_manual_updates() {
    use crate::release::Startup;
    let mut app = App::default();
    app.startup = Startup::Checking;
    let v = next_release();
    let _ = app.update(Message::StartupChecked(Ok(Some(v.clone()))));
    let mut ui = iced_test::simulator(app.view());
    ui.click("Mettre à jour maintenant").unwrap();
    // Never dispatch an actual installer from the test harness.
    assert!(matches!(ui.into_messages().next(),Some(Message::UpdateSentinel(r)) if r == v));
    let mut stale = v.clone();
    stale.sha256 = "11".repeat(32);
    let _ = app.update(Message::UpdateSentinel(stale));
    assert!(app.busy.is_none());
    let mut ui = iced_test::simulator(app.view());
    ui.click("Plus tard").unwrap();
    let events = ui.into_messages().collect::<Vec<_>>();
    for message in events {
        let _ = app.update(message);
    }
    assert_eq!(app.startup, Startup::Idle);
    let _ = app.update(Message::UpdateSentinel(v.clone()));
    assert!(app.busy.is_none() && app.confirmation.is_none());
    assert_eq!(app.release.as_ref(), Some(&v));
    let _ = app.update(Message::Go(Page::Updates));
    let _ = app.update(Message::Request(Job::InstallRelease(v.clone())));
    assert_eq!(app.confirmation, Some(Job::InstallRelease(v)));
}

#[test]
fn refused_setup_never_quits_or_erases_the_download_offer() {
    let v = next_release();
    let mut app = App::default();
    app.page = Page::Updates;
    app.release = Some(v.clone());
    app.busy = Some(Job::InstallRelease(v.clone()));
    let failure = ResultSet::failure("Mise à jour", "Autorisation refusée");
    let _ = app.update(Message::Completed(failure.into()));
    assert_eq!(app.release, Some(v.clone()));
    assert!(app.busy.is_none());
    assert_eq!(app.entries[0].status, Level::Error);
    let _ = app.update(Message::Request(Job::FetchRelease(v.clone())));
    assert_eq!(app.confirmation, Some(Job::FetchRelease(v)));
}

#[test]
fn no_startup_offer_when_current_offline_or_superseded_by_manual_lookup() {
    use crate::release::Startup;
    for answer in [Ok(None), Err("Indisponible".to_string())] {
        let mut app = App::default();
        app.startup = Startup::Checking;
        let _ = app.update(Message::StartupChecked(answer.clone()));
        assert!(app.release.is_none() && app.startup_offer().is_none());
        assert_eq!(
            app.startup,
            if answer.is_ok() {
                Startup::Idle
            } else {
                Startup::Offline
            }
        );
        assert!(app.busy.is_none() && app.confirmation.is_none() && app.notice.is_none());
        assert!(app.entries.is_empty() && app.last.is_empty());
    }
    let mut app = App::default();
    app.page = Page::Updates;
    app.startup = Startup::Checking;
    app.supersede_startup(&Job::CheckRelease);
    app.busy = Some(Job::CheckRelease);
    assert_eq!(app.startup, Startup::Idle);
    let mut result = ResultSet::default();
    let mut fresh = next_release();
    fresh.version = "5.8.0".into();
    result.release = crate::release::Lookup::Available(fresh.clone());
    let _ = app.update(Message::Completed(result.into()));
    let _ = app.update(Message::StartupChecked(Ok(Some(next_release()))));
    assert_eq!(app.release, Some(fresh));
    assert!(app.startup_offer().is_none());
}

#[test]
fn catalogue_refresh_does_not_forget_a_deferred_offer_or_prompt_twice() {
    use crate::release::{Lookup, Startup};
    let mut app = App::default();
    app.startup = Startup::Checking;
    let v = next_release();
    let _ = app.update(Message::StartupChecked(Ok(Some(v.clone()))));
    let _ = app.update(Message::RemindLater);
    for state in [
        Lookup::Unverified,
        Lookup::Available(v.clone()),
        Lookup::Current,
    ] {
        let current = matches!(&state, Lookup::Current);
        app.supersede_startup(&Job::Search);
        app.busy = Some(Job::Search);
        let result = ResultSet {
            release: state,
            ..Default::default()
        };
        let _ = app.update(Message::Completed(result.into()));
        assert!(app.startup_offer().is_none());
        assert_eq!(app.release.as_ref(), (!current).then_some(&v));
    }
}

#[test]
fn startup_and_reboot_review_keep_the_latest_verified_result_in_either_order() {
    use crate::release::{Lookup, Startup};
    for early in [true, false] {
        let mut app = App::default();
        app.startup = Startup::Checking;
        app.supersede_startup(&Job::Search);
        app.busy = Some(Job::Search);
        let response = Message::StartupChecked(Ok(Some(next_release())));
        if early {
            let _ = app.update(response.clone());
            assert!(app.startup_offer().is_none());
        }
        let mut fresh = next_release();
        fresh.version = "5.8.0".into();
        let result = ResultSet {
            release: Lookup::Available(fresh.clone()),
            ..Default::default()
        };
        let _ = app.update(Message::Completed(result.into()));
        if !early {
            let _ = app.update(response);
        }
        assert_eq!(app.startup_offer(), Some(&fresh));
    }
}

#[test]
fn desktop_exits_only_when_windows_confirms_opening_the_agreed_setup() {
    use iced::futures::{StreamExt, executor::block_on};
    use iced_test::runtime::{Action, task::into_stream};
    for (job, launched, quit) in [
        (Job::InstallRelease(next_release()), true, true),
        (Job::InstallRelease(next_release()), false, false),
        (Job::FetchRelease(next_release()), true, false),
        (Job::Search, true, false),
    ] {
        let mut app = App::default();
        app.page = Page::Updates;
        app.busy = Some(job);
        let result = ResultSet {
            setup_launched: launched,
            ..Default::default()
        };
        let response = app.update(Message::Completed(result.into()));
        let mut requests = into_stream(response).unwrap();
        assert_eq!(
            matches!(block_on(requests.next()), Some(Action::Exit)),
            quit
        );
        assert!(block_on(requests.next()).is_none());
    }
}

#[test]
fn unchanged_app_offers_are_held_across_batches_but_still_manually_selectable() {
    use crate::winget::{Attempt, Passes, recent_attempts};
    let mut app = demo_app();
    app.page = Page::Updates;
    app.category = Category::Apps;
    let preview = app.applications.take().unwrap();
    let mut result = ResultSet::default();
    for (p, code) in preview.packages.iter().zip([0, 0x80190194u32, 0x8a150010]) {
        result.app_attempts.push(Attempt::new(p, Some(code as i32)));
        result.push(
            Level::Info,
            format!("Application · {}", p.id),
            format!("{} → {} · Résultat (0x{code:08X})", p.current, p.available),
        );
    }
    preview.reconcile(&mut result);
    assert_eq!(result.findings[0].level, Level::Warning);
    assert!(result.findings[0].detail.contains("encore détectée"));
    let entry = history::Entry::from_result("Tout mettre à jour", &result);
    let when = entry.when;
    let encoded = serde_json::to_string(&entry).unwrap();
    let mut reports = [serde_json::from_str::<history::Entry>(&encoded).unwrap()];
    let held = recent_attempts(&reports, when);
    assert_eq!(held.len(), 3);
    assert!(recent_attempts(&reports, when + time::Duration::hours(24)).is_empty());
    assert!(recent_attempts(&reports, when - time::Duration::seconds(1)).is_empty());
    reports[0].version = Some("5.4.0".into());
    reports[0].app_attempts.clear();
    assert_eq!(recent_attempts(&reports, when), held);
    reports[0].task = "Recherche des mises à jour".into();
    assert!(recent_attempts(&reports, when).is_empty());
    let mut passes = Passes::excluding(&held);
    assert!(passes.next(&preview, &[]).is_empty());
    let old = preview.packages[1].clone();
    assert!(held[&old.fingerprint()].reason().contains("404"));
    let mut changed = preview.clone();
    changed.packages[1].available = "99".into();
    assert_eq!(passes.next(&changed, &[]), [changed.packages[1].clone()]);
    changed.packages[0].current = "1".into();
    assert_eq!(passes.next(&changed, &[]), [changed.packages[0].clone()]);
    app.held_apps = held;
    app.applications = Some(preview);
    assert_eq!(app.held_count(), 3);
    assert!(!app.can_upgrade_apps());
    app.applications.as_mut().unwrap().store_pending = true;
    assert!(app.can_upgrade_apps());
    app.applications.as_mut().unwrap().store_pending = false;
    let _ = app.update(Message::SelectAll);
    assert!(app.selected_apps.is_empty());
    let _ = app.update(Message::AppsOnly);
    assert!(app.confirmation.is_none());
    let _ = app.update(Message::SelectPackage(old.key(), true));
    let _ = app.update(Message::InstallSelected);
    assert_eq!(
        app.confirmation,
        Some(Job::UpdateSelected {
            keys: vec![],
            packages: vec![old]
        })
    );
}

#[test]
fn connecting_after_reboot_keeps_overview_until_explicit_choice() {
    let mut app = App::default();
    app.review_on_open = true;
    app.busy = Some(Job::Connect);
    app.origin = Some(Page::Home);
    let _ = app.update(Message::Completed(Default::default()));
    assert_eq!(app.page, Page::Home);
    assert!(app.busy.is_none() && app.review_on_open);
    let mut sim = iced_test::simulator(app.view());
    sim.click("Ignorer pour cette session").unwrap();
    for message in sim.into_messages().collect::<Vec<_>>() {
        let _ = app.update(message);
    }
    assert!(app.busy.is_none() && !app.review_on_open);
    assert_eq!(app.page, Page::Home);
}

#[test]
fn minimize_and_navigate_during_defender_without_losing_the_report() {
    use iced::futures::{StreamExt, executor::block_on};
    use iced_test::runtime::{Action, task::into_stream, window::Action as Window};
    let mut app = demo_app();
    app.page = Page::Protection;
    app.busy = Some(Job::Admin(AdminTask::Antivirus(Scan::Full)));
    app.origin = Some(app.page);
    let mut sim = iced_test::simulator(app.view());
    sim.click("Vue d’ensemble").unwrap();
    for message in sim.into_messages().collect::<Vec<_>>() {
        let _ = app.update(message);
    }
    assert_eq!(app.page, Page::Home);
    let mut actions = into_stream(app.update(Message::Minimize)).unwrap();
    let Some(Action::Window(Window::GetOldest(tx))) = block_on(actions.next()) else {
        panic!("no window query")
    };
    let id = iced::window::Id::unique();
    tx.send(Some(id)).unwrap();
    assert!(
        matches!(block_on(actions.next()),Some(Action::Window(Window::Minimize(x,true))) if x==id)
    );
    let _ = app.update(Message::Go(Page::Updates));
    let _ = app.update(Message::Request(Job::Search));
    assert_eq!(app.busy, Some(Job::Admin(AdminTask::Antivirus(Scan::Full))));
    let _ = app.update(Message::Progress("Lecture".into()));
    assert_eq!(app.step, "Lecture");
    let _ = app.update(Message::Completed(Default::default()));
    assert!(app.busy.is_none());
    assert_eq!(app.page, Page::Updates);
    assert!(app.last.contains_key(&Page::Protection));
    assert!(!app.last.contains_key(&Page::Updates));
    assert_eq!(app.completed_page, Some(Page::Protection));
    let mut sim = iced_test::simulator(app.view());
    sim.click("Voir le résultat").unwrap();
    for msg in sim.into_messages().collect::<Vec<_>>() {
        let _ = app.update(msg);
    }
    assert_eq!(app.page, Page::Protection);
    assert!(app.completed_page.is_none() && app.busy.is_none());
}

#[test]
fn startup_review_matches_only_direct_local_executables_and_exact_publishers() {
    use crate::startup::*;
    let target = r"C:\Program Files (x86)\Steam\steam.exe";
    assert_eq!(executable(&format!("\"{target}\" -silent")), Some(target));
    assert!(personal_app("STEAM", target, "Valve Corp."));
    assert!(!personal_app("SecurityHealth", target, "Valve Corp."));
    assert!(!personal_app("Steam", target, "Example"));
    assert!(!personal_app("Steam", r"C:\Temp\steam.exe", "Valve Corp."));
    assert!(!personal_app(
        "Steam",
        r"\\example\test\steam.exe",
        "Valve Corp."
    ));
    for cmd in [
        r#""C:\folder\a.exe"bad"#,
        r"C:\Program Files\Application.exe",
        r"C:\test.bat",
        r#""C:\test.exe"#,
    ] {
        assert_eq!(executable(cmd), None);
    }
    for path in [
        r"C:\x\..\Target.exe",
        r"C:\file:ads.exe",
        r"\\server\folder\foo.exe",
        "x",
        "",
        r"C:\Windows\svchost.exe",
    ] {
        assert!(metric_key(path).is_none());
    }
    assert!(signal(r"C:\Users\Example\Downloads\test.exe").is_some());
    assert!(signal("cmd.exe").is_some());
    assert_eq!(clean("sample\n\u{202e}name", 30), "samplename");
    let mut report = demo_app().startup_report.unwrap();
    let mut other = report.items[0].clone();
    other.target = r"C:\Other\steam.exe".into();
    other.metrics = Metrics::default();
    other.change = None;
    report.items.push(other);
    let measured = Metrics {
        memory: Some(8),
        boot_ms: Some(400),
    };
    report.sort(&[(metric_key(target).unwrap(), measured)].into());
    assert!(report.items[0].matches(Filter::Review, "Téléchargement"));
    assert!(report.items[1].matches(Filter::Compatible, "VALVE"));
    assert_eq!(report.items[1].metrics.boot_ms, Some(400));
    assert_eq!(
        report
            .items
            .iter()
            .filter(|i| i.matches(Filter::Measured, ""))
            .count(),
        1
    );
    let result = ResultSet {
        startup_report: Some(report),
        ..Default::default()
    };
    assert!(!serde_json::to_string(&result).unwrap().contains("Steam"));
    assert!(
        !history::Entry::from_result("Démarrage", &result)
            .text()
            .contains("Steam")
    );
}

#[test]
fn startup_changes_require_an_exact_confirmation_in_the_current_account() {
    for restore in [false, true] {
        let mut app = demo_app();
        app.admin = Some(true);
        let row = &mut app.startup_report.as_mut().unwrap().items[0];
        let mut change = row.change.take().unwrap();
        change.restore = restore;
        if restore {
            row.state = crate::startup::State::Disabled;
        }
        row.change = Some(change.clone());
        let job = Job::ChangeStartup(change.clone());
        assert!(!job.needs_admin() && job.confirm() && !job.direct());
        let _ = app.update(Message::Request(job.clone()));
        assert!(app.confirmation.is_none());
        let _ = app.update(Message::Go(Page::Startup));
        let mut sim = iced_test::simulator(app.view());
        sim.click(if restore { "Restaurer" } else { "Désactiver" })
            .unwrap();
        for msg in sim.into_messages().collect::<Vec<_>>() {
            let _ = app.update(msg);
        }
        assert_eq!(app.confirmation, Some(job.clone()));
        let _ = app.update(Message::Cancel);
        assert!(app.busy.is_none() && app.confirmation.is_none());
        let _ = app.update(Message::Request(job.clone()));
        app.startup_report.as_mut().unwrap().items[0].change = None;
        let _ = app.update(Message::Confirm);
        assert!(app.busy.is_none() && app.notice.is_some());
        let row = &mut app.startup_report.as_mut().unwrap().items[0];
        row.source = crate::startup::Source::Machine;
        row.change = Some(change);
        let _ = app.update(Message::Request(job));
        assert!(app.busy.is_none() && app.confirmation.is_none());
    }
}

#[test]
fn active_defender_paths_are_read_only_and_not_matched_by_file_name() {
    use crate::startup::*;
    let mut report = demo_app().startup_report.unwrap();
    let mut second = report.items[0].clone();
    second.target = r"C:\Other\steam.exe".into();
    second.change = None;
    report.items.push(second);
    for resource in [
        r"webfile:_C:\path\steam.exe|https://example.test",
        r"file:_steam.exe",
        r"file:_C:\steam.exe|other",
        r"regkey:_HKCU\test",
    ] {
        assert!(threat_file(resource).is_none());
    }
    let file = threat_file(r"file:_C:\Program Files (x86)\Steam\STEAM.EXE").unwrap();
    assert_eq!(report.mark_active(&[file].into()), 1);
    report.sort(&Default::default());
    assert_eq!(report.items[0].review, Some(ACTIVE));
    assert!(report.items[0].change.is_none());
    assert_eq!(
        report
            .items
            .iter()
            .filter(|i| i.review == Some(ACTIVE))
            .count(),
        1
    );
}

#[test]
fn an_expired_hold_is_removed_in_an_idle_session_but_not_during_consent() {
    use crate::winget::Attempt;
    let mut app = demo_app();
    app.page = Page::Updates;
    let p = app.applications.as_ref().unwrap().packages[0].clone();
    let mut attempt = Attempt::new(&p, Some(0));
    attempt.until = Some(time::OffsetDateTime::now_utc() - time::Duration::seconds(1));
    app.held_apps.insert(p.fingerprint(), attempt);
    app.confirmation = Some(Job::UpdateAll {
        keys: vec![],
        apps: Some(Default::default()),
    });
    let _ = app.update(Message::Tick);
    assert_eq!(app.held_count(), 1);
    let _ = app.update(Message::Cancel);
    let _ = app.update(Message::Tick);
    assert_eq!(app.held_count(), 0);
}

#[test]
fn cleanup_limits_multiple_browser_profiles_to_known_cache_leaves() {
    let (_keep, path) = tmp();
    let files = [
        "Temp/working/trace.tmp",
        "Google/Chrome/User Data/Default/Cache/Cache_Data/8899aabbccddeeff_1",
        "Google/Chrome/User Data/Profile 20/Cache/Cache_Data/f_000013",
        "Mozilla/Firefox/Profiles/1ab2cd3e.travail/cache2/entries/0123456789ABCDEF0123456789ABCDEF01234567",
    ];
    let protected = [
        "Temp/notes",
        "Temp/photo.jpg",
        "Temp/Recovery/important.tmp",
        "Temp/Saved Games/game.tmp",
        "Temp/D3DSCache/shader.cache",
        "Temp/Sessions/session.tmp",
        "Google/Chrome/User Data/Default/Network/Cookies",
        "Google/Chrome/User Data/Default/History",
        "Google/Chrome/User Data/Profile 20/Login Data",
        "Google/Chrome/User Data/Profile 20/Sessions/Session_12",
        "Google/Chrome/User Data/Profile 20/Cache/Cache_Data/index",
        "Google/Chrome/User Data/Profile 20/Cache/Cache_Data/data/f_123456",
        "Google/Chrome/User Data/Profile 20/Cache/Cache_Data/f_NOTHEX",
        "Google/Chrome/User Data/Profile 20/Code Cache/js/1234567890abcdef_0",
        "Google/Chrome/User Data/Other/Cache/Cache_Data/1234567890abcdef_0",
        "Mozilla/Firefox/Profiles/1ab2cd3e.travail/sessionstore.jsonlz4",
        "Mozilla/Firefox/Profiles/1ab2cd3e.travail/logins.json",
        "Mozilla/Firefox/Profiles/1ab2cd3e.travail/cache2/entries/cookies.sqlite",
        "Mozilla/Firefox/Profiles/other/cache2/entries/0123456789ABCDEF0123456789ABCDEF01234567",
    ];
    for f in files.iter().chain(protected.iter()) {
        let p = path.join(f);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, b"data").unwrap();
    }
    let fresh = cleanup::preview(&path, SystemTime::now()).unwrap();
    assert_eq!(fresh.count(), 0);
    assert_eq!(fresh.stats[2].recent, 2);
    let when = SystemTime::now() + Duration::from_secs(8 * 86400);
    let view = cleanup::preview(&path, when).unwrap();
    assert_eq!(view.count(), files.len());
    assert_eq!(view.size(), 16);
    assert_eq!(view.stats[2].profiles, 2);
    assert_eq!(view.stats[2].oldest_days, 8);
    assert_eq!(view.stats[5].profiles, 1);
    let browsers = view.selected([false, false, true, false, false, true]);
    let blocked = cleanup::clean_checked(&path, &browsers, when, |name| match name {
        "chrome.exe" => Some(true),
        "firefox.exe" => None,
        _ => panic!("unexpected process"),
    });
    assert_eq!(blocked.findings.len(), 2);
    assert_eq!(blocked.level(), Level::Warning);
    assert!(files.iter().all(|f| path.join(f).exists()));
    let report = cleanup::clean(&path, &view, when);
    assert_eq!(report.level(), Level::Ok);
    assert_eq!(report.findings.len(), 3);
    for f in files {
        assert!(!path.join(f).exists(), "{f}");
    }
    for f in protected {
        assert_eq!(fs::read(path.join(f)).unwrap(), b"data", "{f}");
    }
    assert_eq!(cleanup::preview(&path, when).unwrap().count(), 0);
    assert_eq!(cleanup::clean(&path, &view, when).level(), Level::Warning);
}

#[test]
fn cleanup_refuses_replaced_object_even_with_same_length_and_date() {
    let (_keep, path) = tmp();
    let temp = path.join("Temp");
    fs::create_dir(&temp).unwrap();
    let file = temp.join("test.tmp");
    fs::write(&file, b"original").unwrap();
    let stamp = fs::metadata(&file).unwrap().modified().unwrap();
    let later = SystemTime::now() + Duration::from_secs(8 * 86400);
    let view = cleanup::preview(&path, later).unwrap();
    assert_eq!(view.count(), 1);
    fs::rename(&file, path.join("elsewhere")).unwrap();
    fs::write(&file, b"replaced").unwrap();
    fs::File::options()
        .write(true)
        .open(&file)
        .unwrap()
        .set_modified(stamp)
        .unwrap();
    assert_eq!(cleanup::clean(&path, &view, later).level(), Level::Warning);
    assert_eq!(fs::read(file).unwrap(), b"replaced");
}
