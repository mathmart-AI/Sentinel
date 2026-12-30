use super::*;
use std::fs;

fn take(book: &mut Journal, n: i64, value: u8, env: &Environment) {
    book.record(
        sample(n, value),
        Context {
            scheme: Some(env.current.scheme.clone()),
            ..setup()
        },
        Some(ProfileState::identify(env)),
    )
    .unwrap()
}

fn series_fixture() -> (Journal, Environment, Plan) {
    let mut book = Journal::default();
    let base = environment();
    take(&mut book, 1, 74, &base);
    take(&mut book, 2, 75, &base);
    let game = base.plan(Profile::Gaming).unwrap();
    let live = after(&game);
    assert!(book.changed(stamp(3), &game, Some(&live)));
    take(&mut book, 4, 78, &live);
    take(&mut book, 5, 79, &live);
    take(&mut book, 6, 95, &live);
    (book, base, live.plan(Profile::Restore).unwrap())
}

#[test]
fn paired_odd_and_even_series_keep_precision_and_do_not_average_outliers() {
    let (mut book, _, _) = series_fixture();
    let analyse = |b: &Journal| {
        Analysis::from_rows(&b.runs.iter().collect::<Vec<_>>())
            .0
            .len()
    };
    assert_eq!(analyse(&book), 2);
    let x = Analysis::from_rows(&book.runs.iter().collect::<Vec<_>>());
    assert_eq!(
        x.0[0].metrics[0].as_ref().unwrap().summary(),
        "7,45  ·  7,4 – 7,5"
    );
    assert_eq!(
        x.0[1].metrics[0].as_ref().unwrap().summary(),
        "7,9  ·  7,8 – 9,5"
    );
    assert_eq!(x.comparison(1, 0).unwrap(), "+0,45 pt · plages distinctes");
    book.runs[3].report.scores[0] = None;
    let x = Analysis::from_rows(&book.runs.iter().collect::<Vec<_>>());
    assert_eq!(x.comparison(1, 0).unwrap_err(), "Valeur absente");
    assert!(x.comparison(1, 1).is_ok())
}
#[test]
fn compare_every_pair_and_check_only_the_affected_components() {
    let (mut b, _, _) = series_fixture();
    b.runs[2].context.load = Some(12);
    b.runs[3].context.load = Some(1);
    b.runs[4].context.load = Some(24);
    let x = Analysis::from_rows(&b.runs.iter().collect::<Vec<_>>());
    assert!(x.0[1].metrics[1].is_err());
    for r in b.runs.iter_mut().skip(2) {
        r.context.load = Some(8);
        r.context.disk_key = Some([2; 32]);
    }
    let x = Analysis::from_rows(&b.runs.iter().collect::<Vec<_>>());
    assert!(x.0[1].metrics[3].is_ok());
    assert!(x.comparison(1, 0).is_err());
    assert!(x.comparison(1, 3).is_err());
    assert!(x.comparison(1, 1).is_ok());
    b.runs[3].settings = None;
    assert!(
        Analysis::from_rows(&b.runs.iter().collect::<Vec<_>>())
            .comparison(1, 1)
            .is_err()
    );
    b.runs.truncate(1);
    assert!(Analysis::from_rows(&[&b.runs[0]]).0[0].metrics[0].is_err());
}

#[test]
fn verified_c_keeps_a_and_b_after_relaunch_and_rejects_changed_settings() {
    let (mut b, base, restore) = series_fixture();
    let (_temp, dir) = tmp();
    assert!(b.restoration(stamp(7), &restore, Some(&base), true));
    assert!(b.awaiting_c());
    b.save(&dir, &Journal::default()).unwrap();
    let mut live = Journal::load(&dir).unwrap();
    assert_eq!(live, b);
    assert!(
        live.record(
            sample(8, 77),
            setup(),
            Some(ProfileState::identify(&restore.env))
        )
        .is_err()
    );
    assert!(
        live.record(sample(7, 77), setup(), Some(ProfileState::identify(&base)))
            .is_err()
    );
    assert_eq!(live, b);
    take(&mut live, 9, 74, &base);
    assert_eq!(
        (live.reference, live.after, live.return_id()),
        (Some(stamp(1)), Some(stamp(6)), Some(stamp(9)))
    );
    assert_eq!(live.runs.last().unwrap().profile, Some(Profile::Restore));
    live.save(&dir, &b).unwrap();
    assert_eq!(live, Journal::load(&dir).unwrap());
    let mut invalid = live.clone();
    invalid.recovery.as_mut().unwrap().third = Some(stamp(6));
    assert!(invalid.save(&dir, &live).is_err());
    for n in [1, 6, 9] {
        let mut deleted = live.clone();
        deleted.update(Select::Remove(stamp(n))).unwrap();
        assert!(deleted.recovery.is_none())
    }
}

