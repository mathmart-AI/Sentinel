use super::*;
use crate::app::{App, Message, Page};
use iced::{
    Task,
    futures::{StreamExt, executor::block_on},
};
use iced_test::runtime::{Action, task::into_stream, window::Action as Window};
use std::sync::Arc;

fn visibility(app: &mut App, minimized: bool) -> Task<Message> {
    let mut actions = into_stream(app.update(Message::Tick)).unwrap();
    let Some(Action::Window(Window::GetOldest(tx))) = block_on(actions.next()) else {
        panic!("no window query")
    };
    let id = iced::window::Id::unique();
    tx.send(Some(id)).unwrap();
    let Some(Action::Window(Window::GetMinimized(target, tx))) = block_on(actions.next()) else {
        panic!("missing visibility query")
    };
    assert_eq!(id, target);
    tx.send(Some(minimized)).unwrap();
    let Some(Action::Output(event @ Message::Monitor(Event::Minimized(m)))) =
        block_on(actions.next())
    else {
        panic!("no visibility event")
    };
    assert_eq!(m, minimized);
    assert!(block_on(actions.next()).is_none());
    app.update(event)
}

fn idle(task: Task<Message>) {
    if let Some(mut actions) = into_stream(task) {
        assert!(block_on(actions.next()).is_none());
    }
}

#[cfg(not(feature = "store"))]
#[test]
fn activity_page_minimizes_and_navigates_without_turning_on_history() {
    use super::activity::Action as A;
    let mut app = App::default();
    let _ = app.update(Message::Go(Page::Monitor));
    app.monitor.activity.loaded = true;
    let activity = |a| Message::Monitor(Event::Activity(a));
    idle(app.update(activity(A::Toggle)));
    assert!(app.monitor.activity.active() && !app.monitor.background());
    idle(visibility(&mut app, true));
    assert!(!app.monitor.activity.active());
    idle(visibility(&mut app, false));
    assert!(app.monitor.activity.active() && !app.monitor.activity.has_data());
    idle(app.update(activity(A::Start)));
    idle(visibility(&mut app, true));
    assert!(app.monitor.activity.active() && app.monitor.background());
    let _ = app.update(Message::Go(Page::Home));
    idle(app.update(Message::Tick));
    assert!(app.monitor.activity.active() && app.monitor.background());
    let _ = app.update(Message::Go(Page::Monitor));
    idle(app.update(activity(A::Stop)));
    assert!(!app.monitor.background());
    let _ = app.update(Message::Go(Page::Updates));
    assert!(!app.monitor.activity.active() && !app.monitor.activity.has_data());
}

// Exercise the actual Windows workers but supply the window state here,
// so the disposable runner does not need to interact with a user desktop.
#[cfg(windows)]
pub(crate) fn native_lifecycle() {
    fn deliver(app: &mut App, task: Task<Message>) -> usize {
        let mut actions = into_stream(task).unwrap();
        let mut replies = 0;
        while let Some(action) = block_on(actions.next()) {
            if let Action::Output(event) = action {
                assert!(matches!(event, Message::Monitor(_)));
                idle(app.update(event));
                replies += 1;
            }
        }
        replies
    }

    let mut app = App::default();
    app.busy = Some(crate::model::Job::Overview);
    app.monitor.test_native = true;
    let pending = app.update(Message::Go(Page::Monitor));
    idle(visibility(&mut app, false)); // no second request while in flight
    idle(app.update(Message::Monitor(Event::Toggle)));
    assert_eq!(deliver(&mut app, pending), 2);
    assert!(app.monitor.charts.is_empty() && app.monitor.sensors.is_none());
    let restart = app.update(Message::Monitor(Event::Toggle));
    assert_eq!(deliver(&mut app, restart), 2);
    assert!(app.monitor.charts.contains_key(&Device::Ram));
    assert!(app.monitor.sensors.is_some());
    let pending = visibility(&mut app, false);
    let reset = app.update(Message::Monitor(Event::Reset));
    assert_eq!(deliver(&mut app, reset), 1); // only the slow provider is free
    assert_eq!(deliver(&mut app, pending), 1);
    assert!(app.monitor.last.is_none());
    idle(visibility(&mut app, true));
    idle(visibility(&mut app, true));
    let restored = visibility(&mut app, false);
    assert_eq!(deliver(&mut app, restored), 1);
    let cpu = &app.monitor.charts[&Device::Cpu].tracks[&Metric::Cpu];
    assert!(matches!(cpu.current(Instant::now()), Err(Missing::Warming)));
    assert_eq!(app.operation_page(), Page::Home);
    assert!(app.monitor.running() && app.admin.is_none());
    idle(app.update(Message::Monitor(Event::Compare)));
    idle(app.update(Message::Monitor(Event::Begin)));
    let _ = app.update(Message::Go(Page::Home));
    let background = app.update(Message::Tick);
    assert_eq!(deliver(&mut app, background), 1);
    assert!(app.monitor.recording());
    idle(app.update(Message::Monitor(Event::CancelTrial)));
    idle(app.update(Message::Tick));
    println!("Verified: monitor workers, pause, reset, late results and simulated window state");
}

