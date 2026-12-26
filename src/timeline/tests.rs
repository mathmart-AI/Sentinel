use super::*;

#[test]
fn no_data_no_export() {
    assert!(crate::support::Preview::from_period(&Timeline::default(), &[]).is_none());
}

use crate::{
    app::{App, Message, Page},
    model::ResultSet,
    support::Preview,
};

fn report(when: OffsetDateTime, title: &str, status: Level) -> Entry {
    let mut e = Entry::from_result(title, &ResultSet::default());
    e.when = when;
    e.status = status;
    e
}
fn event(when: OffsetDateTime, provider: &str, level: u8) -> Record {
    Record {
        when,
        provider: provider.into(),
        level,
        id: 7742,
    }
}

#[test]
fn sort_instants_not_local_times_keep_stable_detail_ids_and_reset_page() {
    let now = time::macros::datetime!(2026-10-25 03:00 UTC);
    let list = [
        report(
            now - Duration::days(1),
            "Session de jeu temporaire",
            Level::Info,
        ),
        report(
            time::macros::datetime!(2026-10-25 02:40 +02:00),
            "Tout mettre à jour",
            Level::Error,
        ),
        report(
            time::macros::datetime!(2026-10-25 02:10 +01:00),
            "Jeu",
            Level::Ok,
        ),
        report(now + Duration::minutes(1), "Bilan du PC", Level::Critical),
        report(
            now - Duration::days(8),
            "Session de jeu temporaire",
            Level::Warning,
        ),
    ];
    let mut t = Timeline {
        page: usize::MAX,
        span: Span::Day,
        ..Default::default()
    };
    let w = t.window(&list, now);
    assert_eq!((w.page, w.rows.len()), (0, 3));
    assert!(matches!(w.rows[0].origin, Origin::Report(2, _)));
    assert!(matches!(w.rows[1].origin, Origin::Report(1, _)));
    let _ = t.update(Action::Filter(Some(Topic::Updates)));
    assert_eq!(t.page, 0);
    assert_eq!(t.window(&list, now).rows.len(), 1);
    let _ = t.update(Action::Filter(None));
    let _ = t.update(Action::Warnings(true));
    assert_eq!(t.window(&list, now).rows[0].topic, Topic::Updates);
    assert_eq!(t.window(&list, now).rows.len(), 1);
}

#[test]
fn missing_source_truncation_and_invalid_clocks_are_independent() {
    let now = OffsetDateTime::now_utc();
    let events = Events::collect(now, |log| match log {
        Log::System => Some(vec![
            event(now, "disk", 3),
            event(now, "Microsoft-Windows-Kernel-PnP", 2),
            event(now + Duration::seconds(1), "disk", 1),
            event(now - Duration::days(8), "disk", 1),
        ]),
        Log::Apps => Some(vec![event(now, "x\u{202e}exe", 2)]),
        Log::Pnp => None,
        Log::Updates => Some(vec![event(now, "Client", 4); LIMIT + 1]),
    });
    assert_eq!(events.records.len(), LIMIT + 3);
    assert_eq!(events.missing, [Log::Pnp]);
    assert_eq!(events.truncated, [Log::Updates]);
    assert_eq!(events.ignored, 2);
    assert_eq!(events.records[0].topic, Topic::Storage);
    assert_eq!(events.records[1].topic, Topic::Devices);
    assert!(!events.records[2].provider.contains("exe"));
    let t = Timeline {
        loaded: Some(Arc::new(events)),
        page: usize::MAX,
        ..Default::default()
    };
    assert_eq!(t.window(&[], now).page, (LIMIT + 2) / PAGE);
}

#[test]
fn export_is_a_frozen_count_of_every_filtered_page_without_private_fields() {
    use std::io::Read;
    let now = OffsetDateTime::now_utc() - Duration::minutes(1);
    let sample = r"C:\Users\Jean\my-secret.exe";
    let reports = [
        report(now, sample, Level::Error),
        report(now - Duration::days(2), "Jeu", Level::Critical),
    ];
    let mut t = Timeline {
        span: Span::Day,
        loaded: Some(Arc::new(Events::collect(now, |log| {
            Some(if log == Log::Apps {
                vec![event(now, sample, 2); PAGE + 1]
            } else {
                Vec::new()
            })
        }))),
        ..Default::default()
    };
    t.storage.push_back(Measurement {
        when: now,
        size: 777888999,
        files: 31415,
        partial: true,
        before: None,
    });
    let preview = Preview::from_period(&t, &reports).unwrap();
    assert!(
        preview
            .text()
            .contains(&format!("Observations : {}", PAGE + 3))
    );
    for secret in [
        "Jean",
        "private",
        "my-secret",
        "777888999",
        "31415",
        "7742",
        "Jeu",
        "Profils",
    ] {
        assert!(!preview.text().contains(secret));
    }
    t.filter = Some(Topic::Windows);
    let second = Preview::from_period(&t, &reports).unwrap();
    assert!(
        second
            .text()
            .contains(&format!("Observations : {}", PAGE + 1))
    );
    assert!(!second.text().contains("Mesure · "));
    let dir = tempfile::tempdir().unwrap();
    #[cfg(unix)]
    let path = dir.path().canonicalize().unwrap();
    #[cfg(windows)]
    let path = dir.path().to_path_buf();
    let saved = preview.save(&path).unwrap();
    let mut archive = zip::ZipArchive::new(std::fs::File::open(saved).unwrap()).unwrap();
    assert_eq!(archive.len(), 1);
    let mut text = String::new();
    archive
        .by_name("diagnostic.txt")
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    assert_eq!(text, preview.text());
}

