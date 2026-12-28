use super::*;

#[test]
fn settings_and_deferred_release_round_trip_safely() {
    for flags in 0..8 {
        for threshold in Threshold::ALL {
            let s = Settings {
                periodic: flags & 1 != 0,
                space: flags & 2 != 0,
                tray: flags & 4 != 0,
                threshold,
            };
            assert_eq!(Settings::decode(s.encode()), Some(s));
            assert_eq!(Settings::decode(s.encode() | 8), None);
        }
    }
    assert!(Settings::default().periodic);
    assert!(!Settings::default().space && !Settings::default().tray);
    assert!(Settings::decode(u32::MAX).is_none());
    let later = Later::new("6.4.0", 10_000);
    assert_eq!(
        Later::decode(&later.encode(), 10_001).as_ref(),
        Some(&later)
    );
    assert!(!later.covers("6.4.1", 10_000));
    assert!(!later.covers("6.4.0", 10_000 + 86_400));
    for raw in [
        "6.4.0:1",
        "x:86400",
        "6.4.0:99999999999",
        "06.4.0:86400",
        "6.4.0:0:1",
    ] {
        assert!(Later::decode(raw, 10_000).is_none());
    }
}

fn scan(free: u64, total: u64) -> Snapshot {
    Snapshot {
        readings: vec![Reading {
            letter: 'C',
            free,
            total,
        }],
        unavailable: 0,
    }
}

#[test]
fn one_threshold_crossing_needs_recovery_even_across_incomplete_readings() {
    let now = Instant::now();
    let mut space = Space::default();
    let threshold = Threshold::Ten;
    let step = |space: &mut Space, scan| {
        let id = space.start(now, true).unwrap();
        space.received(id, scan, threshold, now)
    };
    assert!(step(&mut space, scan(100, 1000)).is_empty());
    assert_eq!(step(&mut space, scan(99, 1000)), ['C']);
    assert_eq!(space.alerts(threshold).count(), 1);
    space.dismiss('C');
    for invalid in [scan(0, 0), scan(101, 100)] {
        assert!(step(&mut space, invalid).is_empty());
        assert_eq!(space.last.as_ref().unwrap().unavailable, 1);
    }
    for free in [100, 115, 98, 0, 119] {
        assert!(step(&mut space, scan(free, 1000)).is_empty());
        assert_eq!(space.alerts(threshold).count(), 0);
    }
    assert!(step(&mut space, scan(120, 1000)).is_empty());
    assert_eq!(step(&mut space, scan(0, 1000)), ['C']);
    assert_eq!(space.alerts(threshold).next().unwrap().free, 0);
    assert!(step(&mut space, scan(u64::MAX, u64::MAX)).is_empty());
}

#[test]
fn old_measurement_cannot_reactivate_a_disabled_watch() {
    let now = Instant::now();
    let mut space = Space::default();
    let first = space.start(now, false).unwrap();
    assert!(space.start(now, true).is_none());
    space.reset();
    assert!(space.start(now, true).is_none());
    space.received(first, scan(0, 100), Threshold::Five, now);
    assert!(space.last.is_none());
    let second = space.start(now, false).unwrap();
    space.received(first, scan(0, 100), Threshold::Five, now);
    assert!(space.busy());
    space.received(second, scan(20, 100), Threshold::Five, now);
    assert!(space.start(now + Duration::from_secs(899), false).is_none());
    assert!(space.start(now + SPACE_INTERVAL, false).is_some());
}

#[test]
fn periodic_backoff_is_bounded_and_no_deadline_runs_two_probes() {
    let mut schedule = Schedule::default();
    let now = Instant::now();
    for minutes in [15, 30, 60, 120, 240, 360, 360, 360] {
        schedule.checked(now, false);
        assert!(schedule.due(now + Duration::from_secs(minutes * 60)));
        assert!(!schedule.due(now + Duration::from_secs(minutes * 60 - 1)));
    }
    schedule.checked(now, true);
    assert!(!schedule.due(now + RELEASE_INTERVAL - Duration::from_secs(1)));
    schedule.probing = Some(Probe::Periodic);
    assert!(!schedule.due(now + RELEASE_INTERVAL * 2));
    schedule.probing = None;
    assert!(schedule.due(now + RELEASE_INTERVAL));
    schedule.checked(now, false);
    assert_eq!(schedule.failures, 1);
}

use crate::{
    app::{App, Message, Page},
    model::Job,
    release::{Release, Startup},
};

fn release(v: &str) -> Release {
    Release {
        version: v.into(),
        asset_id: 21,
        bytes: 1_200_000,
        sha256: "01".repeat(32),
    }
}