#[test]
fn window_state_polling_stops_off_page_and_preserves_a_manual_pause() {
    let mut app = App::default();
    idle(app.update(Message::Tick));
    let _ = app.update(Message::Go(Page::Monitor));
    idle(visibility(&mut app, true));
    assert!(!app.monitor.running());
    idle(visibility(&mut app, false));
    assert!(app.monitor.running());
    idle(app.update(Message::Monitor(Event::Toggle)));
    idle(app.update(Message::Tick));
    let _ = app.update(Message::Go(Page::Devices));
    idle(app.update(Message::Tick));
    let _ = app.update(Message::Go(Page::Monitor));
    idle(app.update(Message::Tick));
    assert!(app.monitor.paused && !app.monitor.running());
    idle(app.update(Message::Monitor(Event::Toggle)));
    assert!(app.monitor.running());
    let _ = app.update(Message::Go(Page::Home));
    idle(app.update(Message::Tick));
}

fn at(start: Instant, second: u64) -> Stamp {
    Stamp {
        at: start + Duration::from_secs(second),
        clock: time::Time::from_hms(14, 32, 0).unwrap() + Duration::from_secs(second),
    }
}

fn cpu(stamp: Stamp, value: Value) -> Frame {
    let mut frame = Frame::new(stamp);
    frame.readings.push(Reading::new(
        Device::Cpu,
        "Processeur",
        [(Metric::Cpu, value)],
    ));
    frame
}

#[test]
fn trials_weight_irregular_intervals_ignore_pre_click_deltas_and_clip_the_end() {
    let start = Instant::now();
    let mut panel = Panel::default();
    panel.comparison.begin(Span::Minute, start);
    panel.record(&cpu(at(start, 0), Ok(100.)));
    panel.record(&cpu(at(start, 1), Ok(96.)));
    // Every 3 seconds: 1 s at 20%, 2 s at 50%. Omit one reading from
    // one metric and feed a final counter interval crossing the deadline.
    for i in 0..20 {
        for (t, value) in [(2 + i * 3, 20.), (4 + i * 3 + u64::from(i == 19), 50.)] {
            let mut sample = cpu(at(start, t), Ok(value));
            let sent = if t == 4 { Err(Missing::Reset) } else { Ok(40.) };
            sample.readings.push(Reading::new(
                Device::Network(7),
                "Fibre",
                [(Metric::Send, sent)],
            ));
            panel.record(&sample);
        }
    }
    let a = panel.comparison.first.as_ref().unwrap();
    assert!(!panel.recording());
    assert_eq!(a.elapsed(), SLOW);
    assert_eq!(a.frames, 41);
    let utilization = &a.devices[&Device::Cpu].tracks[&Metric::Cpu];
    assert_eq!(utilization.peak, 50.);
    assert_eq!(utilization.mean(), Some(40.));
    let sent = &a.devices[&Device::Network(7)].tracks[&Metric::Send];
    assert_eq!(sent.measured, Duration::from_secs(58));
    assert_eq!(sent.mean(), Some(40.));
    assert_eq!(Unit::Percent.delta(40., 33.25), "-6,8 pt");
    assert_eq!(Unit::Percent.delta(0., 0.00001), "0,0 pt");
    assert_eq!(Unit::BytesPerSec.delta(0., 2048.), "+2,0 Ko/s");
}