#[test]
fn preflight_rechecks_the_journal_and_live_restore_before_any_load() {
    let (mut book, base, restore) = series_fixture();
    let (_temp, dir) = tmp();
    let job = Job::Admin(AdminTask::Benchmark);
    let conditions = |settings| Conditions {
        context: setup(),
        settings,
    };
    let baseline = conditions(Some(ProfileState::identify(&base)));
    let mut panel = Panel::default();
    let first = panel.work(&job, Some(&dir)).unwrap();
    // Profiling is optional for A and B, never for confirming a return to A.
    assert!(first.preflight(stamp(1), &conditions(None)).is_ok());
    assert!(book.restoration(stamp(7), &restore, Some(&base), true));
    book.save(&dir, &Journal::default()).unwrap();
    assert!(first.preflight(stamp(8), &baseline).is_err());
    panel.load(&dir);
    let check = panel.work(&job, Some(&dir)).unwrap();
    assert!(check.preflight(stamp(8), &baseline).is_ok());
    assert!(check.preflight(stamp(7), &baseline).is_err());
    assert!(check.preflight(stamp(8), &conditions(None)).is_err());
    let mut wrong = base.clone();
    wrong.current = restore.env.current.clone();
    let mut pending = restore.env.clone();
    pending.current = base.current.clone();
    for other in [wrong, pending, restore.env] {
        let changed = conditions(Some(ProfileState::identify(&other)));
        assert!(
            check
                .preflight(stamp(9), &changed)
                .unwrap_err()
                .contains("Ignorer C")
        );
    }
    assert_eq!(Journal::load(&dir).unwrap(), book);
    let mut newer = book.clone();
    newer.update(Select::SkipReturn(stamp(6))).unwrap();
    newer.save(&dir, &book).unwrap();
    assert!(check.preflight(stamp(9), &baseline).is_err());
    panel.load(&dir);
    let retry = panel.work(&job, Some(&dir)).unwrap();
    assert!(retry.preflight(stamp(9), &conditions(None)).is_ok());
    fs::write(dir.join("benchmark-v2.json"), b"{").unwrap();
    assert!(retry.preflight(stamp(9), &baseline).is_err());
}

#[test]
fn failed_partial_different_and_legacy_restores_do_not_offer_c() {
    let (b, base, restore) = series_fixture();
    let mut partial = restore.env.clone();
    partial.current.flags[0] = restore.target.flags[0];
    for (observed, success, state) in [
        (None, false, ReturnState::Failed),
        (Some(&partial), false, ReturnState::Partial),
        (Some(&restore.env), true, ReturnState::Failed),
    ] {
        let mut book = b.clone();
        assert!(book.restoration(stamp(7), &restore, observed, success));
        assert_eq!(book.recovery.as_ref().unwrap().state, state);
        assert!(!book.awaiting_c());
        assert_eq!(book.changes, b.changes);
    }
    for (settings, expected) in [
        (Some([4; 32]), ReturnState::Different),
        (None, ReturnState::Unknown),
    ] {
        let mut book = b.clone();
        book.runs[0].settings = settings;
        assert!(book.restoration(stamp(7), &restore, Some(&base), true));
        assert_eq!(book.recovery.as_ref().unwrap().state, expected);
        assert!(!book.awaiting_c())
    }
}

