use super::*;
use lifecycle::{Edition, System};
use std::path::PathBuf;
use time::{Date, macros::date};

fn sample() -> Snapshot {
    let mut snapshot = Snapshot::default();
    snapshot.active.insert(
        123456789012345678901234567890,
        Link {
            kind: Kind::Wifi,
            speed: [866_000_000, 544_000_000],
            bytes: [4_000_000, 520_000],
            errors: [900, 0],
            discarded: [100, 0],
        },
    );
    snapshot
}

fn result(first: &Snapshot, second: &Snapshot) -> ResultSet {
    let mut out = ResultSet::default();
    compare(&mut out, first, second, Duration::from_secs(1));
    out
}

#[test]
fn short_observation_uses_deltas_not_totals_or_link_speed() {
    let first = sample();
    let mut next = sample();
    let link = next.active.values_mut().next().unwrap();
    link.bytes[0] += 1_000_000;
    link.bytes[1] += 1024;
    link.discarded[0] += 4;
    let out = result(&first, &next);
    let f = &out.findings[1];
    assert_eq!(f.level, Level::Info);
    assert!(f.detail.contains("866.0 Mbit/s / 544.0 Mbit/s"));
    assert!(f.detail.contains("8.0 Mbit/s / 8.2 kbit/s"));
    assert!(f.detail.contains("Erreurs : 0") && f.detail.contains("sans erreur : 4"));
    let json = serde_json::to_string(&out).unwrap();
    assert!(!json.contains("1234567890") && !json.contains("900"));
    next.active.values_mut().next().unwrap().errors[1] += 3;
    let alert = &result(&first, &next).findings[1];
    assert_eq!(alert.level, Level::Warning);
    assert!(alert.detail.contains("Erreurs : 3"));
}

#[test]
fn missing_and_reset_links_are_never_reported_as_good_or_as_zero_traffic() {
    let first = sample();
    let mut next = sample();
    let link = next.active.values_mut().next().unwrap();
    link.errors[0] = 1;
    link.speed = [0, u64::MAX];
    let detail = &result(&first, &next).findings[1].detail;
    assert!(detail.contains("indisponible") && detail.contains("non fournie"));
    assert!(!detail.contains("bit/s"));
    let none = Snapshot::default();
    assert_eq!(result(&first, &none).level(), Level::Warning);
    assert!(
        result(&none, &first).findings[1]
            .detail
            .contains("indisponible")
    );
    let mut out = ResultSet::default();
    compare(&mut out, &first, &first, Duration::from_secs(8));
    assert!(out.findings[1].detail.contains("indisponible"));
}

#[test]
fn bounded_output_keeps_recent_errors_first() {
    let original = sample().active.into_values().next().unwrap();
    let mut first = Snapshot::default();
    let mut next = Snapshot::default();
    for i in 1..=99 {
        first.active.insert(i, original.clone());
        next.active.insert(i, original.clone());
    }
    next.active.get_mut(&99).unwrap().errors[0] += 2;
    let out = result(&first, &next);
    assert_eq!(out.findings.len(), 18);
    assert_eq!(out.findings[1].level, Level::Warning);
    assert_eq!(count([0, 0], [u64::MAX; 2]), Some(2 * u128::from(u64::MAX)));
}

fn support(build: u32, id: &str, day: Date, revision: Option<u32>) -> ResultSet {
    let mut out = ResultSet::default();
    lifecycle::describe(
        &mut out,
        Some(System {
            build,
            revision,
            client: true,
            edition: Edition::from_id(id),
        }),
        day,
    );
    out
}