#[test]
fn timeline_view_survives_navigation_and_renders_in_both_themes() {
    let mut a = App::default();
    let now = OffsetDateTime::now_utc() - Duration::minutes(5);
    let _ = a.update(Message::Timeline(Action::Fetch));
    assert!(!a.timeline.reading);
    let _ = a.update(Message::Go(Page::History));
    let _ = a.update(Message::Timeline(Action::Toggle));
    let _ = a.update(Message::Timeline(Action::Fetch));
    assert!(a.timeline.reading);
    let _ = a.update(Message::Go(Page::Home));
    let events = Events::collect(now, |log| match log {
        Log::System => Some(vec![event(
            now - Duration::minutes(12),
            "Microsoft-Windows-Kernel-PnP",
            3,
        )]),
        Log::Pnp => None,
        _ => Some(vec![]),
    });
    let _ = a.update(Message::Timeline(Action::Received(Some(Arc::new(events)))));
    assert_eq!(a.page, Page::Home);
    let _ = a.update(Message::Go(Page::History));
    a.entries
        .push(report(now, "Session de jeu temporaire", Level::Ok));
    a.timeline.storage.push_back(Measurement {
        when: now - Duration::hours(2),
        size: 11_000_000_000,
        files: 1340,
        partial: false,
        before: Some(12_000_000_000),
    });
    for (w, h) in [(880, 580), (1150, 1150)] {
        let _ = a.update(Message::Timeline(Action::Filter(None)));
        let mut sim = iced_test::Simulator::with_size(
            iced::Settings::default(),
            iced::Size::new(w as f32, h as f32),
            a.view(),
        );
        sim.find("Chronologie locale").unwrap();
        sim.find("Indisponibles : Configuration PnP").unwrap();
        if let Some(dir) = std::env::var_os("SENTINEL_UI_TEST_DIR").map(std::path::PathBuf::from) {
            for dark in [true, false] {
                assert!(
                    sim.snapshot(&crate::ui::palette::theme(dark))
                        .unwrap()
                        .matches_image(dir.join(format!("timeline-{w}-{dark}")))
                        .unwrap()
                );
            }
        }
        sim.click("Pilotes").unwrap();
        for m in sim.into_messages() {
            let _ = a.update(m);
        }
        assert_eq!(a.timeline.filter, Some(Topic::Devices));
    }
}

#[test]
fn incident_shows_nearby_changes_across_categories_but_not_future_or_out_of_span() {
    let now = OffsetDateTime::now_utc();
    let at = now - Duration::hours(1);
    let list = [
        report(at - Duration::minutes(30), "Jeu", Level::Ok),
        report(
            at + Duration::minutes(30),
            "Tout mettre à jour",
            Level::Info,
        ),
        report(
            at - Duration::minutes(31),
            "Session de jeu temporaire",
            Level::Info,
        ),
        report(
            at + Duration::minutes(31),
            "Tout mettre à jour",
            Level::Warning,
        ),
    ];
    let mut t = Timeline {
        filter: Some(Topic::Devices),
        warnings: true,
        ..Default::default()
    };
    let _ = t.update(Action::Around(Some(at)));
    let w = t.window(&list, now);
    assert_eq!(w.rows.len(), 2);
    assert_eq!(w.rows[0].when, at + Duration::minutes(30));
    assert_eq!(w.rows[1].when, at - Duration::minutes(30));
    let _ = t.update(Action::Span(Span::Day));
    assert!(t.around.is_none());
    assert_eq!(t.window(&list, now).rows.len(), 4);
}

#[test]
fn only_keep_bounded_measures_from_completed_scans_and_never_any_path() {
    let now = std::time::SystemTime::now();
    use crate::storage::{Counts, Identity, Node, Skipped, Tree};
    let mut tree = Tree {
        root: "private".into(),
        nodes: vec![Node {
            name: "private".into(),
            parent: 0,
            size: Counts {
                files: 3,
                bytes: 421,
                allocated: 1000,
            },
            id: Identity(1, 1),
            modified: now,
            folder: None,
        }],
        skipped: Skipped {
            cancelled: true,
            ..Default::default()
        },
        at: now,
        elapsed: Default::default(),
    };
    let mut t = Timeline::default();
    t.remember_scan(&tree, None);
    assert!(t.storage.is_empty());
    tree.skipped.cancelled = false;
    tree.skipped.denied = 1;
    for _ in 0..40 {
        t.remember_scan(&tree, None);
    }
    assert_eq!(t.storage.len(), 30);
    assert!(t.storage[0].partial);
    assert_eq!((t.storage[0].size, t.storage[0].files), (421, 3));
    assert!(!format!("{:?}", t.storage[0]).contains("private"));
}