#[test]
fn skip_c_explicitly_for_this_pair_only() {
    let (mut b, base, restore) = series_fixture();
    assert!(b.update(Select::SkipReturn(stamp(6))).is_err());
    assert!(b.restoration(stamp(7), &restore, Some(&base), true));
    assert!(b.update(Select::SkipReturn(stamp(5))).is_err());
    assert!(b.awaiting_c());
    b.update(Select::SkipReturn(stamp(6))).unwrap();
    assert!(!b.awaiting_c());
    assert_eq!((b.reference, b.after), (Some(stamp(1)), Some(stamp(6))));
    take(&mut b, 9, 75, &base);
    assert_eq!(b.after, Some(stamp(9)));
    assert!(b.find(Some(stamp(6))).is_some());
    assert_eq!(b.return_id(), None);
}
#[test]
fn archived_65_pair_survives_upgrade_relaunch_and_csv_export() {
    // Synthetic only: written by Journal::save in v6.5.0, not the current serializer.
    let bytes = include_bytes!("fixtures/benchmark-v1.json");
    let (_temp, dir) = tmp();
    let legacy = dir.join("benchmark-v1.json");
    fs::write(&legacy, bytes).unwrap();
    let old = Journal::load(&dir).unwrap();
    assert_eq!((old.reference, old.after), (Some(stamp(1)), Some(stamp(3))));
    assert_eq!(old.changes.len(), 1);
    assert_eq!(old.runs[1].profile, Some(Profile::Gaming));
    assert!(old.runs.iter().all(|r| r.settings.is_none()));
    assert!(!dir.join("benchmark-v2.json").exists());

    let mut upgraded = old.clone();
    let game = environment().plan(Profile::Gaming).unwrap();
    let running = after(&game);
    take(&mut upgraded, 4, 79, &running);
    upgraded.save(&dir, &old).unwrap();
    let live = Journal::load(&dir).unwrap();
    assert_eq!(live, upgraded);
    assert_eq!(&live.runs[..2], old.runs.as_slice());
    assert_eq!(live.reference, old.reference);
    assert_eq!(live.after, Some(stamp(4)));
    assert_eq!(live.changes, old.changes);
    let mut selection = series::Selection::default();
    for action in [
        Event::View(Choice::Groups),
        Event::Select(stamp(1), true),
        Event::Select(stamp(3), true),
        Event::Preview,
    ] {
        selection.update(action, &live, &dir).unwrap();
    }
    let preview = &selection.preview.as_ref().unwrap().text;
    assert!(preview.contains("7,4") && preview.contains("7,8") && !preview.contains("7,9"));
    let expected = format!("\u{feff}{preview}");
    let csv = selection.update(Event::Save, &live, &dir).unwrap().unwrap();
    assert_eq!(fs::read_to_string(csv).unwrap(), expected);
    assert_eq!(fs::read(legacy).unwrap(), bytes);
}

#[test]
fn full_history_retains_the_verified_pair_when_recording_c() {
    let (mut book, base, restore) = series_fixture();
    for n in 7..=MAX_RUNS as i64 + 1 {
        take(&mut book, n, 78, &restore.env);
    }
    assert_eq!(book.runs.len(), MAX_RUNS);
    let last = MAX_RUNS as i64 + 1;
    assert!(book.restoration(stamp(last + 1), &restore, Some(&base), true));
    assert!(book.awaiting_c());
    take(&mut book, last + 2, 74, &base);
    let (_temp, dir) = tmp();
    book.save(&dir, &Journal::default()).unwrap();
    let live = Journal::load(&dir).unwrap();
    assert_eq!(live.runs.len(), MAX_RUNS);
    assert_eq!(live.reference, Some(stamp(1)));
    assert_eq!(live.after, Some(stamp(last)));
    assert_eq!(live.return_id(), Some(stamp(last + 2)));
    assert!(live.find(Some(stamp(2))).is_none());
}

#[test]
fn migration_accepts_original_65_records_without_guessing_settings() {
    let (mut b, _, _) = series_fixture();
    let (_temp, dir) = tmp();
    let mut json = serde_json::to_value(&b).unwrap();
    for row in json["runs"].as_array_mut().unwrap() {
        row.as_object_mut().unwrap().remove("settings");
    }
    let path = dir.join("benchmark-v1.json");
    let bytes = serde_json::to_vec(&json).unwrap();
    fs::write(&path, &bytes).unwrap();
    for row in &mut b.runs {
        row.settings = None;
    }
    let load = Journal::load(&dir).unwrap();
    assert_eq!(load, b);
    assert_eq!(fs::read(&path).unwrap(), bytes);
    assert!(
        Analysis::from_rows(&load.runs.iter().collect::<Vec<_>>())
            .comparison(1, 1)
            .is_err()
    );
    take(&mut b, 7, 78, &environment());
    b.save(&dir, &load).unwrap();
    assert_eq!(Journal::load(&dir).unwrap(), b);
    assert_eq!(fs::read(path).unwrap(), bytes);
    let active = dir.join("benchmark-v2.json");
    fs::write(&active, b"{").unwrap();
    assert!(Journal::load(&dir).is_err());
    assert!(b.save(&dir, &load).is_err());
    assert_eq!(fs::read(active).unwrap(), b"{");
}

