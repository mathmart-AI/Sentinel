use super::*;
mod collections;

fn stamp(n: i64) -> Stamp {
    Stamp(1_800_000_000_000 + n * 60_000)
}
fn sample(n: i64, score: u8) -> Report {
    Report {
        when: stamp(n),
        scores: [Some(Score(score)); 5],
    }
}

#[test]
fn parses_wall_time_not_localized_label() {
    let t = Stamp::parse("738567:70153144").unwrap();
    assert_eq!(t.display(), "16/02/2023 · 19:29:13");
    assert_eq!(
        Stamp::parse("735715:37344280").unwrap().display(),
        "27/04/2015 · 10:22:24"
    );
    for invalid in [
        "",
        "abc",
        "MostRecentAssessment",
        "738567:86400000",
        "0:0",
        "738567:+12",
        "12::44",
        "90000000:0",
        "-5:19",
        "9999999:2",
    ] {
        assert!(Stamp::parse(invalid).is_none(), "{invalid}");
    }
}

#[test]
fn exact_points_not_percentages() {
    assert_eq!(
        Score::parse(7.4).unwrap().delta(Score::parse(7.7).unwrap()),
        "+0,3 pt"
    );
    assert_eq!(Score(77).delta(Score(74)), "−0,3 pt");
    assert_eq!(Score(77).delta(Score(77)), "0,0 pt");
    for invalid in [0., -0.1, 0.9, 42., 7.46, f32::NAN, f32::INFINITY] {
        assert_eq!(Score::parse(invalid), None);
    }
}

fn setup() -> Context {
    Context {
        build: Some("26100.100".into()),
        cpu: Some("CPU".into()),
        memory: Some("16 Gio".into()),
        disk: Some("SSD".into()),
        disk_key: Some([1; 32]),
        graphics: Some("GPU".into()),
        drivers: Some("GPU : 1.0".into()),
        scheme: Some(crate::profiles::BALANCED.into()),
        load: Some(7),
    }
}

#[test]
fn accepts_only_a_complete_new_report_in_the_current_interval() {
    let r = sample(2, 74);
    let check = |r: &Report, prior, start, end, elapsed| {
        r.check_new(prior, stamp(start), stamp(end), elapsed)
    };
    assert!(check(&r, None, 1, 3, 120_010).is_ok());
    assert!(check(&r, Some(stamp(1)), 1, 3, 120_000).is_ok());
    assert!(check(&r, Some(stamp(2)), 1, 3, 120_000).is_err());
    assert!(check(&r, None, 3, 4, 60_000).is_err());
    assert!(check(&r, None, 0, 1, 60_000).is_err());
    assert!(check(&r, None, 1, 3, 33_000).is_err());
    assert!(check(&r, None, 3, 1, 120_000).is_err());
    for score in [None, Some(Score(0)), Some(Score(100))] {
        let mut bad = r.clone();
        bad.scores[4] = score;
        assert!(check(&bad, None, 1, 3, 120_000).is_err());
    }
}

#[test]
fn changed_or_unknown_conditions_suppress_only_affected_scores() {
    let a = setup();
    let mask = |b: &Context| std::array::from_fn::<_, 5, _>(|i| a.reason(b, i).is_some());
    assert_eq!(mask(&a), [false; 5]);
    let mut b = a.clone();
    b.disk_key = Some([3; 32]);
    assert_eq!(mask(&b), [true, false, false, true, false]);
    b.disk_key = None;
    assert_eq!(mask(&b), [true, false, false, true, false]);
    b = a.clone();
    b.drivers = None;
    assert_eq!(mask(&b), [true, false, false, false, true]);
    b = a.clone();
    b.memory = None;
    assert_eq!(mask(&b), [true, true, true, false, false]);
    b = a.clone();
    b.scheme = Some(crate::profiles::PERFORMANCE.into());
    assert_eq!(mask(&b), [false; 5]);
    b.scheme = None;
    assert_eq!(mask(&b), [true; 5]);
    b = a.clone();
    b.build = None;
    assert_eq!(mask(&b), [true; 5]);
    for load in [Some(23), Some(85), None] {
        b = a.clone();
        b.load = load;
        assert_eq!(mask(&b), [true; 5]);
    }
}

use crate::{
    model::{AdminTask, Job, ResultSet},
    tests::{environment, tmp},
};

