use super::*;
use crate::{
    app::{App, Message, Page},
    monitor::Event,
};
use std::sync::atomic::AtomicBool;

const HEADER: &str = "Application,ProcessID,SwapChainAddress,MsBetweenPresents,DisplayedTime\n";

fn capture(csv: &str) -> Capture {
    super::csv::parse(csv.as_bytes(), &AtomicBool::new(false)).unwrap()
}

fn run(name: &str, frames: usize, ms: u32) -> Arc<Capture> {
    Arc::new(capture(&format!(
        "{HEADER}{}",
        format!("{name},7,0xABC,{ms},{ms}\n").repeat(frames)
    )))
}

#[test]
fn separates_games_processes_chains_and_display_intervals() {
    let c = capture(&format!(
        "\u{feff}{HEADER}\
        \"Une, démo.exe\",42,0x11,10,20\r\n\
        \"Une, démo.exe\",42,0x11,20,NA\r\n\
        \"Une, démo.exe\",42,0x11,30,40\r\n\
        \"Une, démo.exe\",41,0x11,50,NA\r\n\
        \"Une, démo.exe\",42,0x12,50,NA\r\n\
        outil.exe,42,0x11,100,NA\r\n"
    ));
    assert_eq!((c.streams.len(), c.empty), (5, 3));
    let s = &c.streams[0];
    assert_eq!(s.program, "Une, démo.exe");
    assert_eq!(s.basis, Basis::Present);
    assert_eq!(
        (s.stats.count, s.stats.fps, s.stats.median, s.stats.p99),
        (3, 50., 20., 30.)
    );
    let d = &c.streams[1];
    assert_eq!(d.basis, Basis::Display);
    assert_eq!((d.stats.count, d.not_displayed, d.stats.slow), (2, 1, 1));
    assert!(s.comparable(d).is_err());
}

#[test]
fn cpu_rate_is_not_display_fps_and_broken_samples_are_not_zero() {
    let c = capture(
        "ProcessID;Application;SwapChainAddress;FrameTime\r\n42;Demo.exe;10;12,5\r\n42;Demo.exe;10;0\r\n42;Demo.exe;10;NaN\r\n42;Demo.exe;10;inf\r\n42;Demo.exe;10;-50\r\n42;Demo.exe;10;\r\n",
    );
    let s = &c.streams[0];
    assert_eq!(s.basis, Basis::Cpu);
    assert_eq!((s.invalid, s.stats.fps, s.chain), (5, 80., 10));
    let c = capture("ProcessID,Application,swapchainaddress,msBetweenPresents\n8,Old.exe,1,25\n");
    assert_eq!(c.streams[0].basis, Basis::Present);
    let c = capture("ProcessID,Application,swapchainaddress,MsBetweenAppStart\n8,New.exe,1,10\n");
    assert_eq!(c.streams[0].basis, Basis::Cpu);
}

#[test]
fn malformed_headers_quoting_and_oversized_data_are_refused() {
    let reject = |csv: &str| super::csv::parse(csv.as_bytes(), &AtomicBool::new(false)).is_err();
    for bad in [
        "",
        "FPS,Average\n100,123\n",
        "Application,ProcessID,SwapChainAddress,DisplayedTime,displayedtime\nX,1,1,10,20\n",
    ] {
        assert!(reject(bad));
    }
    for bad in [
        "jeu.exe,invalid,0x1,20,20",
        "x,1,x,20,20",
        "x,1,1,20,20,20",
        "x,1,1,20",
        "\"unclosed,1,1,10,10",
        "C:\\apps\\x.exe,1,2,20,20",
        "x\0.exe,1,1,20,20",
        "x\u{202e}.exe,1,1,20,20",
    ] {
        assert!(reject(&format!("{HEADER}x,1,1,10,10\n{bad}")));
    }
    assert!(reject(&format!("{HEADER}x,1,1,,NA")));
    assert!(reject(&format!(
        "{HEADER}x,1,1,10,10\n{}",
        "y".repeat(16_385)
    )));
    let groups = (1..=129)
        .map(|p| format!("x,{p},1,10,10\n"))
        .collect::<String>();
    assert!(reject(&format!("{HEADER}{groups}")));
    assert!(
        super::csv::parse(
            format!("{HEADER}x,1,1,20,20").as_bytes(),
            &AtomicBool::new(true)
        )
        .is_err()
    );
}

