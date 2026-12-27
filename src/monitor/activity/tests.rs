use super::*;
use std::sync::Arc;

const START: i64 = 1_800_000_000;

fn processes(cpu: u64, io: u64) -> Snapshot {
    Snapshot {
        cores: 4,
        engines: BTreeMap::new(),
        limited: false,
        processes: BTreeMap::from([
            (
                ProcessId {
                    pid: 1,
                    created: 123456780,
                },
                Process {
                    name: "browser.exe".into(),
                    cpu_ticks: cpu,
                    bytes: Some(io),
                    ram: Some(1000),
                },
            ),
            (
                ProcessId {
                    pid: 2,
                    created: 123456781,
                },
                Process {
                    name: "BROWSER.EXE".into(),
                    cpu_ticks: cpu,
                    bytes: Some(io),
                    ram: Some(2000),
                },
            ),
            (
                ProcessId {
                    pid: 3,
                    created: 123456782,
                },
                Process {
                    name: "game.exe".into(),
                    cpu_ticks: 0,
                    bytes: None,
                    ram: Some(4000),
                },
            ),
        ]),
    }
}

#[test]
fn groups_siblings_by_name_but_matches_each_process_by_creation_time() {
    let before = processes(0, 0);
    let mut next = processes(10_000_000, 256);
    let current = next.compare(Some(&before), 2000);
    let row = &current.apps["browser.exe"];
    assert_eq!(
        (row.instances, row.cpu, row.ram, row.io),
        (2, Some(25.), Some(3000), Some(512))
    );
    assert!(current.apps["game.exe"].io.is_none());
    let p = next
        .processes
        .remove(&ProcessId {
            pid: 1,
            created: 123456780,
        })
        .unwrap();
    next.processes.insert(
        ProcessId {
            pid: 1,
            created: 999999999,
        },
        p,
    );
    let sample = next.compare(Some(&before), 2000);
    assert_eq!(sample.apps["browser.exe"].cpu, Some(12.5));
    assert_eq!(sample.apps["browser.exe"].io, Some(256));
}

#[test]
fn gpu_uses_the_busiest_engine_of_the_same_process_lifetimes() {
    let before = processes(0, 0);
    let mut next = processes(1, 1);
    next.engines = BTreeMap::from([
        (1, BTreeMap::from([((15, 0, 1), 30.), ((15, 0, 2), 42.)])),
        (
            2,
            BTreeMap::from([((15, 0, 1), 36.), ((15, 1, 1), 44.), ((9, 0, 1), 55.)]),
        ),
        (3, BTreeMap::from([((15, 0, 1), f64::NAN)])),
    ]);
    let sample = next.compare(Some(&before), 5000);
    assert_eq!(sample.apps["browser.exe"].gpu, Some(66.));
    assert_eq!(sample.apps["game.exe"].gpu, None);
    assert_eq!(next.compare(None, 5000).apps["browser.exe"].gpu, None);
    let mut t = Tracker::default();
    t.period = Period::Week;
    t.summary.observe(&sample, START);
    t.sort = Sort::Gpu;
    assert_eq!(t.rows()[0].gpu_peak, Some(66.));
    assert_eq!(t.rows()[0].gpu, Some(66.));
    assert_eq!(t.rows()[1].gpu, None);
    next.processes.remove(&ProcessId {
        pid: 2,
        created: 123456781,
    });
    assert_eq!(
        next.compare(Some(&before), 5000).apps["browser.exe"].gpu,
        Some(42.)
    );
}

#[test]
fn not_a_rate_until_two_compatible_samples_and_no_spike_after_sleep() {
    let a = processes(900_000_000, 1024);
    let b = processes(2, 0);
    for sample in [
        a.compare(None, 5000),
        a.compare(Some(&b), 0),
        a.compare(Some(&b), 91_000),
        b.compare(Some(&a), 2000),
    ] {
        let p = &sample.apps["browser.exe"];
        assert_eq!((p.cpu, p.io, p.ram), (None, None, Some(3000)));
    }
    let mut bad = a;
    bad.cores = 8;
    assert_eq!(bad.compare(Some(&b), 1000).elapsed_ms, 0);
    assert!(!valid_name(r"C:\Users\private\app.exe"));
    assert!(!valid_name("test.exe\n"));
    assert!(!valid_name("abc\u{202e}.exe"));
    assert!(valid_name("présentation 🚀.exe"));
}