#[test]
fn interruption_cancels_only_the_current_trial_and_empty_trials_are_not_results() {
    let start = Instant::now();
    let mut panel = Panel::default();
    panel.comparison.begin(Span::Minute, start);
    for i in 1..=61 {
        panel.record(&cpu(at(start, i), Err(Missing::Unsupported)));
    }
    assert!(!panel.recording() && panel.comparison.first.is_none());
    assert!(panel.comparison.notice.is_some());
    panel.comparison.begin(Span::Minute, at(start, 61).at);
    for i in 62..=122 {
        panel.record(&cpu(at(start, i), Ok(0.)));
    }
    assert!(panel.comparison.first.is_some() && panel.comparison.notice.is_none());
    panel.comparison.begin(Span::Five, at(start, 122).at);
    panel.record(&cpu(at(start, 123), Ok(1.)));
    panel.record(&cpu(at(start, 127), Ok(1.)));
    assert!(panel.comparison.notice.is_some());
    assert!(panel.comparison.first.is_some() && panel.comparison.second.is_none());
    panel.comparison.begin(Span::Five, at(start, 130).at);
    panel.comparison.expire(at(start, 134).at);
    assert!(!panel.recording() && panel.comparison.second.is_none());
}

#[test]
fn trials_survive_navigation_and_minimizing_only_while_explicitly_recording() {
    let mut app = App::default();
    let _ = app.update(Message::Go(Page::Monitor));
    for event in [
        Event::Compare,
        Event::Begin,
        Event::Reset,
        Event::Toggle,
        Event::Span(Span::Five),
    ] {
        idle(app.update(Message::Monitor(event)));
    }
    assert!(app.monitor.recording() && !app.monitor.paused);
    assert_eq!(app.monitor.span, Span::Minute);
    idle(visibility(&mut app, true));
    assert!(app.monitor.running());
    let _ = app.update(Message::Go(Page::Home));
    assert!(app.monitor.running());
    idle(app.update(Message::Tick));
    let start = Instant::now();
    for i in 1..=61 {
        let frame = cpu(at(start, i), Ok(42.));
        idle(app.update(Message::Monitor(Event::Sample(1, Some(Arc::new(frame))))));
    }
    assert!(!app.monitor.running() && app.monitor.comparison.first.is_some());
    let _ = app.update(Message::Go(Page::Monitor));
    idle(app.update(Message::Monitor(Event::Begin)));
    let _ = app.update(Message::Go(Page::Storage));
    idle(app.update(Message::Monitor(Event::CancelTrial)));
    assert!(!app.monitor.running() && app.monitor.comparison.first.is_some());
    assert!(app.entries.is_empty() && app.admin.is_none());
}

#[test]
fn compare_view_uses_matching_devices_and_durations_in_both_editions() {
    let mut app = App::default();
    let _ = app.update(Message::Go(Page::Monitor));
    let start = Instant::now();
    for trial in 0..=1 {
        let span = if trial == 0 { Span::Minute } else { Span::Five };
        app.monitor.comparison.begin(span, at(start, trial * 61).at);
        for i in 1..=61 {
            let mut sample = cpu(at(start, trial * 61 + i), Ok(30. + trial as f64 * 8.));
            sample.readings.push(Reading::new(
                Device::Network(trial.into()),
                "Wi-Fi",
                [(Metric::Receive, Ok(100.))],
            ));
            sample.readings.push(Reading::new(
                Device::Ram,
                "Mémoire vive",
                [(Metric::Memory, Ok(6. * 1024_f64.powi(3)))],
            ));
            sample.readings.push(Reading::new(
                Device::Gpu(1, 0),
                "GPU 1 · Test",
                [(
                    Metric::Engine,
                    if trial == 1 && i == 2 {
                        Err(Missing::Reset)
                    } else {
                        Ok(80.)
                    },
                )],
            ));
            app.monitor.record(&sample);
        }
    }
    assert_eq!(
        app.monitor.comparison.second.as_ref().unwrap().span,
        Span::Minute
    );
    let dir = std::env::var_os("SENTINEL_UI_TEST_DIR").map(std::path::PathBuf::from);
    idle(app.update(Message::Monitor(Event::Toggle)));
    for (w, h) in [(880, 580), (1150, 900)] {
        let mut sim = iced_test::Simulator::with_size(
            iced::Settings::default(),
            iced::Size::new(w as f32, h as f32),
            app.view(),
        );
        sim.find("+8,0 pt").unwrap();
        sim.find("B · 80,0 %\nPartiel · 59,0 s").unwrap();
        sim.find("Refaire B · 1 min").unwrap();
        sim.find("Composant absent ou modifié entre les essais. Pas de comparaison.")
            .unwrap();
        assert!(sim.find("0,0 pt").is_err());
        for dark in [false, true] {
            let snap = sim.snapshot(&crate::ui::palette::theme(dark)).unwrap();
            if let Some(dir) = &dir {
                assert!(
                    snap.matches_image(dir.join(format!("trials-{w}-{dark}")))
                        .unwrap()
                );
            }
        }
    }
    idle(app.update(Message::Monitor(Event::Toggle)));
    idle(app.update(Message::Monitor(Event::Begin)));
    assert!(app.monitor.recording());
    idle(app.update(Message::Monitor(Event::CancelTrial)));
    assert!(app.monitor.comparison.second.is_some());
    idle(app.update(Message::Monitor(Event::ClearTrials)));
    assert!(app.monitor.comparison.first.is_none() && app.monitor.comparison.second.is_none());
    assert!(!app.monitor.charts.is_empty());
}