#[test]
fn large_capture_is_complete_or_rejected_never_silently_truncated() {
    let mut csv = String::from(HEADER);
    csv.push_str(&"jeu,2,1,16,NA\n".repeat(500_000));
    let data = capture(&csv);
    assert_eq!(data.streams[0].stats.count, 500_000);
    assert_eq!(data.streams[0].stats.fps, 62.5);
    csv.push_str("jeu,2,1,50,NA\n");
    let msg = super::csv::parse(csv.as_bytes(), &AtomicBool::new(false)).unwrap_err();
    assert!(msg.contains("500 000"));
}

#[test]
fn first_present_without_a_baseline_is_not_a_stall_or_a_valid_zero() {
    let c = capture(&format!(
        "{HEADER}Jeu.exe,1,1,0,NA\n{}",
        "Jeu.exe,1,1,20,NA\n".repeat(600)
    ));
    let stream = &c.streams[0];
    assert!(stream.no_baseline);
    assert_eq!((stream.stats.count, stream.invalid), (600, 0));
    assert!(stream.comparable(stream).is_ok());
    let partial = capture(&format!(
        "{HEADER}Jeu.exe,1,1,NA,NA\nJeu.exe,1,1,0,NA\nJeu.exe,1,1,10,NA\n"
    ));
    assert_eq!(partial.streams[0].invalid, 1);
    let timings = Stats::from_intervals((1..=200).map(f64::from).collect()).unwrap();
    assert!((timings.slow_one_percent_fps - 1000. / 199.5).abs() < 0.0001);
}

#[test]
fn summary_and_comparison_require_compatible_samples() {
    let v = Stats::from_intervals((1..=100).rev().map(f64::from).collect()).unwrap();
    assert_eq!((v.median, v.p95, v.p99, v.slow), (50., 95., 99., 67));
    let a = run("Partie.exe", 600, 20);
    let b = run("PARTIE.exe", 750, 16);
    let compare = |b: &Capture| a.streams[0].comparable(&b.streams[0]);
    assert!(compare(&b).is_ok());
    assert!(compare(&run("Autre.exe", 600, 20)).is_err());
    assert!(compare(&run("Partie.exe", 50, 200)).is_err());
    assert!(compare(&run("Partie.exe", 400, 20)).is_err());
    assert!(compare(&run("Partie.exe", 850, 20)).is_err());
    let partial = capture(&format!(
        "{HEADER}{}Partie.exe,1,1,NA,NA\n",
        "Partie.exe,1,1,20,NA\n".repeat(600)
    ));
    assert!(compare(&partial).is_err());
}

#[test]
fn import_is_local_read_only_and_refuses_aliases() {
    let dir = tempfile::tempdir().unwrap();
    #[cfg(unix)]
    let root = dir.path().canonicalize().unwrap();
    #[cfg(windows)]
    let root = dir.path();
    let path = root.join("rapport.CSV");
    let bytes = format!("{HEADER}Jeu.exe,2,1,16,16\n");
    std::fs::write(&path, &bytes).unwrap();
    let stop = AtomicBool::new(false);
    assert!(csv::load(&path, &stop).is_ok());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), bytes);
    let other = root.join("rapport.txt");
    std::fs::write(&other, &bytes).unwrap();
    assert!(csv::load(&other, &stop).is_err());
    let huge = root.join("huge.csv");
    std::fs::File::create(&huge)
        .unwrap()
        .set_len(128 * 1024 * 1024 + 1)
        .unwrap();
    assert!(csv::load(&huge, &stop).is_err());
    #[cfg(unix)]
    {
        let linked = root.join("linked.csv");
        std::os::unix::fs::symlink(&path, &linked).unwrap();
        assert!(csv::load(&linked, &stop).is_err());
    }
}

