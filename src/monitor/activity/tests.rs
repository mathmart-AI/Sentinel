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
