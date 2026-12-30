use super::*;
use crate::{
    appearance::Appearance,
    model::{Job, ResultSet},
    monitor::{Device, Frame, Reading, Stamp},
};
use std::path::PathBuf;

pub(crate) fn fixture() -> App {
    let mut app = App {
        appearance: Appearance::Glass,
        ..Default::default()
    };
    let mut result = ResultSet::default();
    for (area, _, _) in crate::health::AREAS {
        result.assessment.include(
            area,
            &[crate::model::Finding::new(
                crate::model::Level::Ok,
                "Exemple",
                "",
            )],
        )
    }
    result.health = Some(result.assessment.finish());
    let mut entry = crate::history::Entry::from_result("Bilan du PC", &result);
    // Use the same synthetic local time for repeatable previews on every host.
    entry.when = time::OffsetDateTime::from_unix_timestamp(1_798_632_360).unwrap();
    app.last.insert(Page::Home, entry);
    app.storage.volumes.push(crate::storage::Volume {
        root: PathBuf::from("C:\\"),
        total: 1_000_000_000_000,
        free: 420_000_000_000,
    });
    #[cfg(not(feature = "store"))]
    {
        use crate::benchmark::{Context, Report, Score, Stamp as TestStamp};
        app.benchmark
            .book
            .record(
                Report {
                    when: TestStamp::parse("739978:43200000").unwrap(),
                    scores: [8.1, 8.8, 8.7, 8.1, 8.4].map(Score::parse),
                },
                Context::default(),
                None,
            )
            .unwrap()
    }
    let now = Instant::now() - crate::monitor::GAP - Duration::from_secs(1);
    for i in 0..60 {
        let mut f = Frame::new(Stamp {
            at: now - Duration::from_secs(59 - i),
            clock: time::Time::from_hms(12, 5, i as u8).unwrap(),
        });
        let load = 12.
            + (i * 17 % 11) as f64
            + if (18..25).contains(&i) || (43..47).contains(&i) {
                30.
            } else {
                0.
            };
        f.readings.push(Reading::new(
            Device::Cpu,
            "Processeur de démonstration",
            [(Metric::Cpu, Ok(load))],
        ));
        f.readings.push(Reading::new(
            Device::Ram,
            "Mémoire physique",
            [(Metric::Memory, Ok(6.5e9 + load * 3e7))],
        ));
        f.readings.last_mut().unwrap().capacity = Some(16 * 1024 * 1024 * 1024);
        f.readings.push(Reading::new(
            Device::Gpu(1, 0),
            "GPU de démonstration",
            [(Metric::Engine, Ok(load * 0.72))],
        ));
        app.monitor.record(&f);
    }
    // A saved capture is not a live session. Anchor it even on slow runners.
    app.monitor.paused = true;
    app
}