#[test]
fn shared_build_is_not_enough_to_determine_support() {
    let day = date!(2026 - 12 - 26);
    for (id, end, level) in [
        ("Professional", "13/10/2026", Level::Warning),
        ("ProfessionalEducation", "13/10/2026", Level::Warning),
        ("Education", "12/10/2027", Level::Info),
        ("EnterpriseS", "09/10/2029", Level::Info),
        ("IoTEnterpriseS", "10/10/2034", Level::Info),
    ] {
        let out = support(26100, id, day, None);
        assert!(out.findings[0].detail.contains(end), "{id}");
        assert_eq!(out.level(), level);
    }
    for (build, id) in [
        (26100, "Other/Secret"),
        (26399, "Professional"),
        (19045, "EnterpriseS"),
    ] {
        let out = support(build, id, day, None);
        assert!(out.findings[0].detail.contains("non répertoriée"));
        assert!(!out.findings[0].detail.contains("Secret"));
    }
    let mut out = ResultSet::default();
    lifecycle::describe(
        &mut out,
        Some(System {
            build: 26100,
            revision: None,
            edition: Some(Edition::Organization),
            client: false,
        }),
        day,
    );
    assert!(out.findings[0].detail.contains("hors du périmètre"));
}

#[test]
fn deadlines_and_ltsc_coverages_are_distinct() {
    for (day, word) in [
        (date!(2026 - 10 - 13), "proche"),
        (date!(2026 - 10 - 14), "dépassée"),
    ] {
        assert!(
            support(26100, "Core", day, None).findings[0]
                .detail
                .contains(word)
        );
    }
    assert!(
        support(19044, "EnterpriseS", date!(2026 - 12 - 26), None).findings[0]
            .detail
            .contains("12/01/2027")
    );
    assert!(
        support(19044, "IoTEnterpriseS", date!(2026 - 12 - 26), None).findings[0]
            .detail
            .contains("13/01/2032")
    );
}

#[test]
fn a_new_revision_never_establishes_esu_coverage() {
    for (revision, hint) in [
        (None, "indisponible"),
        (Some(6456), "antérieure"),
        (Some(6575), "au moins"),
        (Some(7943), "au moins"),
    ] {
        let out = support(19045, "Professional", date!(2026 - 12 - 26), revision);
        let esu = &out.findings[1].detail;
        assert!(esu.contains(hint) && esu.contains("non vérifiées"));
        assert!(esu.contains("12/10/2027") && esu.contains("10/10/2028"));
        assert_eq!(out.level(), Level::Warning);
    }
    assert!(
        !support(19045, "Enterprise", date!(2026 - 12 - 26), None).findings[1]
            .detail
            .contains("Particuliers")
    );
    assert_eq!(
        support(19045, "Professional", date!(2025 - 10 - 14), None)
            .findings
            .len(),
        1
    );
}

#[test]
fn both_diagnostics_are_standalone_read_only_and_rendered() {
    use crate::{
        app::{App, Message, Page},
        model::Job,
    };
    let mut app = App::default();
    app.page = Page::Diagnostics;
    for (name, job, data) in [
        (
            "Mesurer les liaisons",
            Job::Network,
            result(&sample(), &sample()),
        ),
        (
            "Vérifier le support",
            Job::Lifecycle,
            support(19045, "Professional", date!(2026 - 12 - 26), Some(7940)),
        ),
    ] {
        assert!(!job.needs_admin() && !job.confirm() && !crate::store::job(&job));
        let mut sim = iced_test::Simulator::with_size(
            iced::Settings::default(),
            iced::Size::new(1150., 1120.),
            app.view(),
        );
        sim.click(name).unwrap();
        assert!(matches!(sim.into_messages().next(),Some(Message::Request(j)) if j==job));
        app.busy = Some(job.clone());
        let _ = app.update(Message::Completed(std::sync::Arc::new(data)));
        for width in [880, 1150] {
            let mut sim = iced_test::Simulator::with_size(
                iced::Settings::default(),
                iced::Size::new(width as f32, 810.),
                app.view(),
            );
            assert!(sim.click("Tout corriger").is_err());
            let png = sim
                .snapshot(&crate::ui::palette::theme(width == 880))
                .unwrap();
            if let Some(dir) = std::env::var_os("SENTINEL_UI_TEST_DIR").map(PathBuf::from) {
                png.matches_image(dir.join(format!("{job:?}-{width}")))
                    .unwrap();
            }
        }
        let _ = app.update(Message::DiagnosticsMenu);
    }
}