#[test]
fn periodic_check_respects_later_new_version_manual_search_and_offline() {
    let mut app = App::default();
    let now = Instant::now() + RELEASE_INTERVAL;
    assert!(app.periodic_due(now));
    app.busy = Some(Job::Search);
    assert!(!app.periodic_due(now));
    app.busy = None;
    app.confirmation = Some(Job::Overview);
    assert!(!app.periodic_due(now));
    app.confirmation = None;
    app.page = Page::Profiles;
    app.watch.settings.periodic = false;
    assert!(!app.periodic_due(now));
    app.watch.settings.periodic = true;
    let v = release("6.4.0");
    let later = release("6.4.1");
    app.startup = Startup::Checking;
    let _ = app.update(Message::StartupChecked(Ok(Some(v.clone()))));
    assert_eq!(app.startup_offer(), Some(&v));
    let _ = app.update(Message::RemindLater);
    app.startup = Startup::Checking;
    let _ = app.update(Message::StartupChecked(Ok(Some(v.clone()))));
    assert!(app.startup_offer().is_none());
    assert_eq!(app.release.as_ref(), Some(&v));
    app.startup = Startup::Checking;
    let _ = app.update(Message::StartupChecked(Err("hors ligne".into())));
    assert_eq!(app.release.as_ref(), Some(&v));
    app.startup = Startup::Checking;
    let _ = app.update(Message::StartupChecked(Ok(Some(later.clone()))));
    assert_eq!(app.startup_offer(), Some(&later));
    assert_eq!(app.page, Page::Profiles);
    assert!(app.idle() && app.entries.is_empty() && app.confirmation.is_none());
    app.startup = Startup::Checking;
    app.supersede_startup(&Job::CheckRelease);
    let _ = app.update(Message::StartupChecked(Ok(None)));
    assert_eq!(app.release.as_ref(), Some(&later));
    app.startup = Startup::Checking;
    let _ = app.update(Message::StartupChecked(Ok(None)));
    assert!(app.release.is_none());
}

#[test]
fn disabling_periodic_probes_ignores_only_late_background_results() {
    let mut app = App::default();
    app.page = Page::Profiles;
    let _ = app.update(Message::Watch(Event::TogglePanel));
    app.watch.schedule.probing = Some(Probe::Opening);
    app.startup = Startup::Checking;
    let _ = app.update(Message::Watch(Event::Periodic(false)));
    let v = release("6.4.0");
    let _ = app.update(Message::StartupChecked(Ok(Some(v.clone()))));
    assert_eq!(app.startup_offer(), Some(&v));
    let _ = app.update(Message::Watch(Event::Periodic(true)));
    app.startup = Startup::Refreshing;
    app.watch.schedule.probing = Some(Probe::Periodic);
    assert_eq!(app.startup_offer(), Some(&v));
    let _ = app.update(Message::StartupChecked(Err("hors ligne".into())));
    assert_eq!(app.startup_offer(), Some(&v));
    app.startup = Startup::Refreshing;
    app.watch.schedule.probing = Some(Probe::Periodic);
    let _ = app.update(Message::Watch(Event::Periodic(false)));
    let _ = app.update(Message::Watch(Event::Periodic(true)));
    assert!(!app.periodic_due(Instant::now() + RELEASE_INTERVAL * 2));
    let _ = app.update(Message::StartupChecked(Ok(None)));
    assert_eq!(app.startup_offer(), Some(&v));
    assert!(app.periodic_due(Instant::now() + RELEASE_INTERVAL * 2));
    app.startup = Startup::Refreshing;
    let _ = app.update(Message::RemindLater);
    let _ = app.update(Message::StartupChecked(Ok(Some(v.clone()))));
    assert!(app.startup_offer().is_none());
    assert_eq!(app.release, Some(v));
}

#[test]
fn shortcuts_keep_the_job_origin_and_protect_open_confirmations() {
    let mut app = App::default();
    let open = |app: &mut App, id, action| {
        let _ = app.update(Message::Watch(Event::Shortcut(id, action)));
    };
    open(&mut app, 0, Shortcut::Monitor);
    assert_eq!(app.page, Page::Home);
    app.watch.settings.tray = true;
    app.watch.tray_generation = 2;
    app.confirmation = Some(Job::Overview);
    for action in [Shortcut::Storage, Shortcut::Quit, Shortcut::Updates] {
        open(&mut app, 2, action);
        assert_eq!(app.confirmation, Some(Job::Overview));
        assert_eq!(app.page, Page::Home);
    }
    app.confirmation = None;
    open(&mut app, 1, Shortcut::Storage);
    assert_eq!(app.page, Page::Home);
    open(&mut app, 2, Shortcut::Updates);
    assert_eq!(app.page, Page::Updates);
    assert!(app.idle());
    app.busy = Some(Job::Search);
    open(&mut app, 2, Shortcut::Monitor);
    assert_eq!(app.page, Page::Monitor);
    assert_eq!(app.operation_page(), Page::Updates);
    assert_eq!(app.busy, Some(Job::Search));
}