#[test]
fn csv_is_opt_in_matches_exact_preview_and_never_clobbers() {
    let (mut b, _, _) = series_fixture();
    let (_temp, dir) = tmp();
    b.runs[0].context.cpu = Some("=PRIVATE()".into());
    b.runs[0].context.scheme = Some("C:\\Users\\ADMIN_NAME".into());
    b.save(&dir, &Journal::default()).unwrap();
    let mut s = series::Selection::default();
    s.update(Event::View(Choice::Groups), &b, &dir).unwrap();
    assert!(s.update(Event::Preview, &b, &dir).is_err());
    for i in [1, 4] {
        s.update(Event::Select(stamp(i), true), &b, &dir).unwrap();
    }
    assert!(s.update(Event::Save, &b, &dir).is_err());
    s.update(Event::Preview, &b, &dir).unwrap();
    let csv = s.preview.clone().unwrap();
    assert_eq!(csv.text.lines().count(), 3);
    for hidden in [
        "PRIVATE",
        "ADMIN_NAME",
        "fixture",
        "9,5",
        "\\",
        "settings",
        "disk_key",
    ] {
        assert!(!csv.text.contains(hidden))
    }
    assert!(csv.text.contains("7,4") && csv.text.contains("7,8"));
    assert!(s.update(Event::Clear, &b, &dir).is_err());
    let target = dir.join(&csv.name);
    assert!(!target.exists());
    fs::write(&target, "existant").unwrap();
    assert!(s.update(Event::Save, &b, &dir).is_err());
    assert_eq!(fs::read_to_string(target).unwrap(), "existant");
    s.update(Event::Cancel, &b, &dir).unwrap();
    s.update(Event::Preview, &b, &dir).unwrap();
    let path = s.update(Event::Save, &b, &dir).unwrap().unwrap();
    assert_eq!(
        fs::read_to_string(path).unwrap(),
        format!("\u{feff}{}", csv.text)
    );
    assert!(s.preview.is_none());
    s.update(Event::Preview, &b, &dir).unwrap();
    let mut newer = b.clone();
    newer.update(Select::Remove(stamp(1))).unwrap();
    newer.save(&dir, &b).unwrap();
    assert!(s.update(Event::Save, &b, &dir).is_err());
    assert!(s.preview.is_none());
}

#[test]
fn series_controls_are_visible_and_selection_does_not_jump() {
    let (_temp, dir) = tmp();
    let mut app = App::with_test_archive(dir.clone());
    let (mut book, base, restore) = series_fixture();
    book.restoration(stamp(7), &restore, Some(&base), true);
    app.benchmark.book = book;
    let target = std::env::var_os("SENTINEL_UI_TEST_DIR").map(std::path::PathBuf::from);
    for (state, trigger) in [
        ("Retour", "Mesurer C"),
        ("Selection", "Comparer"),
        ("Groupes", "Modifier le choix"),
        ("Apercu", "Enregistrer le CSV"),
    ] {
        match state {
            "Selection" => {
                let mut sim = iced_test::simulator(app.view());
                sim.click("Séries et CSV").unwrap();
                let m = sim.into_messages().next().unwrap();
                let _ = app.update(m);
                for n in [1, 2, 4, 5, 6] {
                    let _ = app.update(Message::Series(Event::Select(stamp(n), true)));
                    assert!(!app.benchmark.selection.summary);
                }
            }
            "Groupes" => {
                let _ = app.update(Message::Series(Event::Summarize(true)));
            }
            "Apercu" => {
                let _ = app.update(Message::Series(Event::Preview));
                // The real export name contains the current UTC timestamp.
                // Freeze just that label when comparing synthetic views.
                let csv = app.benchmark.selection.preview.as_mut().unwrap();
                assert!(
                    csv.filename().starts_with("benchmark-") && csv.filename().ends_with(".csv")
                );
                csv.name = "benchmark-20270115081000000000000.csv".into();
            }
            _ => {}
        }
        for (w, h) in [(880, 580), (1150, 775)] {
            let mut sim = iced_test::Simulator::with_size(
                iced::Settings::default(),
                iced::Size::new(w as f32, h as f32),
                app.view(),
            );
            let button = sim.find(trigger).unwrap();
            let visible = button.visible_bounds().unwrap();
            assert!(
                visible.width + 0.1 >= button.bounds().width
                    && visible.height + 0.1 >= button.bounds().height
            );
            if state == "Groupes" {
                assert!(sim.find("+0,45 pt · plages distinctes").is_ok());
            }
            if let Some(dir) = &target {
                for (dark, suffix) in [(true, "-dark"), (false, "")] {
                    assert!(
                        sim.snapshot(&crate::ui::palette::theme(dark))
                            .unwrap()
                            .matches_image(dir.join(format!("Series-{state}-{w}{suffix}")))
                            .unwrap(),
                        "Rendu différent : {state} {w} {suffix}"
                    );
                }
            }
        }
    }
    let _ = app.update(Message::Go(Page::Monitor));
    assert!(app.benchmark.selection.preview.is_none());
    assert!(
        !std::fs::read_dir(dir).unwrap().any(|f| f
            .unwrap()
            .path()
            .extension()
            .is_some_and(|x| x == "csv"))
    );
}