fn record(t: i64, ms: u64, cpu: f64, ram: u64, io: u64) -> Bucket {
    let mut b = Bucket::new(t);
    let r = Reading {
        name: "jeu.exe".into(),
        instances: 1,
        cpu: Some(cpu),
        gpu: None,
        ram: Some(ram),
        io: Some(io),
    };
    b.observe(
        &Sample {
            apps: BTreeMap::from([("jeu.exe".into(), r)]),
            limited: false,
            elapsed_ms: ms,
        },
        t,
    );
    b.temperatures(
        Temperatures {
            cpu: Some(70.),
            gpu: Some(59.),
            disk: None,
        },
        t,
    );
    b
}

#[test]
fn average_is_weighted_by_elapsed_time_not_redraw_or_sample_count() {
    let mut b = record(START, 5000, 90., 400, 100);
    b.merge(&record(START + 30, 30_000, 20., 50, 25));
    b.merge(&Bucket {
        elapsed_ms: 15_000,
        ..Default::default()
    });
    let mut tracker = Tracker::default();
    tracker.period = Period::Hour;
    tracker.summary = b;
    let r = &tracker.rows()[0];
    assert_eq!(r.cpu, Some(21.));
    assert_eq!(r.ram, Some(70));
    assert_eq!(r.io, Some(125));
    assert_eq!(r.seen_ms, 35_000);
    assert_eq!(r.cpu_peak, Some(90.));
}

#[test]
fn eight_days_of_local_measurements_are_bounded_and_exclude_future_or_expired_records() {
    let mut history = Journal::default();
    for i in 0..=8 * 96 {
        let t = START + i * SLOT;
        let _ = history.current_at(t, t);
        history.buckets.insert(t, record(t, 30_000, 20., 128, 10));
    }
    let end = START + 8 * 86400;
    assert_eq!(history.buckets.len(), 672);
    let b = history.buckets.remove(&(end - SLOT)).unwrap();
    let trend = history.trend(end, Period::Hour);
    assert_eq!(trend.len(), 4);
    assert_eq!(trend[2], [None; 3]);
    assert_eq!(trend[3], [Some(70.), Some(59.), None]);
    history.buckets.insert(end - SLOT, b);
    for (period, n) in [(Period::Week, 672), (Period::Day, 96), (Period::Hour, 4)] {
        let view = history.summary(end, period);
        assert_eq!(view.elapsed_ms, 30_000 * n);
        assert_eq!(view.heat[0].mean(), Some(70.));
        assert_eq!(view.heat[0].count as u64, n);
        assert_eq!(view.heat[2].mean(), None);
        assert_eq!(view.apps["jeu.exe"].io, Some(n * 10));
    }
    let _ = history.current_at(START, START);
    assert_eq!(history.buckets.len(), 1);
    assert!(history.summary(START, Period::Day).apps.is_empty());
}

#[test]
fn no_zero_or_invalid_temperatures_and_date_belongs_to_actual_peak() {
    let mut bucket = Bucket::new(START);
    for (i, t) in [f64::NAN, 0., -50., 151., 54., 79., 68.]
        .into_iter()
        .enumerate()
    {
        bucket.temperatures(
            Temperatures {
                gpu: Some(t),
                ..Default::default()
            },
            START + i as i64,
        );
    }
    assert_eq!(bucket.heat[0], Heat::default());
    let gpu = bucket.heat[1];
    assert_eq!((gpu.count, gpu.peak, gpu.peak_at), (3, 79., START + 5));
    assert_eq!(gpu.mean(), Some(67.));
}

#[test]
fn ranking_is_per_metric_and_disk_keeps_no_process_identity() {
    let old = processes(0, 0);
    let sample = processes(30_000_000, 256).compare(Some(&old), 5000);
    let mut b = Bucket::new(START);
    b.observe(&sample, START);
    let data = serde_json::to_string(&b).unwrap();
    for word in ["pid", "created", "123456780", "C:", "Path", "CommandLine"] {
        assert!(!data.contains(word));
    }
    let mut t = Tracker::default();
    t.live = sample;
    assert_eq!(t.rows()[0].name, "browser.exe");
    t.sort = Sort::Ram;
    assert_eq!(t.rows()[0].name, "game.exe");
    t.sort = Sort::Io;
    assert_eq!(t.rows()[0].io, Some(102));
}