#[test]
fn alert_and_profile_controls_render_in_both_themes() {
    let mut app = App::default();
    app.page = Page::Profiles;
    let mut ui = iced_test::simulator(app.view());
    ui.click("Veille et alertes").unwrap();
    let _ = app.update(ui.into_messages().next().unwrap());
    assert!(app.watch.expanded && app.idle());
    app.watch.settings.tray = true;
    app.watch.tray_ready = Some(true);
    let _ = app.update(Message::Watch(Event::Space(true)));
    let id = app.watch.space.start(Instant::now(), true).unwrap();
    let _ = app.update(Message::Watch(Event::Measured(
        id,
        scan(7 << 30, 128 << 30),
    )));
    let out = std::env::var_os("SENTINEL_UI_TEST_DIR").map(std::path::PathBuf::from);
    for page in [Page::Profiles, Page::Home] {
        app.page = page;
        for (w, h) in [(880, 580), (1150, 775)] {
            let mut sim = iced_test::Simulator::with_size(
                iced::Settings::default(),
                iced::Size::new(w as f32, h as f32),
                app.view(),
            );
            let title = if page == Page::Home {
                "Peu d’espace sur C:"
            } else {
                "Veille et alertes"
            };
            let item = sim.find(title).unwrap();
            let visible = item.visible_bounds().expect("heading is visible");
            assert!(
                visible.width >= item.bounds().width - 0.01
                    && visible.height >= item.bounds().height - 0.01
            );
            for dark in [false, true] {
                let png = sim.snapshot(&crate::ui::palette::theme(dark)).unwrap();
                if let Some(dir) = &out {
                    assert!(
                        png.matches_image(dir.join(format!("watch-{page:?}-{w}-{dark}")))
                            .unwrap()
                    );
                }
            }
        }
    }
    let mut sim = iced_test::simulator(app.view());
    sim.click("Masquer").unwrap();
    let input = sim.into_messages().next().unwrap();
    let _ = app.update(input);
    assert_eq!(app.watch.space.alerts(Threshold::Ten).count(), 0);
    assert!(app.idle() && app.entries.is_empty());
}

#[test]
fn later_during_refresh_consumes_that_probe_without_an_immediate_retry() {
    for version in ["6.4.0", "6.4.1"] {
        let mut app = App::default();
        app.release = Some(release("6.4.0"));
        app.startup = Startup::Refreshing;
        app.watch.schedule.probing = Some(Probe::Periodic);
        app.watch.schedule.next = Instant::now();
        let _ = app.update(Message::RemindLater);
        assert!(app.startup_offer().is_none());
        assert!(!app.periodic_due(Instant::now()));
        let latest = release(version);
        let _ = app.update(Message::StartupChecked(Ok(Some(latest.clone()))));
        assert!(!app.periodic_due(Instant::now() + RELEASE_INTERVAL / 2));
        assert!(app.periodic_due(Instant::now() + RELEASE_INTERVAL));
        assert_eq!(app.startup_offer(), (version != "6.4.0").then_some(&latest));
        assert_eq!(app.release, Some(latest));
    }
}

#[test]
fn dismissing_one_volume_does_not_hide_or_rearm_the_others() {
    let mut space = Space::default();
    let now = Instant::now();
    let threshold = Threshold::Ten;
    let poll = |space: &mut Space, c, d| {
        let id = space.start(now, true).unwrap();
        let mut sample = scan(c, 100);
        sample.readings.push(Reading {
            letter: 'D',
            free: d,
            total: 100,
        });
        space.received(id, sample, threshold, now)
    };
    assert_eq!(poll(&mut space, 9, 0), ['C', 'D']);
    space.dismiss('C');
    let visible = |s: &Space| s.alerts(threshold).map(|r| r.letter).collect::<Vec<_>>();
    assert_eq!(visible(&space), ['D']);
    assert!(poll(&mut space, 11, 8).is_empty());
    assert!(poll(&mut space, 9, 8).is_empty());
    assert_eq!(visible(&space), ['D']);
    space.dismiss('D');
    assert!(poll(&mut space, 12, 8).is_empty());
    assert_eq!(poll(&mut space, 9, 8), ['C']);
    assert_eq!(visible(&space), ['C']);
}