#[test]
fn first_counter_reset_or_sleep_is_not_zero_or_a_spike() {
    let base = [15, 21, 30];
    assert_eq!(utilization(None, base), Err(Missing::Warming));
    assert_eq!(utilization(Some(base), [20, 27, 34]), Ok(50.));
    assert_eq!(utilization(Some(base), [20, 26, 30]), Ok(0.));
    for current in [
        base,
        [16, 20, 50],
        [15, 26, 0],
        [20, 22, 32],
        [14, 27, 34],
        [15, u64::MAX, u64::MAX],
    ] {
        assert_eq!(utilization(Some(base), current), Err(Missing::Reset));
    }
    let one = Some(Duration::from_secs(1));
    assert_eq!(rate(None, 1000, one), Err(Missing::Warming));
    assert_eq!(
        rate(Some(900), 1000, Some(Duration::from_millis(500))),
        Ok(200.)
    );
    assert_eq!(rate(Some(900), 900, one), Ok(0.));
    assert_eq!(rate(Some(900), 899, one), Err(Missing::Reset));
    for interval in [None, Some(Duration::ZERO), Some(Duration::from_secs(22))] {
        assert_eq!(rate(Some(1), u64::MAX, interval), Err(Missing::Warming));
    }
}

#[test]
fn gpu_tracks_independent_cards_engines_and_shared_memory() {
    let a = "pid_932_luid_0x00000001_0x00001000_phys_2_eng_0_engtype_3D";
    let b = "luid_0x00000001_0x00001000_phys_2";
    assert_eq!(adapter(a), Some(((0x100001000, 2), Some(0))));
    assert_eq!(adapter(b), Some(((0x100001000, 2), None)));
    assert_ne!(adapter(b), adapter(&b.replace("phys_2", "phys_0")));
    for bad in [
        "_Total",
        "luid_a_b_phys_0",
        "pid_a_luid_0xa_0xb_phys_1",
        "luid_0x1_0x1_phys_0_eng_bad",
    ] {
        assert_eq!(adapter(bad), None);
    }
    let mut gpu = Gpu::default();
    gpu.dedicated = Some(Ok(120.));
    gpu.shared = Some(Ok(80.));
    gpu.engine(0, Ok(45.));
    gpu.engine(0, Ok(30.));
    gpu.engine(1, Ok(49.));
    gpu.engine(2, Err(Missing::Reset));
    let reasons = [Missing::Denied; 3];
    assert_eq!(
        gpu.readings(reasons),
        [
            (Metric::Engine, Ok(75.)),
            (Metric::Dedicated, Ok(120.)),
            (Metric::Shared, Ok(80.))
        ]
    );
    gpu.engine(1, Ok(52.));
    assert_eq!(gpu.readings(reasons)[0].1, Ok(100.));
    assert_eq!(Gpu::default().readings(reasons)[0].1, Err(Missing::Denied));
}

#[test]
fn an_hour_of_samples_stays_bounded_and_peaks_follow_the_selected_period() {
    let start = Instant::now();
    let mut panel = Panel::default();
    for second in 0..=3600 {
        let v = match second {
            0..=2699 => 100.,
            2700 => 90.,
            3300 => 60.,
            3540 => 30.,
            _ => 10.,
        };
        panel.record(&cpu(at(start, second), Ok(v)));
    }
    let track = &panel.charts[&Device::Cpu].tracks[&Metric::Cpu];
    let now = at(start, 3600).at;
    assert_eq!(track.points.len(), 901);
    for (span, expected) in [(Span::Minute, 30.), (Span::Five, 60.), (Span::Fifteen, 90.)] {
        assert_eq!(track.peak(now, span).unwrap().value, expected);
    }
    assert!(matches!(
        track.current(now + Duration::from_secs(4)),
        Err(Missing::Stale)
    ));
    assert!(track.peak(now + HISTORY + GAP, Span::Fifteen).is_none());
    panel.record(&cpu(at(start, 4700), Ok(0.)));
    let track = &panel.charts[&Device::Cpu].tracks[&Metric::Cpu];
    assert_eq!(track.points.len(), 1);
    assert!(!track.points[0].joined);
}

