use super::{App, Job, Message, Mock, Page, Profile, ResultSet, apply_to, environment, profiles};
use crate::profiles::session::{Game, Request, run};

fn game() -> Game {
    Game {
        name: "Orbite.exe".into(),
        pid: 44,
        created: 77,
    }
}
fn request() -> Request {
    Request::new(game(), environment().session_plan(Profile::Gaming).unwrap())
}

#[test]
fn game_exit_and_early_stop_restore_the_initial_account() {
    for profile in [Profile::Gaming, Profile::Competitive, Profile::Recording] {
        let mut pc = Mock::default();
        let initial = pc.state.clone();
        let plan = initial.session_plan(profile).unwrap();
        assert_eq!(plan.target.scheme, initial.current.scheme);
        assert!(plan.temporary);
        let req = Request::new(game(), plan);
        let mut checks = vec![];
        let (after, warn) = run(
            &mut pc,
            &req,
            |wait| {
                checks.push(wait);
                Ok(wait == 0)
            },
            &|_| {},
        )
        .unwrap();
        assert_eq!(after, initial);
        assert_eq!(pc.state, initial);
        assert_eq!(checks, [0, 0, 500]);
        assert!(!warn && pc.writes > 0);
        let stop = req.stop.clone();
        run(
            &mut pc,
            &req,
            |ms| {
                assert_eq!(ms, 0);
                Ok(true)
            },
            &|_| stop.request(),
        )
        .unwrap();
        assert_eq!(pc.state, initial);
    }
}

#[test]
fn no_session_on_stale_preview_saved_profile_stopped_target_or_changed_plan() {
    let mut pc = Mock::default();
    let mut req = request();
    assert!(run(&mut pc, &req, |_| Ok(false), &|_| {}).is_err());
    req.plan.target.scheme = profiles::PERFORMANCE.into();
    assert!(run(&mut pc, &req, |_| Ok(true), &|_| {}).is_err());
    let req = request();
    req.stop.request();
    assert!(run(&mut pc, &req, |_| Ok(true), &|_| {}).is_err());
    assert_eq!(pc.writes, 0);
    assert!(pc.state.session_plan(Profile::Balanced).is_err());
    assert!(profiles::apply(&mut pc, &request().plan).is_err());
    apply_to(&mut pc, Profile::Recording).unwrap();
    let active = pc.state.clone();
    assert!(active.session_plan(Profile::Gaming).is_err());
    assert!(run(&mut pc, &request(), |_| Ok(true), &|_| {}).is_err());
    assert_eq!(pc.state, active);
    let json = serde_json::to_string(&active.backup.unwrap()).unwrap();
    assert!(!json.contains("temporary"));
}

#[test]
fn loss_of_observation_and_apply_failure_do_not_leave_a_profile_active() {
    let mut pc = Mock::default();
    let req = request();
    let (_, warning) = run(
        &mut pc,
        &req,
        |ms| {
            if ms == 0 {
                Ok(true)
            } else {
                Err("Perdu".into())
            }
        },
        &|_| {},
    )
    .unwrap();
    assert!(warning);
    assert_eq!(pc.state, environment());
    pc.fail_write = Some(2);
    assert!(run(&mut pc, &req, |ms| Ok(ms == 0), &|_| {}).is_err());
    assert_eq!(pc.state, environment());
    let mut pc = Mock {
        fail_backup: true,
        ..Default::default()
    };
    assert!(run(&mut pc, &req, |ms| Ok(ms == 0), &|_| {}).is_err());
    assert_eq!(pc.writes, 0);
}

fn interrupted(pending: bool) -> Mock {
    let mut pc = Mock::default();
    let plan = request().plan;
    let original = pc.state.current.clone();
    pc.state.backup = Some(profiles::Backup {
        temporary: true,
        machine: pc.state.machine.clone(),
        original: original.clone(),
        applied: if pending {
            original
        } else {
            plan.target.clone()
        },
        pending: pending.then(|| plan.target.clone()),
    });
    pc.state.current = plan.target;
    pc
}

#[test]
fn recover_only_our_changes_even_after_two_interruptions() {
    for pending in [false, true] {
        let mut pc = interrupted(pending);
        let saved = pc.state.backup.clone();
        let data = serde_json::to_string(&saved).unwrap();
        assert!(!data.contains("Orbite"));
        assert_eq!(
            profiles::decode_backup(&data, &[None; 6]).unwrap(),
            saved.clone().unwrap()
        );
        assert!(pc.state.plan(Profile::Lightweight).is_err());
        pc.state.current.flags[3] = Some(0); // Untouched during the game.
        pc.state.current.flags[2] = Some(7); // Changed during the game.
        pc.state.current.scheme = profiles::SAVER.into();
        let restore = pc.state.plan(Profile::Restore).unwrap();
        assert!(restore.note.is_some());
        pc.fail_write = Some(1);
        assert!(profiles::apply(&mut pc, &restore).is_err());
        assert_eq!(pc.state.backup, saved);
        assert_eq!(pc.state.current.flags[0], None);
        apply_to(&mut pc, Profile::Restore).unwrap();
        assert_eq!(
            pc.state.current.flags,
            [None, Some(1), Some(7), Some(0), Some(1), None]
        );
        assert_eq!(pc.state.current.scheme, profiles::SAVER);
        assert_eq!(pc.state.backup, None);
    }
}