#[test]
fn disabled_history_stays_empty_and_stop_ignores_late_providers() {
    let mut tracker = Tracker::default();
    let _ = tracker.sync(true, false);
    tracker.loaded = true;
    let _ = tracker.update(Action::Toggle, true);
    let _ = tracker.update(
        Action::Processes(panel::Capture::start(0), Some(Arc::new(processes(0, 0)))),
        true,
    );
    let _ = tracker.update(
        Action::Sensors(
            panel::Capture::start(0),
            Some(Temperatures {
                cpu: Some(52.),
                ..Default::default()
            }),
        ),
        true,
    );
    assert!(!tracker.has_data());
    let _ = tracker.update(Action::Start, true);
    assert!(tracker.enabled);
    assert!(tracker.live.apps.is_empty());
    let _ = tracker.sync(false, false);
    assert!(tracker.active());
    let _ = tracker.update(Action::Stop, true);
    let _ = tracker.update(
        Action::Sensors(panel::Capture::start(1), Some(Temperatures::default())),
        false,
    );
    assert!(!tracker.active());
    assert!(!tracker.has_data());
    assert!(tracker.last_heat.is_none());
}

#[test]
fn activity_board_renders_and_switches_periods() {
    use crate::app::{App, Message, Page};
    let mut app = App::default();
    let _ = app.update(Message::Go(Page::Monitor));
    let t = &mut app.monitor.activity;
    t.loaded = true;
    t.expanded = true;
    t.enabled = true;
    t.period = Period::Week;
    let output = std::env::var_os("SENTINEL_UI_TEST_DIR").map(std::path::PathBuf::from);
    let mut week = Journal::default();
    for i in 0..672 {
        let current = START + i * SLOT;
        if !(20..=88).contains(&(i % 96)) {
            continue;
        }
        let load = (i as f64 / 4.).sin().abs();
        let gaming = i % 96 > 70;
        let mut b = Bucket::new(current);
        let mut apps = BTreeMap::new();
        for (name, enabled, cpu, gpu, ram, io) in [
            ("jeu.exe", gaming, 59., 95., 4860, 600),
            ("navigateur.exe", true, 16., 8., 1400, 175),
            ("capture.exe", gaming, 32., 48., 1800, 6800),
            ("musique.exe", true, 4., 1., 310, 58),
            ("synchronisation.exe", true, 7., 0., 98, 110),
        ] {
            if !enabled {
                continue;
            }
            apps.insert(
                name.to_string(),
                Reading {
                    name: name.into(),
                    instances: 1,
                    cpu: Some(load * cpu),
                    gpu: Some(load * gpu),
                    ram: Some(ram * 1_048_576),
                    io: Some(io * 1024 * 1024),
                },
            );
        }
        b.observe(
            &Sample {
                apps,
                elapsed_ms: SLOT as u64 * 1000,
                limited: false,
            },
            current + SLOT - 1,
        );
        b.temperatures(
            Temperatures {
                cpu: Some(if gaming { 66. } else { 46. } + load * 14.),
                gpu: Some(if gaming { 55. } else { 36. } + load * 17.),
                disk: None,
            },
            current,
        );
        week.buckets.insert(current, b);
    }
    let end = START + WEEK - 1;
    for (w, h) in [(880, 580), (1150, 1620)] {
        let t = &mut app.monitor.activity;
        t.summary = week.summary(end, Period::Week);
        t.trend = week.trend(end, Period::Week);
        t.leaders = week.leaders(end, Period::Week, Sort::Cpu, Basis::Period, "", false);
        let mut sim = iced_test::Simulator::with_size(
            iced::Settings::default(),
            iced::Size::new(w as f32, h as f32),
            app.view(),
        );
        sim.find("Suivi 7 j actif").unwrap();
        sim.find("Voir le maximum").unwrap();
        sim.find("Pendant l’exécution").unwrap();
        sim.find("navigateur.exe").unwrap();
        sim.find("Indisponible").unwrap();
        sim.find("Aucun relevé sur la période.").unwrap();
        if let Some(dir) = &output {
            for dark in [true, false] {
                let snap = sim.snapshot(&crate::ui::palette::theme(dark)).unwrap();
                assert!(
                    snap.matches_image(dir.join(format!("activity-{w}-{dark}")))
                        .unwrap()
                );
            }
        }
        if w == 1150 {
            sim.click("Pendant l’exécution").unwrap();
            sim.click("jeu.exe").unwrap();
        }
        sim.click("24 h").unwrap();
        for m in sim.into_messages() {
            let _ = app.update(m);
        }
        assert_eq!(app.monitor.activity.period, Period::Day);
        if w == 1150 {
            assert_eq!(app.monitor.activity.basis, Basis::Present);
            assert!(app.monitor.activity.exact);
            assert_eq!(app.monitor.activity.query, "jeu.exe");
        }
        app.monitor.activity.period = Period::Week;
    }
}