#[test]
fn gap_stale_frame_and_nonfinite_data_do_not_pollute_graphs() {
    let mut panel = Panel::default();
    let start = Instant::now();
    for (s, value) in [
        (0, Ok(1.)),
        (1, Ok(10.)),
        (2, Err(Missing::Denied)),
        (3, Ok(15.)),
        (10, Ok(9.)),
        (5, Ok(95.)),
        (11, Ok(f64::NAN)),
        (12, Ok(101.)),
        (13, Ok(-1.)),
    ] {
        panel.record(&cpu(at(start, s), value));
    }
    let track = &panel.charts[&Device::Cpu].tracks[&Metric::Cpu];
    assert_eq!(
        track.points.iter().map(|p| p.joined).collect::<Vec<_>>(),
        [false, true, false, false]
    );
    assert!(matches!(
        track.current(at(start, 13).at),
        Err(Missing::Interrupted)
    ));
    assert_eq!(
        track.peak(at(start, 13).at, Span::Minute).unwrap().value,
        15.
    );
}

#[test]
fn navigation_preserves_the_job_and_rejects_late_samples() {
    use crate::model::Job;
    let mut app = App::default();
    app.busy = Some(Job::Overview);
    let initial = app.entries.len();
    let _ = app.update(Message::Go(Page::Monitor));
    assert!(app.monitor.running());
    assert_eq!(app.operation_page(), Page::Home);
    let first = Arc::new(cpu(Stamp::now(), Ok(38.)));
    let _ = app.update(Message::Monitor(Event::Sample(1, Some(first.clone()))));
    assert!(app.monitor.last.is_some());
    let _ = app.update(Message::Monitor(Event::Minimized(true)));
    assert!(!app.monitor.running());
    let _ = app.update(Message::Monitor(Event::Minimized(false)));
    assert!(app.monitor.running());
    let _ = app.update(Message::Monitor(Event::Toggle));
    assert!(app.monitor.paused && !app.monitor.running());
    let _ = app.update(Message::Monitor(Event::Span(Span::Five)));
    assert_eq!(app.monitor.span, Span::Five);
    let _ = app.update(Message::Monitor(Event::Reset));
    let _ = app.update(Message::Monitor(Event::Toggle));
    assert!(app.monitor.running());
    let _ = app.update(Message::Go(Page::Home));
    let _ = app.update(Message::Go(Page::Monitor));
    let _ = app.update(Message::Monitor(Event::Sample(1, Some(first))));
    assert!(app.monitor.last.is_none());
    let _ = app.update(Message::Go(Page::Devices));
    assert!(!app.monitor.running());
    assert_eq!(app.busy, Some(Job::Overview));
    assert!(app.admin.is_none() && app.confirmation.is_none());
    assert_eq!(app.entries.len(), initial);
}

#[test]
fn removed_devices_do_not_share_a_history_by_name() {
    let mut panel = Panel::default();
    let start = Instant::now();
    for i in 0..=2 {
        let mut frame = Frame::new(at(start, i));
        frame.readings.push(Reading::new(
            Device::Network(i.into()),
            "Wi-Fi",
            [(Metric::Receive, Ok(i as f64))],
        ));
        panel.record(&frame);
    }
    assert_eq!(panel.charts.len(), 1);
    assert_eq!(
        panel.charts[&Device::Network(2)].tracks[&Metric::Receive]
            .points
            .len(),
        1
    );
}