#[test]
fn pinned_reference_survives_rollover_and_removal_never_erases_other_runs() {
    let mut book = Journal::default();
    for n in 1..=40 {
        book.record(sample(n, 73), setup(), None).unwrap();
    }
    assert_eq!(book.runs.len(), MAX_RUNS);
    assert_eq!(book.reference, Some(stamp(1)));
    assert_eq!(book.after, Some(stamp(40)));
    assert_eq!(book.runs[1].report.when, stamp(12));
    assert!(book.record(sample(40, 73), setup(), None).is_err());
    assert!(book.record(sample(11, 73), setup(), None).is_err());
    assert!(book.update(Select::Pin(stamp(2))).is_err());
    book.update(Select::Pin(stamp(17))).unwrap();
    assert!(book.update(Select::Compare(stamp(17))).is_err());
    assert!(book.update(Select::Compare(stamp(1))).is_err());
    book.update(Select::Compare(stamp(18))).unwrap();
    book.update(Select::Remove(stamp(18))).unwrap();
    assert!(book.after.is_none());
    book.update(Select::Compare(stamp(21))).unwrap();
    book.update(Select::Remove(stamp(17))).unwrap();
    assert!(book.after.is_none() && book.reference.is_none());
    assert_eq!(book.runs.len(), MAX_RUNS - 2);
    assert!(book.find(Some(stamp(21))).is_some());
}

fn after(plan: &Plan) -> Environment {
    Environment {
        current: plan.target.clone(),
        backup: Some(crate::profiles::Backup {
            machine: plan.env.machine.clone(),
            applied: plan.target.clone(),
            original: plan.env.current.clone(),
            pending: None,
            temporary: false,
        }),
        ..plan.env.clone()
    }
}

#[test]
fn first_measurement_recognizes_only_one_verifiable_profile() {
    let mut env = environment();
    let plan = env.plan(Profile::Gaming).unwrap();
    let mut verified = after(&plan);
    assert_eq!(
        ProfileState::identify(&verified).matching,
        Some(Profile::Gaming)
    );
    verified.backup.as_mut().unwrap().pending = Some(plan.target.clone());
    assert_eq!(ProfileState::identify(&verified).matching, None);
    verified.backup = None;
    assert_eq!(ProfileState::identify(&verified).matching, None);
    // Gaming and Recording result in exactly the same settings here.
    env.current.flags[1..3].fill(Some(0));
    let ambiguous = after(&env.plan(Profile::Gaming).unwrap());
    assert_eq!(ProfileState::identify(&ambiguous).matching, None);
}

#[test]
fn only_verified_permanent_profile_changes_are_attached() {
    let plan = environment().plan(Profile::Gaming).unwrap();
    let verified = after(&plan);
    let mut book = Journal::default();
    assert!(!book.changed(stamp(2), &plan, Some(&verified)));
    book.record(sample(1, 73), setup(), None).unwrap();
    assert!(!book.changed(stamp(2), &plan, None));
    assert!(!book.changed(stamp(2), &plan, Some(&plan.env)));
    assert!(!book.changed(
        stamp(2),
        &plan,
        Some(&Environment {
            machine: "other".into(),
            ..verified.clone()
        })
    ));
    assert!(!book.changed(
        stamp(2),
        &Plan {
            temporary: true,
            ..plan.clone()
        },
        Some(&verified)
    ));
    assert!(book.changed(stamp(2), &plan, Some(&verified)));
    assert!(!book.changed(stamp(2), &plan, Some(&verified)));
    assert_eq!(book.changes.len(), 1);
    let key = ProfileState::identify(&verified);
    book.record(sample(3, 75), setup(), Some(key)).unwrap();
    assert_eq!(book.runs[1].profile, Some(Profile::Gaming));
    book.record(
        sample(4, 75),
        setup(),
        Some(ProfileState::identify(&plan.env)),
    )
    .unwrap();
    assert_eq!(book.runs[2].profile, None);
    let raw = serde_json::to_string(&book).unwrap();
    assert!(!raw.contains(&plan.env.machine));
    book.update(Select::Remove(stamp(1))).unwrap();
    assert!(book.changes.is_empty());
}

#[test]
fn restart_preserves_pair_without_overwriting_changed_or_damaged_files() {
    use std::fs;
    let (_temp, dir) = tmp();
    let path = dir.join("benchmark-v2.json");
    let mut book = Journal::load(&dir).unwrap();
    book.record(sample(1, 73), setup(), None).unwrap();
    book.record(sample(2, 75), setup(), None).unwrap();
    book.save(&dir, &Journal::default()).unwrap();
    assert_eq!(Journal::load(&dir).unwrap(), book);
    assert!(Journal::default().save(&dir, &Journal::default()).is_err());
    assert_eq!(Journal::load(&dir).unwrap(), book);
    let invalid = Journal {
        after: book.reference,
        ..book.clone()
    };
    assert!(invalid.save(&dir, &book).is_err());
    let mut other = book.clone();
    other.runs[0].context.load = Some(101);
    assert!(other.save(&dir, &book).is_err());
    for buf in [
        vec![b' '; 131_073],
        b"{".to_vec(),
        serde_json::to_vec(&invalid).unwrap(),
        serde_json::to_vec(&other).unwrap(),
    ] {
        fs::write(&path, &buf).unwrap();
        let mut panel = Panel::default();
        panel.load(&dir);
        assert!(panel.blocked);
        assert!(panel.validate(&Job::ReadBenchmark).is_ok());
        assert!(panel.validate(&Job::Admin(AdminTask::Benchmark)).is_err());
        assert!(book.save(&dir, &book).is_err());
        assert_eq!(fs::read(&path).unwrap(), buf);
    }
}