#[test]
fn installed_window_navigation_layout() {
    use crate::{
        app::{App, Message, Page},
        monitor::Event,
    };
    for (width, height) in [(1150., 775.), (1150., 720.), (880., 580.)] {
        let mut app = App::default();
        app.admin = Some(true);
        app.monitor.activity.loaded = true;
        let click = |app: &App, x, y| {
            let mut sim = iced_test::Simulator::with_size(
                iced::Settings::default(),
                iced::Size::new(width, height),
                app.view(),
            );
            sim.point_at(iced::Point::new(x, y));
            let _ = sim.simulate(iced_test::simulator::click());
            sim.into_messages().next().unwrap()
        };
        let open = click(&app, 375., 416.);
        assert!(matches!(open, Message::OpenActivity));
        let _ = app.update(open);
        assert!(app.monitor.activity_open() && !app.monitor.background());
        assert!(matches!(
            click(&app, 316., 207.),
            Message::Monitor(Event::Activity(Action::Start))
        ));
        assert!(matches!(
            click(&app, 480., 159.),
            Message::Monitor(Event::Activity(Action::Period(Period::Week)))
        ));
        let _ = app.update(Message::Monitor(Event::Activity(Action::Toggle)));
        let _ = app.update(Message::Go(Page::Home));
        assert!(matches!(
            click(&app, 87., if height < 750. { 159. } else { 234. }),
            Message::Go(Page::Monitor)
        ));
        let _ = app.update(Message::Go(Page::Monitor));
        assert!(matches!(
            click(&app, 330., 149.),
            Message::Monitor(Event::Activity(Action::Toggle))
        ));
    }
}

fn scratch_dir(root: &tempfile::TempDir) -> std::path::PathBuf {
    // macOS /var is a symlink; Windows canonicalize() returns a verbatim
    // prefix, which the normal local-directory policy intentionally rejects.
    #[cfg(unix)]
    return root.path().canonicalize().unwrap();
    #[cfg(not(unix))]
    root.path().to_path_buf()
}

#[test]
#[ignore = "Local synthetic seven-day responsiveness benchmark, no live data"]
fn weekly_stress() {
    use std::{hint::black_box, time::Instant};
    let root = tempfile::tempdir().unwrap();
    let dir = scratch_dir(&root);
    let end = START + WEEK - 1;
    for count in [65, 256] {
        let start = Instant::now();
        for index in 0..672 {
            let time = START + index * SLOT;
            let mut slot = Bucket::new(time);
            let mut apps = BTreeMap::new();
            for n in 0..count {
                let name = format!("activité-de-test-{n:03}.exe");
                let weight = f64::from((n * 7 + index as i32) % count) / f64::from(count);
                apps.insert(
                    name.clone(),
                    Reading {
                        name,
                        cpu: Some(100.0 * weight / f64::from(count)),
                        ram: Some(100_000_000 + (weight * 1e8) as u64),
                        gpu: (n % 3 == 0).then_some(100.0 * weight / f64::from(count)),
                        io: Some((1e9 * weight) as u64),
                        instances: 2,
                    },
                );
            }
            slot.observe(
                &Sample {
                    apps,
                    elapsed_ms: 900_000,
                    limited: false,
                },
                time + 899,
            );
            slot.temperatures(
                Temperatures {
                    cpu: Some(73.),
                    gpu: Some(62.),
                    disk: Some(38.),
                },
                time + 150,
            );
            archive::save(&dir, &slot).unwrap();
        }
        let write_ms = start.elapsed().as_millis();
        let size: u64 = std::fs::read_dir(dir.join("SentinelMaintenance/Activite-v1"))
            .unwrap()
            .map(|p| p.unwrap().metadata().unwrap().len())
            .sum();
        let start = Instant::now();
        let loaded = archive::load(&dir, end).unwrap();
        assert!(!loaded.incomplete && loaded.journal.buckets.len() == 672);
        let read_ms = start.elapsed().as_millis();
        let mut times = Vec::new();
        for _ in 0..15 {
            let start = Instant::now();
            let summary = loaded.journal.summary(end, Period::Week);
            let leaders =
                loaded
                    .journal
                    .leaders(end, Period::Week, Sort::Cpu, Basis::Period, "", false);
            assert_eq!(summary.apps.len(), count as usize);
            assert_eq!(summary.elapsed_ms, 604_800_000);
            assert_eq!(leaders.iter().flatten().count(), 672);
            black_box((summary, leaders));
            times.push(start.elapsed().as_micros());
        }
        times.sort();
        println!(
            "7d bench · {count} groups · {size} bytes · write {write_ms} ms · read {read_ms} ms · median {} us · maximum {} us",
            times[7], times[14]
        );
        archive::clear(&dir).unwrap();
    }
}