#[test]
fn accessible_dashboard_across_breakpoints() {
    use crate::appearance::{Contrast, Effects};
    use iced::Color;
    let target = std::env::var_os("SENTINEL_UX_CHECK").map(PathBuf::from);
    let mut app = fixture();
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Layout {
        Detailed,
        Simple,
        Personalize,
        NoChart,
    }
    use Layout::*;
    // Keep the narrow window, both sides of the 735 px content / 750 px
    // sidebar thresholds, and common desktop sizes in logical pixels.
    let widths = [
        (880, 580),
        (960, 640),
        (997, 749),
        (1002, 750),
        (1003, 750),
        (1004, 751),
        (1014, 749),
        (1024, 768),
        (1280, 720),
        (1366, 768),
        (1536, 864),
        (1920, 1080),
    ];
    for (mode, transparent, motion, contrast) in [
        ("Graphite", false, false, false),
        ("Minimal", true, false, false),
        ("Contraste", true, true, true),
    ] {
        app.effects = Effects {
            transparency: transparent,
            motion,
            contrast: contrast.then_some(Contrast {
                background: Color::BLACK,
                text: Color::WHITE,
                selection: iced::color!(0xfffd39),
                selected_text: Color::BLACK,
            }),
        };
        assert!(!app.effects.animate());
        for (width, height) in widths {
            for state in [Detailed, Simple, Personalize, NoChart] {
                app.workspace = Workspace {
                    simple: state == Simple,
                    editor: (state == Personalize).then_some(Control::Detailed),
                    ..Workspace::default()
                };
                if state == NoChart {
                    app.workspace.hidden = vec![Widget::Monitor];
                }
                let mut sim = iced_test::Simulator::with_size(
                    iced::Settings::default(),
                    iced::Size::new(width as f32, height as f32),
                    app.view(),
                );
                let checks: &[&str] = match state {
                    Personalize => &[
                        "Terminé",
                        "Simple",
                        "Détaillé",
                        "Réinitialiser l’accueil",
                        "Fermer",
                    ],
                    Detailed => &[
                        "Personnaliser",
                        "Actualiser le bilan",
                        "sur 100",
                        "CPU",
                        "RAM",
                        "GPU",
                        "Disque",
                        "1 min",
                        "5 min",
                        "15 min",
                    ],
                    NoChart | Simple => &["Personnaliser", "Actualiser le bilan", "sur 100"],
                };
                for &name in checks {
                    let w = sim
                        .find(name)
                        .unwrap_or_else(|_| panic!("missing {mode} {width} {state:?} {name}"));
                    let visible = w
                        .visible_bounds()
                        .unwrap_or_else(|| panic!("hidden {mode} {width} {state:?} {name}"));
                    assert!(
                        visible.height + 0.1 >= w.bounds().height
                            && visible.width + 0.1 >= w.bounds().width,
                        "clipped {mode} {width} {state:?} {name} {visible:?} {:?}",
                        w.bounds()
                    );
                }
                if matches!(state, NoChart | Simple) {
                    assert!(sim.find("Ouvrir le Moniteur").is_err());
                }
                if crate::store::ENABLED {
                    for name in [
                        "Benchmark",
                        "Activer les droits",
                        "Tout corriger",
                        "Profils",
                        "Dernier WinSAT",
                    ] {
                        assert!(sim.find(name).is_err())
                    }
                }
                if let Some(target) = &target
                    && matches!(
                        (width, state),
                        (1003, Detailed) | (880, Personalize) | (1280, Simple)
                    )
                {
                    let edition = if crate::store::ENABLED {
                        "Diagnostic"
                    } else {
                        "Complet"
                    };
                    assert!(
                        sim.snapshot(&app.theme())
                            .unwrap()
                            .matches_image(target.join(format!("{edition}-{mode}-{width}")))
                            .unwrap()
                    );
                }
            }
        }
    }
}

#[test]
fn glass_previews() {
    let mut app = fixture();
    let out = std::env::var_os("SENTINEL_UI_TEST_DIR").map(PathBuf::from);
    for (state, page) in [
        ("Accueil", Page::Home),
        ("Options", Page::Home),
        ("Moniteur", Page::Monitor),
        ("Materiel", Page::Devices),
        ("Attente", Page::Home),
    ] {
        app.page = page;
        app.workspace.editor = (state == "Options").then_some(Control::Detailed);
        if state == "Attente" {
            app = App {
                appearance: Appearance::Glass,
                ..Default::default()
            };
        }
        for (w, h) in [(880, 580), (1150, 775), (1440, 900)] {
            let mut sim = iced_test::Simulator::with_size(
                iced::Settings::default(),
                iced::Size::new(w as f32, h as f32),
                app.view(),
            );
            if state == "Accueil" {
                for name in ["Actualiser le bilan", "Personnaliser", "sur 100"] {
                    let b = sim.find(name).unwrap();
                    let visible = b.visible_bounds().unwrap();
                    assert!(
                        visible.width + 0.1 >= b.bounds().width
                            && visible.height + 0.1 >= b.bounds().height
                    );
                }
                assert!(sim.find("Voir le benchmark").is_ok() != crate::store::ENABLED);
                assert_eq!(
                    sim.find("Voir les applications").is_ok(),
                    crate::store::ENABLED
                );
                for name in ["CPU", "RAM", "GPU", "Disque"] {
                    let button = sim.find(name).unwrap();
                    let visible = button.visible_bounds().unwrap();
                    assert!(visible.width + 0.1 >= button.bounds().width);
                    assert!(visible.height + 0.1 >= button.bounds().height);
                }
            }
            if state == "Attente" {
                assert!(sim.find("sur 100").is_err());
                assert!(sim.find("Aucun relevé").is_ok());
            }
            if state == "Options" {
                for name in ["Simple", "Détaillé", "Fermer", "Réinitialiser l’accueil"] {
                    let item = sim.find(name).unwrap();
                    let visible = item.visible_bounds().unwrap();
                    assert!(visible.height + 0.1 >= item.bounds().height);
                    assert!(visible.width + 0.1 >= item.bounds().width);
                }
            }
            if crate::store::ENABLED {
                for name in [
                    "Benchmark",
                    "Tout corriger",
                    "Profils",
                    "Activer les droits",
                    "Dernier WinSAT",
                ] {
                    assert!(sim.find(name).is_err(), "{name} on {state}");
                }
            }
            if let Some(dir) = &out {
                let edition = if crate::store::ENABLED {
                    "Diagnostic"
                } else {
                    "Complet"
                };
                assert!(
                    sim.snapshot(&app.theme())
                        .unwrap()
                        .matches_image(dir.join(format!("{edition}-{state}-{w}")))
                        .unwrap(),
                    "Aperçu différent : {edition} {state} {w}"
                );
            }
        }
    }
}
#[test]
fn switching_pages_keeps_the_job_and_stops_the_animation() {
    let mut app = App {
        busy: Some(Job::Overview),
        ..Default::default()
    };
    let _ = app.update(Message::Go(Page::Devices));
    assert_eq!(app.busy, Some(Job::Overview));
    let (start, offset) = app.workspace.slide.unwrap();
    assert!(offset > 0.);
    let _ = app.update(Message::Workspace(Action::Frame(start + FADE)));
    assert!(app.workspace.slide.is_none());
    app.effects.motion = false;
    let _ = app.update(Message::Go(Page::Home));
    assert!(app.workspace.slide.is_none());
}