#[cfg(unix)]
#[test]
fn linked_history_is_not_followed() {
    let (_temp, dir) = tmp();
    let other = dir.join("other.json");
    std::fs::write(&other, serde_json::to_vec(&Journal::default()).unwrap()).unwrap();
    std::os::unix::fs::symlink(other, dir.join("benchmark-v1.json")).unwrap();
    assert!(Journal::load(&dir).is_err());
    assert!(Journal::default().save(&dir, &Journal::default()).is_err());
}

fn measure(n: i64) -> ResultSet {
    ResultSet {
        winsat: Some(sample(n, 77)),
        measured: Some(Box::new(Conditions {
            context: setup(),
            settings: None,
        })),
        ..Default::default()
    }
}

#[test]
fn consultation_failure_and_old_results_never_create_a_run() {
    let (_temp, dir) = tmp();
    let mut panel = Panel::default();
    let job = Job::Admin(AdminTask::Benchmark);
    let store = |p: &mut Panel, mut result: ResultSet| {
        p.work(&job, Some(&dir)).unwrap().finish(&job, &mut result);
        p.finish(&job, &mut result);
    };
    store(&mut panel, measure(1));
    assert_eq!(panel.book.reference, Some(stamp(1)));
    let mut failed = measure(2);
    failed.error("Échec", "Essai interrompu");
    store(&mut panel, failed);
    store(&mut panel, measure(1));
    store(
        &mut panel,
        ResultSet {
            winsat: Some(sample(3, 75)),
            ..Default::default()
        },
    );
    assert!(panel.work(&Job::ReadBenchmark, Some(&dir)).is_none());
    panel.finish(&Job::ReadBenchmark, &mut measure(4));
    assert_eq!(panel.recent.as_ref().unwrap().when, stamp(4));
    assert_eq!(panel.book.runs.len(), 1);
    assert_eq!(panel.book.after, None);
    store(&mut panel, measure(5));
    assert_eq!(panel.book.after, Some(stamp(5)));
    let mut restart = Panel::default();
    restart.load(&dir);
    assert_eq!(restart.book, panel.book);
    let edit = Job::EditBenchmark(Select::Remove(stamp(5)));
    let mut out = ResultSet::default();
    restart
        .work(&edit, Some(&dir))
        .unwrap()
        .finish(&edit, &mut out);
    restart.finish(&edit, &mut out);
    assert_eq!(Journal::load(&dir).unwrap().runs.len(), 1);
    assert_eq!(restart.book.after, None);
}