#[test]
#[ignore = "Replay a week of half-minute readings without waiting for wall time"]
fn replay_measurements() {
    let root = tempfile::tempdir().unwrap();
    let dir = scratch_dir(&root);
    let mut week = Journal::default();
    let mut base = processes(0, 0);
    let elapsed_ms = 30_000u64;
    let mut temp_count = 0;
    let mut peak_at = 0;
    let mut writes = 0;
    for n in 0..20160u64 {
        let captured = START + (n as i64) * 30 + 29;
        let next = processes((n + 1) * 30_000_000, (n + 1) * 1024);
        let sample = next.compare(Some(&base), elapsed_ms);
        let bucket = week.current_at(captured, captured);
        bucket.observe(&sample, captured);
        if n % 2 == 1 {
            let peak = n == 18_001;
            if peak {
                peak_at = captured;
            }
            bucket.temperatures(
                Temperatures {
                    cpu: Some(if peak { 84. } else { 42. }),
                    gpu: Some(52.),
                    disk: None,
                },
                captured,
            );
            temp_count += 1;
            archive::save(&dir, bucket).unwrap();
            writes += 1;
        }
        base = next;
    }
    let end = START + WEEK - 1;
    let loaded = archive::load(&dir, end).unwrap();
    assert_eq!(loaded.journal.buckets.len(), 672);
    assert!(!loaded.incomplete);
    let summary = loaded.journal.summary(end, Period::Week);
    assert_eq!(summary.heat[0].count, 10_080);
    assert_eq!(summary.heat[0].peak, 84.);
    assert_eq!(summary.heat[0].peak_at, peak_at);
    assert_eq!(summary.heat[2].mean(), None);
    assert_eq!(summary.elapsed_ms, 604_800_000);
    assert_eq!(summary.apps["browser.exe"].cpu_ms, 604_800_000);
    assert_eq!(summary.apps["browser.exe"].io, Some(2 * 20160 * 1024));
    println!(
        "Replay: 20160 samples, {temp_count} temperatures, {writes} saves; 672 slots; expected peak recovered."
    );
}

#[test]
fn shared_local_folder_does_not_mix_activity_records_reports_or_support_zip() {
    use crate::{history, model::ResultSet, support::Preview, timeline::Timeline};
    use std::{fs, io::Read};
    let temp = tempfile::tempdir().unwrap();
    let local = scratch_dir(&temp);
    let parent = history::directory(&local).unwrap();
    let now = time::OffsetDateTime::now_utc();
    let entry = history::Entry::from_result("Profil de jeu", &ResultSet::default());
    history::record(&parent, &entry).unwrap();
    let mut b = record(now.unix_timestamp(), 5000, 44., 8, 22);
    let secret = "profil-prive-12345.exe";
    let mut app = b.apps.remove("jeu.exe").unwrap();
    app.name = secret.into();
    b.apps.insert(secret.into(), app);
    archive::save(&local, &b).unwrap();
    assert!(
        archive::load(&local, now.unix_timestamp())
            .unwrap()
            .journal
            .summary(now.unix_timestamp(), Period::Week)
            .apps
            .contains_key(secret)
    );
    let reports = history::read(&parent).unwrap();
    assert_eq!(reports.len(), 1);
    let preview = Preview::from_period(&Timeline::default(), &reports).unwrap();
    let target = preview.save(&parent).unwrap();
    let raw = fs::read(&target).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&raw)).unwrap();
    assert_eq!(zip.len(), 1);
    let mut txt = String::new();
    zip.by_name("diagnostic.txt")
        .unwrap()
        .read_to_string(&mut txt)
        .unwrap();
    assert_eq!(txt, preview.text());
    assert!(!txt.contains(secret));
    archive::clear(&local).unwrap();
    assert_eq!(history::read(&parent).unwrap().len(), 1);
    assert_eq!(fs::read(&target).unwrap(), raw);
}