fn monitor_fixture() -> App {
    let mut app = App::default();
    let _ = app.update(Message::Go(Page::Monitor));
    let start = Instant::now() - Duration::from_secs(60);
    let gib = 1024. * 1024. * 1024.;
    for s in 0..=60 {
        let v = (s as f64 / 4.).sin().abs() * 30. + (s % 5) as f64 * 8.;
        let mut frame = cpu(at(start, s), Ok(v));
        let mut ram = Reading::new(
            Device::Ram,
            "Mémoire vive",
            [(Metric::Memory, Ok(gib * (10. + v / 25.)))],
        );
        ram.capacity = Some(16 * 1024 * 1024 * 1024);
        frame.readings.push(ram);
        frame.readings.push(Reading::new(
            Device::Gpu(1, 0),
            "GPU 1 · NVIDIA GeForce GTX 1060 6GB",
            [
                (Metric::Engine, Ok(90. - v)),
                (Metric::Dedicated, Ok(gib * (3. + v / 120.))),
                (Metric::Shared, Ok(v * 500000.)),
            ],
        ));
        frame.readings.push(Reading::new(
            Device::Disk("0 C:".into()),
            "Disque 0 C:",
            [
                (Metric::Read, Ok(v * 1000000.)),
                (Metric::Write, Ok(v * 10000.)),
            ],
        ));
        frame.readings.push(Reading::new(
            Device::Network(1),
            "Wi-Fi",
            [
                (Metric::Receive, Ok(v * 40000.)),
                (Metric::Send, Err(Missing::Denied)),
            ],
        ));
        app.monitor.record(&frame);
    }
    app.monitor.sensors = Some(Arc::new(panel::Sensors {
        stamp: at(start, 60),
        findings: vec![crate::model::Finding::new(
            crate::model::Level::Info,
            "Fiabilité · disque 0",
            "Température 37 °C · Usure estimée 5 %",
        )],
    }));
    app
}

#[test]
fn populated_monitor_renders_and_controls_work_in_both_editions() {
    let dir = std::env::var_os("SENTINEL_UI_TEST_DIR").map(std::path::PathBuf::from);
    for (w, h) in [(880, 580), (1150, 775), (1440, 1460)] {
        // Rendering two high-DPI PNGs can exceed the stale-sample timeout.
        // Don't let the previous size's encoding time age the next fixture.
        let mut app = monitor_fixture();
        let mut ui = iced_test::Simulator::with_size(
            iced::Settings::default(),
            iced::Size::new(w as f32, h as f32),
            app.view(),
        );
        ui.find("En direct · 14:33:00").unwrap();
        for (dark, theme) in [(false, "light"), (true, "dark")] {
            let png = ui.snapshot(&crate::ui::palette::theme(dark)).unwrap();
            if let Some(dir) = &dir {
                assert!(
                    png.matches_image(dir.join(format!("live-{w}-{theme}")))
                        .unwrap(),
                    "Monitor snapshot mismatch for {w} {theme}"
                );
            }
        }
        ui.click("5 min").unwrap();
        ui.click("Pause").unwrap();
        for message in ui.into_messages() {
            let _ = app.update(message);
        }
        assert!(app.monitor.paused);
        assert_eq!(app.monitor.span, Span::Five);
    }
}

#[test]
fn wrapped_device_names_leave_room_for_the_graph_labels() {
    let mut app = monitor_fixture();
    let name = "GPU 1 · Adaptateur graphique pour ordinateur portable avec pilote graphique Windows et plusieurs écrans connectés";
    let gpu = app.monitor.charts.get_mut(&Device::Gpu(1, 0)).unwrap();
    gpu.name = name.into();
    gpu.tracks.get_mut(&Metric::Engine).unwrap().error = Some(Missing::Unsupported);
    let mut ui = iced_test::Simulator::with_size(
        iced::Settings::default(),
        iced::Size::new(880., 580.),
        app.view(),
    );
    let title = ui.find(name).unwrap().bounds();
    let label = ui.find(Metric::Engine.label()).unwrap().bounds();
    let status = ui.find(Missing::Unsupported.label()).unwrap().bounds();
    assert!(title.height > 25., "title did not wrap: {title:?}");
    assert!(
        title.y + title.height + 8. <= label.y,
        "{title:?} / {label:?}"
    );
    assert!(label.y + label.height <= status.y);
}

#[test]
fn hover_snaps_to_an_actual_reading_but_not_across_a_gap() {
    let start = Instant::now();
    let mut panel = Panel::default();
    for s in [0, 1, 2, 57, 58, 59, 60] {
        panel.record(&cpu(at(start, s), Ok(s as f64)));
    }
    let track = &panel.charts[&Device::Cpu].tracks[&Metric::Cpu];
    let now = at(start, 60).at;
    assert_eq!(
        track.nearest(now, Span::Minute, 0., 200.).unwrap().value,
        0.
    );
    assert_eq!(
        track.nearest(now, Span::Minute, 0.98, 200.).unwrap().value,
        59.
    );
    assert!(track.nearest(now, Span::Minute, 0.5, 200.).is_none());
    assert!(track.nearest(now, Span::Fifteen, 0.9, 200.).is_none());
    assert_eq!(
        track
            .nearest(now, Span::Minute, 1., 200.)
            .unwrap()
            .stamp
            .label(),
        "14:33:00"
    );
}