#[test]
fn worker_only_receives_a_fixed_command_and_returns_scores_not_the_journal() {
    use crate::protocol;
    let request = protocol::encode(&AdminTask::Benchmark).unwrap();
    assert_eq!(protocol::decode(&request).unwrap(), AdminTask::Benchmark);
    assert!(serde_json::from_str::<AdminTask>(r#"{"Benchmark":{"path":"custom.exe"}}"#).is_err());
    let mut result = measure(1);
    result.benchmark = Some(Box::default());
    let wire = serde_json::to_vec(&result).unwrap();
    let received: ResultSet = serde_json::from_slice(&wire).unwrap();
    assert_eq!(received.winsat, result.winsat);
    assert!(received.measured.is_none() && received.benchmark.is_none());
    let formal = Job::Admin(AdminTask::Benchmark);
    assert!(formal.needs_admin() && formal.confirm() && !formal.direct() && formal.transient());
    assert!(!Job::ReadBenchmark.needs_admin() && !Job::ReadBenchmark.confirm());
}

use crate::app::{App, Message, Page};

#[test]
fn requires_confirmation_allows_navigation_and_reports_back_to_benchmark() {
    let (_temp, dir) = tmp();
    let mut app = App::with_test_archive(dir);
    let job = Job::Admin(AdminTask::Benchmark);
    app.restart = true;
    assert!(app.validate(&job).is_err());
    assert!(app.validate(&Job::ReadBenchmark).is_ok());
    app.restart = false;
    let _ = app.update(Message::Request(job.clone()));
    assert_eq!(app.confirmation, Some(job.clone()));
    let _ = app.update(Message::Cancel);
    assert!(app.idle() && app.confirmation.is_none());
    // Simulate an in-flight job; never dispatch an actual assessment.
    app.busy = Some(job.clone());
    let _ = app.update(Message::Go(Page::Monitor));
    assert_eq!(app.page, Page::Monitor);
    let _ = app.update(Message::Monitor(crate::monitor::Event::Begin));
    assert!(!app.monitor.recording());
    let _ = app.update(Message::Go(Page::Updates));
    let _ = app.update(Message::Request(Job::Search));
    let _ = app.update(Message::Close);
    assert_eq!(app.busy, Some(job.clone()));
    assert_eq!(app.operation_page(), Page::Benchmark);
    let _ = app.update(Message::Completed(std::sync::Arc::new(ResultSet::failure(
        "WinSAT", "Annulé",
    ))));
    assert_eq!(app.page, Page::Updates);
    assert!(app.idle() && app.benchmark.book.runs.is_empty());
    assert!(app.last.contains_key(&Page::Benchmark));
    assert!(app.entries.is_empty());
    assert!(app.validate(&job).is_err());
}

#[test]
fn benchmark_renders_and_exposes_only_explicit_choices() {
    let (_temp, dir) = tmp();
    let mut app = App::with_test_archive(dir);
    let target = std::env::var_os("SENTINEL_UI_TEST_DIR").map(std::path::PathBuf::from);
    let mut sim = iced_test::simulator(app.view());
    sim.click("Consulter le dernier bilan").unwrap();
    assert!(matches!(
        sim.into_messages().next(),
        Some(Message::Request(Job::ReadBenchmark))
    ));
    for state in ["Depart", "Reference", "Comparaison", "Materiel"] {
        let mut hw = setup();
        hw.cpu = Some("AMD Ryzen 7 · 16 threads".into());
        hw.memory = Some("16 384 Mio · 3 200 MHz".into());
        hw.disk = Some("SSD NVMe · 1 To".into());
        hw.graphics = Some("NVIDIA GeForce RTX".into());
        hw.drivers = Some("NVIDIA GeForce RTX : 32.0.15".into());
        if state == "Reference" {
            app.benchmark
                .book
                .record(
                    Report {
                        when: stamp(1),
                        scores: [74, 86, 84, 74, 79].map(|s| Some(Score(s))),
                    },
                    hw.clone(),
                    None,
                )
                .unwrap();
        }
        if state == "Comparaison" {
            hw.load = Some(4);
            let plan = environment().plan(Profile::Gaming).unwrap();
            let verified = after(&plan);
            hw.scheme = Some(plan.target.scheme.clone());
            assert!(app.benchmark.book.changed(stamp(3), &plan, Some(&verified)));
            app.benchmark
                .book
                .record(
                    Report {
                        when: stamp(12),
                        scores: [77, 87, 84, 77, 78].map(|s| Some(Score(s))),
                    },
                    hw,
                    Some(ProfileState::identify(&verified)),
                )
                .unwrap();
        }
        if state == "Materiel" {
            app.benchmark.book.runs[1].context.disk_key = None;
        }
        for (w, h) in [(880, 580), (1150, 775)] {
            let mut sim = iced_test::Simulator::with_size(
                iced::Settings::default(),
                iced::Size::new(w as f32, h as f32),
                app.view(),
            );
            let trigger = if state == "Depart" {
                "Mesurer A"
            } else {
                "Mesurer B"
            };
            let button = sim.find(trigger).unwrap();
            let visible = button.visible_bounds().unwrap();
            assert!(
                visible.width + 0.1 >= button.bounds().width
                    && visible.height + 0.1 >= button.bounds().height
            );
            for (dark, suffix) in [(false, ""), (true, "-dark")] {
                let png = sim.snapshot(&crate::ui::palette::theme(dark)).unwrap();
                if let Some(dir) = &target {
                    assert!(
                        png.matches_image(dir.join(format!("Benchmark-{state}-{w}{suffix}")))
                            .unwrap(),
                        "Rendu différent : {state} {w} {suffix}"
                    );
                }
            }
            if state == "Comparaison" {
                assert!(sim.find("+0,3 pt").is_ok());
                assert!(sim.find("−0,1 pt").is_ok());
                assert!(sim.find("0,0 pt").is_ok());
            }
            if state == "Materiel" {
                assert!(sim.find("Écart masqué").is_ok());
                assert!(sim.find("+0,3 pt").is_err());
            }
            sim.click(trigger).unwrap();
            assert!(matches!(
                sim.into_messages().next(),
                Some(Message::Request(Job::Admin(AdminTask::Benchmark)))
            ));
        }
    }
    let job = Job::EditBenchmark(Select::Remove(stamp(1)));
    let _ = app.update(Message::Request(job.clone()));
    assert_eq!(app.confirmation, Some(job));
    let _ = app.update(Message::Cancel);
    assert_eq!(app.benchmark.book.runs.len(), 2);
}
