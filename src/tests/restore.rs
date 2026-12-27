use super::*;
use crate::{
    preferences::{self, Setting},
    startup::{Source, State},
};

fn center() -> App {
    let mut app = demo_app();
    app.page = Page::Profiles;
    app.show_backups = true;
    app.profile = Some(Profile::Restore);
    let mut mock = Mock::default();
    apply_to(&mut mock, Profile::Gaming).unwrap();
    app.environment = Some(mock.state);
    let startup = &mut app.startup_report.as_mut().unwrap().items[0];
    startup.state = State::Disabled;
    startup.change.as_mut().unwrap().restore = true;
    app.preferences = vec![
        preferences::State {
            current: Some(0),
            backup: Some(preferences::Backup(Some(1))),
        }
        .plan(Setting::Extensions)
        .unwrap()
        .unwrap(),
    ];
    app
}

fn actions(app: &App) -> [Job; 3] {
    [
        Job::Apply(Box::new(
            app.environment
                .as_ref()
                .unwrap()
                .plan(Profile::Restore)
                .unwrap(),
        )),
        Job::Preference(app.preferences[0]),
        Job::ChangeStartup(
            app.startup_report
                .as_ref()
                .unwrap()
                .restorable()
                .next()
                .unwrap()
                .1
                .clone(),
        ),
    ]
}

#[test]
fn preview_then_cancel_leaves_all_three_backups_available() {
    let mut app = center();
    let initial = actions(&app);
    for job in &initial {
        assert!(job.confirm() && !job.direct() && !job.needs_admin());
        assert!(app.validate(job).is_ok());
        let _ = app.update(Message::Request(job.clone()));
        assert_eq!(app.confirmation.as_ref(), Some(job));
        let _ = app.update(Message::Cancel);
        assert!(app.confirmation.is_none() && app.busy.is_none());
        assert_eq!(actions(&app), initial);
    }
}

#[test]
fn changed_or_unsupported_backup_cannot_be_confirmed() {
    let mut app = center();
    let [profile, preference, startup] = actions(&app);
    app.environment.as_mut().unwrap().machine = "other".into();
    assert!(app.validate(&profile).is_err());
    app.preferences[0].before.backup = None;
    assert!(app.validate(&preference).is_err());
    assert!(app.validate(&Job::Preference(app.preferences[0])).is_err());
    let report = app.startup_report.as_mut().unwrap();
    report.items[0].source = Source::Machine;
    assert_eq!(report.restorable().count(), 0);
    assert!(app.validate(&startup).is_err());
    let item = &mut app.startup_report.as_mut().unwrap().items[0];
    item.source = Source::Account;
    item.review = Some("Avis requis");
    assert!(app.validate(&startup).is_err());
    let item = &mut app.startup_report.as_mut().unwrap().items[0];
    item.review = None;
    item.change.as_mut().unwrap().stamp[3] = 90;
    assert!(app.validate(&startup).is_err());
    let item = &mut app.startup_report.as_mut().unwrap().items[0];
    item.change.as_mut().unwrap().restore = false;
    item.state = State::Enabled;
    let disable = Job::ChangeStartup(item.change.clone().unwrap());
    assert!(app.validate(&disable).is_err());
    let other = environment().plan(Profile::Gaming).unwrap();
    app.environment = Some(environment());
    app.profile = Some(Profile::Gaming);
    assert!(app.validate(&Job::Apply(Box::new(other))).is_err());
}

#[test]
fn inventory_is_transient_and_does_not_export_settings() {
    let mut app = center();
    let previous = app.entries.len();
    assert!(app.validate(&Job::ReadBackups).is_ok());
    let result = ResultSet {
        environment: app.environment.take(),
        startup_report: app.startup_report.take(),
        preferences: std::mem::take(&mut app.preferences),
        ..Default::default()
    };
    assert_eq!(
        serde_json::to_string(&result).unwrap(),
        serde_json::to_string(&ResultSet::default()).unwrap()
    );
    app.busy = Some(Job::ReadBackups);
    let _ = app.update(Message::Completed(std::sync::Arc::new(result)));
    assert_eq!(app.entries.len(), previous);
    assert!(app.idle() && app.in_backups());
    assert_eq!(actions(&app), actions(&center()));
    let _ = app.update(Message::Backups);
    assert!(app.validate(&Job::ReadBackups).is_err());
    assert!(!app.in_backups());
}

#[test]
fn restore_ui_separates_preview_and_execution() {
    let mut app = center();
    for width in [880, 1150] {
        let mut sim = iced_test::Simulator::with_size(
            iced::Settings::default(),
            iced::Size::new(width as f32, 1160.),
            app.view(),
        );
        for dark in [false, true] {
            let png = sim.snapshot(&crate::ui::palette::theme(dark)).unwrap();
            if let Some(dir) = std::env::var_os("SENTINEL_UI_TEST_DIR").map(PathBuf::from) {
                png.matches_image(dir.join(format!("restore-{width}-{dark}")))
                    .unwrap();
            }
        }
    }
    for (label, job) in ["Aperçu du profil", "Aperçu", "Voir l’aperçu"]
        .into_iter()
        .zip(actions(&app))
    {
        let mut sim = iced_test::Simulator::with_size(
            iced::Settings::default(),
            iced::Size::new(1150., 1450.),
            app.view(),
        );
        sim.click(label).unwrap();
        for msg in sim.into_messages().collect::<Vec<_>>() {
            let _ = app.update(msg);
        }
        assert_eq!(app.confirmation, Some(job));
        let _ = app.update(Message::Cancel);
        assert!(app.idle());
    }
}