fn send(app: &mut App, action: Action) {
    let _ = app.update(Message::Workspace(action));
}

#[test]
fn keyboard_navigation_stays_inside_the_edition_and_respects_confirmation() {
    let mut app = App::default();
    let n = crate::ui::nav_count();
    assert!(n > 2);
    send(&mut app, Action::Focus);
    for i in 0..n {
        assert_eq!(app.workspace.focus, Some(i));
        let page = crate::ui::nav_page(i).unwrap();
        assert_eq!(crate::ui::nav_index(page), i);
        assert!(!crate::store::ENABLED || crate::store::page(page));
        send(&mut app, Action::Next(false));
    }
    assert_eq!(app.workspace.focus, Some(0));
    send(&mut app, Action::Next(true));
    assert_eq!(app.workspace.focus, Some(n - 1));
    send(&mut app, Action::Escape);
    send(&mut app, Action::Enter);
    assert_eq!(app.page, Page::Home);
    send(&mut app, Action::Focus);
    send(&mut app, Action::Next(false));
    send(&mut app, Action::Enter);
    let target = crate::ui::nav_page(1).unwrap();
    assert_eq!(app.page, target);
    assert!(app.workspace.focus.is_none());
    app.confirmation = Some(Job::RepairAll { quick_scan: true });
    app.step = "Avant confirmation".into();
    app.workspace.focus = Some(0);
    let _ = app.update(Message::Appearance(Appearance::Glass));
    for action in [
        Action::Focus,
        Action::Enter,
        Action::Escape,
        Action::Configure,
    ] {
        send(&mut app, action);
    }
    assert_eq!(app.confirmation, Some(Job::RepairAll { quick_scan: true }));
    assert_eq!(app.page, target);
    assert_eq!(app.step, "Avant confirmation");
    assert!(app.workspace.focus.is_none() && app.workspace.slide.is_none());
    assert!(app.admin.is_none() && app.entries.is_empty());
}

#[test]
fn dashboard_selection_has_no_side_effects_and_resets() {
    let mut app = App::default();
    let original = app.workspace.span;
    for (metric, _) in TRACKS {
        assert_eq!(app.workspace.metric, metric);
        send(&mut app, Action::ChartKey(false, false));
    }
    send(&mut app, Action::ChartKey(false, true));
    assert_ne!(app.workspace.span, original);
    send(&mut app, Action::ChartKey(true, true));
    assert_eq!(app.workspace.span, original);
    send(&mut app, Action::Simple(true));
    assert!(!app.workspace.simple);
    send(&mut app, Action::Configure);
    send(&mut app, Action::Hints(false));
    for _ in 0..2 {
        send(&mut app, Action::Show(Widget::Monitor, false));
    }
    assert_eq!(app.workspace.hidden, [Widget::Monitor]);
    send(&mut app, Action::ChartKey(true, false));
    send(&mut app, Action::Select(Metric::Engine));
    assert_eq!(app.workspace.metric, Metric::Cpu);
    send(&mut app, Action::Simple(true));
    assert!(!app.workspace.visible(Widget::Volume) && !app.workspace.hints);
    send(&mut app, Action::Simple(false));
    assert!(app.workspace.visible(Widget::Volume));
    assert!(!app.workspace.visible(Widget::Monitor));
    send(&mut app, Action::Reset);
    assert!(app.workspace.hints && app.workspace.editor.is_none());
    assert!(Widget::ALL.iter().all(|&w| app.workspace.visible(w)));
    assert!(app.monitor.last.is_none() && !app.monitor.running());
    assert!(app.busy.is_none() && !app.programs.running() && !app.storage.running());
    assert!(app.confirmation.is_none() && app.admin.is_none() && app.entries.is_empty());
}