#[test]
fn preview_requires_selection_confirmation_and_exact_instance() {
    let mut app = App::default();
    app.environment = Some(environment());
    app.page = Page::Profiles;
    app.admin = Some(true);
    let _ = app.update(Message::ToggleSession);
    app.games.push(game());
    let job = Job::Play(Box::new(request()));
    assert!(job.confirm() && !job.direct() && !job.needs_admin());
    assert!(!crate::store::job(&job));
    assert!(!crate::store::permits(&Message::Request(job.clone())));
    let _ = app.update(Message::Request(job.clone()));
    assert!(app.confirmation.is_none());
    let _ = app.update(Message::SelectGame(game()));
    let _ = app.update(Message::Request(job.clone()));
    assert_eq!(app.confirmation, Some(job.clone()));
    app.games[0].created += 1;
    let _ = app.update(Message::Confirm);
    assert!(app.idle() && app.confirmation.is_none());
    app.games[0] = game();
    let _ = app.update(Message::Request(job));
    let _ = app.update(Message::Cancel);
    assert!(app.idle() && app.confirmation.is_none());
}

#[test]
fn navigation_reduction_and_close_do_not_abandon_an_active_profile() {
    for msg in [Message::Close, Message::StopGame] {
        let req = request();
        let mut app = App::default();
        app.page = Page::Profiles;
        app.origin = Some(Page::Profiles);
        app.busy = Some(Job::Play(Box::new(req.clone())));
        let _ = app.update(Message::Go(Page::Monitor));
        let _ = app.update(Message::Minimize);
        assert_eq!(app.page, Page::Monitor);
        assert!(!req.stop.requested());
        let _ = app.update(msg);
        assert!(req.stop.requested() && app.busy.is_some());
        let _ = app.update(Message::Completed(
            ResultSet::failure("Session", "Interrompue").into(),
        ));
        assert!(app.resume_profile && app.idle());
    }
}

#[test]
fn session_toggle_never_reuses_a_different_plan_or_window() {
    let mut app = App::default();
    app.page = Page::Profiles;
    app.environment = Some(environment());
    let permanent = Job::Apply(Box::new(environment().plan(Profile::Gaming).unwrap()));
    let mut sim = iced_test::simulator(app.view());
    sim.click("Pour une seule partie").unwrap();
    for msg in sim.into_messages().collect::<Vec<_>>() {
        let _ = app.update(msg);
    }
    assert!(app.session_mode);
    let mut sim = iced_test::simulator(app.view());
    assert!(sim.find("Appliquer ce profil").is_err());
    sim.find("Lister les fenêtres ouvertes").unwrap();
    drop(sim);
    let _ = app.update(Message::Request(permanent));
    assert!(app.idle() && app.confirmation.is_none());
    app.games.push(game());
    let _ = app.update(Message::SelectGame(game()));
    let _ = app.update(Message::SetProfile(Profile::Recording));
    let _ = app.update(Message::Request(Job::Play(Box::new(request()))));
    assert!(app.idle() && app.confirmation.is_none());
    let _ = app.update(Message::ToggleSession);
    assert!(app.selected_game.is_none() && app.games.is_empty());
    let _ = app.update(Message::Request(Job::Play(Box::new(request()))));
    assert!(app.idle() && app.confirmation.is_none());
}

#[test]
fn game_closing_while_the_journal_is_saved_aborts_without_changing_flags() {
    let mut pc = Mock::default();
    let mut calls = 0;
    let result = run(
        &mut pc,
        &request(),
        |ms| {
            assert_eq!(ms, 0);
            calls += 1;
            Ok(calls == 1)
        },
        &|_| {},
    );
    assert!(result.is_err());
    assert_eq!(calls, 2);
    assert_eq!(pc.writes, 0);
    assert_eq!(pc.state, environment());
}

#[test]
fn session_views_distinguish_temporary_and_permanent_changes() {
    let mut app = App::default();
    app.page = Page::Profiles;
    app.environment = Some(environment());
    let _ = app.update(Message::ToggleSession);
    app.games.push(game());
    app.selected_game = Some(game());
    let directory = std::env::var_os("SENTINEL_UI_TEST_DIR").map(std::path::PathBuf::from);
    for (state, expected) in [
        ("pick", "Préparer cette session"),
        ("confirm", "Profil temporaire · compte entier"),
        ("active", "Terminer et restaurer"),
        ("restore", "Restaurer les réglages"),
    ] {
        match state {
            "confirm" => {
                let _ = app.update(Message::Request(Job::Play(Box::new(request()))));
            }
            "active" => {
                app.busy = app.confirmation.take();
            }
            "restore" => {
                let result = ResultSet {
                    environment: Some(interrupted(false).state),
                    ..Default::default()
                };
                let _ = app.update(Message::Completed(result.into()));
                assert!(app.resume_profile);
                assert_eq!(app.selected_profile(), Profile::Restore);
            }
            _ => {}
        }
        for width in [880, 1150] {
            let mut sim = iced_test::Simulator::with_size(
                iced::Settings::default(),
                iced::Size::new(width as f32, 775.),
                app.view(),
            );
            sim.find(expected).unwrap();
            if let Some(dir) = &directory {
                for dark in [false, true] {
                    let shot = sim.snapshot(&crate::ui::palette::theme(dark)).unwrap();
                    assert!(
                        shot.matches_image(dir.join(format!("session-{state}-{width}-{dark}")))
                            .unwrap()
                    );
                }
            }
        }
    }
}