fn press(app: &mut App, action: Action) {
    let msg = Message::Monitor(Event::Frames(action));
    assert!(crate::store::permits(&msg));
    let _ = app.update(msg);
}

#[test]
fn keep_old_results_on_errors_and_ignore_late_reads() {
    let mut app = App::default();
    let _ = app.update(Message::Go(Page::Monitor));
    press(&mut app, Action::Toggle);
    press(&mut app, Action::Pick(Slot::B));
    assert!(app.monitor.imports.pending().is_none());
    press(&mut app, Action::Pick(Slot::A));
    let _ = app.update(Message::Go(Page::Home));
    press(
        &mut app,
        Action::Loaded(1, Ok(Some(run("Jeu.exe", 600, 20)))),
    );
    assert_eq!(
        app.monitor
            .imports
            .first
            .as_ref()
            .unwrap()
            .stream()
            .stats
            .count,
        600
    );
    let _ = app.update(Message::Go(Page::Monitor));
    press(&mut app, Action::Pick(Slot::B));
    press(&mut app, Action::Loaded(1, Err("Ancien résultat")));
    assert_eq!(app.monitor.imports.pending(), Some(Slot::B));
    press(
        &mut app,
        Action::Loaded(2, Ok(Some(run("Jeu.exe", 750, 16)))),
    );
    press(&mut app, Action::Pick(Slot::B));
    press(&mut app, Action::Cancel);
    press(
        &mut app,
        Action::Loaded(3, Ok(Some(run("Autre.exe", 500, 20)))),
    );
    press(&mut app, Action::Pick(Slot::B));
    press(&mut app, Action::Loaded(4, Err("Illisible")));
    press(&mut app, Action::Select(Slot::B, 999));
    assert_eq!(
        app.monitor
            .imports
            .second
            .as_ref()
            .unwrap()
            .stream()
            .stats
            .count,
        750
    );
    press(&mut app, Action::Clear);
    assert!(app.monitor.imports.first.is_none() && app.monitor.imports.second.is_none());
}

#[test]
fn captures_display_the_source_and_only_show_comparable_deltas() {
    let mut app = App::default();
    let _ = app.update(Message::Go(Page::Monitor));
    press(&mut app, Action::Toggle);
    for (id, slot, frames, ms) in [(1, Slot::A, 600, 20), (2, Slot::B, 750, 16)] {
        press(&mut app, Action::Pick(slot));
        press(
            &mut app,
            Action::Loaded(id, Ok(Some(run("Orbite.exe", frames, ms)))),
        );
    }
    let dir = std::env::var_os("SENTINEL_UI_TEST_DIR").map(std::path::PathBuf::from);
    for (w, h) in [(880, 580), (1150, 1100)] {
        let mut sim = iced_test::Simulator::with_size(
            iced::Settings::default(),
            iced::Size::new(w as f32, h as f32),
            app.view(),
        );
        sim.find("FPS présentés").unwrap();
        sim.find("+12,5").unwrap();
        sim.find("0,0 pt").unwrap();
        sim.find("P99 (ms)").unwrap();
        for dark in [false, true] {
            let png = sim.snapshot(&crate::ui::palette::theme(dark)).unwrap();
            if let Some(dir) = &dir {
                assert!(
                    png.matches_image(dir.join(format!("csv-{w}-{dark}")))
                        .unwrap()
                );
            }
        }
    }
    press(&mut app, Action::Select(Slot::B, 1));
    let mut sim = iced_test::Simulator::new(app.view());
    sim.find("Écart non calculé : Méthodes différentes. Sélectionnez le même indicateur.")
        .unwrap();
    assert!(sim.find("+12,5").is_err());
}