#[test]
fn keyboard_editor_cycles_only_shown_controls_and_stays_local() {
    let mut app = App::default();
    send(&mut app, Action::Focus);
    send(&mut app, Action::Configure);
    assert_eq!(app.workspace.editor, Some(Control::Detailed));
    assert!(app.workspace.focus.is_none());
    for &widget in Widget::ALL {
        send(&mut app, Action::Next(false));
        assert_eq!(app.workspace.editor, Some(Control::Card(widget)));
        send(&mut app, Action::Enter);
        assert!(!app.workspace.visible(widget));
    }
    send(&mut app, Action::Next(false));
    assert_eq!(app.workspace.editor, Some(Control::Hints));
    send(&mut app, Action::Enter);
    assert!(!app.workspace.hints);
    send(&mut app, Action::Next(false));
    assert_eq!(app.workspace.editor, Some(Control::Reset));
    send(&mut app, Action::Next(false));
    assert_eq!(app.workspace.editor, Some(Control::Close));
    send(&mut app, Action::Next(false));
    assert_eq!(app.workspace.editor, Some(Control::Simple));
    send(&mut app, Action::Enter);
    assert!(app.workspace.simple);
    send(&mut app, Action::Next(false));
    send(&mut app, Action::Next(false));
    assert_eq!(app.workspace.editor, Some(Control::Hints));
    send(&mut app, Action::Next(true));
    assert_eq!(app.workspace.editor, Some(Control::Detailed));
    send(&mut app, Action::Enter);
    assert!(!app.workspace.simple);
    for _ in 0..3 {
        send(&mut app, Action::Next(true));
    }
    assert_eq!(app.workspace.editor, Some(Control::Reset));
    send(&mut app, Action::Enter);
    assert!(app.workspace.hidden.is_empty() && app.workspace.hints);
    assert!(app.workspace.editor.is_none());
    assert!(app.entries.is_empty() && app.busy.is_none() && !app.monitor.running());
    assert!(app.monitor.last.is_none() && app.admin.is_none() && app.confirmation.is_none());
    assert_eq!(app.page, Page::Home);
}

#[test]
fn hidden_or_blocked_editor_does_not_receive_enter() {
    let mut app = App::default();
    send(&mut app, Action::Configure);
    send(&mut app, Action::Next(false));
    send(&mut app, Action::ChartKey(false, false));
    assert_eq!(app.workspace.metric, Metric::Cpu);
    app.confirmation = Some(Job::Overview);
    send(&mut app, Action::Enter);
    assert_eq!(app.confirmation, Some(Job::Overview));
    assert!(app.workspace.editor.is_none() && app.workspace.hidden.is_empty());
    app.confirmation = None;
    app.busy = Some(Job::Overview);
    send(&mut app, Action::Configure);
    assert!(app.workspace.editor.is_none());
    app.busy = None;
    send(&mut app, Action::Configure);
    send(&mut app, Action::Focus);
    assert!(app.workspace.editor.is_none());
    assert_eq!(app.workspace.focus, Some(0));
    send(&mut app, Action::Configure);
    send(&mut app, Action::Escape);
    assert!(app.workspace.editor.is_none() && app.workspace.focus.is_none());
    let _ = app.update(Message::Go(Page::Devices));
    send(&mut app, Action::Configure);
    assert!(app.workspace.editor.is_none());
}

#[test]
fn glass_switch_is_reversible_even_if_saving_fails() {
    let mut app = App {
        busy: Some(Job::Inventory),
        step: "Diagnostic en cours".into(),
        ..Default::default()
    };
    app.workspace.hidden.push(Widget::Volume);
    app.choose_appearance(Appearance::Glass, |_| false);
    assert!(app.appearance_unsaved);
    assert_eq!(app.appearance, Appearance::Glass);
    let mut stored = 0;
    for mode in Appearance::ALL {
        app.choose_appearance(mode, |m| {
            stored = m.code();
            true
        });
        assert_eq!(Appearance::from_code(stored), mode);
        assert!(!app.appearance_unsaved);
        assert_eq!(app.busy, Some(Job::Inventory));
        assert_eq!(app.step, "Diagnostic en cours");
        assert_eq!(app.workspace.hidden, [Widget::Volume]);
        assert!(app.admin.is_none() && app.entries.is_empty());
    }
}
