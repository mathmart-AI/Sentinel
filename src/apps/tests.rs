use super::*;
#[cfg(not(feature = "store"))]
use crate::app::Page;
use crate::app::{App, Message};
use std::sync::atomic::{AtomicBool, Ordering};

fn fixture(i: usize) -> Product {
    let mut p = Product::new(
        Identity::Desktop {
            machine: true,
            x86_view: i == 1,
            key: format!("{{00000000-0000-0000-0000-{i:012}}}"),
        },
        format!("Outil {i}"),
        "4.2".into(),
    );
    p.msi = Some([1; 32]);
    p.repair = true;
    p.remove = true;
    p.arch = if i == 1 { "x86" } else { "x64" }.into();
    p
}
fn listing(name: &str, id: &str) -> Listing {
    Listing {
        name: name.into(),
        version: "4.2".into(),
        id: id.into(),
    }
}
fn inventory() -> Inventory {
    Inventory {
        rows: vec![fixture(1), fixture(2)],
        ..Default::default()
    }
}

#[test]
fn keep_parallel_editions_contexts_and_unmatched_sources() {
    let mut items = inventory();
    let mut x64 = fixture(3);
    x64.name = "Outil 1".into();
    let mut user = fixture(1);
    let Identity::Desktop { machine, .. } = &mut user.id else {
        unreachable!()
    };
    *machine = false;
    assert!(user.request(Action::Repair).is_none());
    items.rows.extend([
        x64,
        user,
        Product::new(
            Identity::Package("app_123".into()),
            "Store App".into(),
            "4.2".into(),
        ),
    ]);
    items.combine(vec![
        listing("Outil 1", "Vendor.One"),
        listing("Outil 2", "Vendor.Two"),
        listing("Store App", "App.Store"),
    ]);
    assert_eq!(items.rows.len(), 6);
    assert_eq!(
        items
            .rows
            .iter()
            .filter(|p| p.name == "Outil 1" && p.uncertain)
            .count(),
        4
    );
    assert_eq!(items.rows.iter().filter(|p| p.winget.is_some()).count(), 3);
    assert!(
        items
            .rows
            .iter()
            .all(|p| p.source() == Source::Desktop || p.request(Action::Remove).is_none())
    );
}

#[test]
fn no_actions_from_a_name_an_unverified_id_or_a_generic_admin_request() {
    let mut p = fixture(1);
    p.msi = None;
    assert!(p.request(Action::Remove).is_none());
    for id in [
        "",
        "file.exe",
        "{00000000-0000-0000-0000-000000000000}",
        "{00000000-0000-0000-0000-00000000000G}",
        "{00000000-0000-0000-0000-000000000001} /x",
    ] {
        assert!(!valid_code(id), "{id}");
    }
    let req = fixture(1).request(Action::Remove).unwrap();
    let command = crate::model::AdminTask::Product(req);
    let frame = crate::protocol::encode(&command).unwrap();
    assert_eq!(crate::protocol::decode(&frame).unwrap(), command);
    let mut app = App::default();
    let _ = app.update(Message::Request(crate::model::Job::Admin(command)));
    assert!(app.busy.is_none() && app.confirmation.is_none());
}

#[test]
fn batch_stops_between_items_and_handles_partial_failure_and_restart() {
    let inv = inventory();
    let selection = inv.rows.iter().map(|p| p.id.clone()).collect();
    let plan = Plan::from_selection(&inv, &selection, Action::Remove).unwrap();
    let stop = AtomicBool::new(false);
    let report = execute(
        &plan,
        &stop,
        |p, _| {
            if p.name == "Outil 1" {
                return Err("Occupé".into());
            }
            Ok(("Retiré".into(), false, Some(PathBuf::from("reste"))))
        },
        &|_| {},
    );
    assert_eq!(report.lines.len(), 2);
    assert!(
        !report.lines[0].success && report.lines[1].success && report.lines[1].remainder.is_some()
    );
    let report = execute(
        &plan,
        &stop,
        |_, _| Ok(("Relance".into(), true, None)),
        &|_| {},
    );
    assert!(report.restart && report.skipped == 1);
    let report = execute(
        &plan,
        &stop,
        |_, _| {
            stop.store(true, Ordering::Release);
            Ok(("OK".into(), false, None))
        },
        &|_| {},
    );
    assert_eq!((report.lines.len(), report.skipped), (1, 1));
    assert_eq!(execute(&plan, &stop, |_, _| panic!(), &|_| {}).skipped, 2);
    for code in [1602, 1603, 1605, 1612, 1618, 1625, 123] {
        assert!(installer_result(code).is_err());
    }
    assert!(installer_result(3010).is_ok());
}

#[test]
#[cfg(not(feature = "store"))]
fn cancel_or_leave_discards_review_and_no_general_job_can_overlap() {
    let mut app = App::default();
    app.page = Page::Programs;
    app.programs.data = inventory();
    app.programs.loaded = true;
    let send = |app: &mut App, e| {
        let _ = app.update(Message::Programs(e));
    };
    send(&mut app, Event::Toggle(0, true));
    send(&mut app, Event::Review(Action::Remove));
    assert!(app.programs.plan.is_none());
    app.admin = Some(true);
    send(&mut app, Event::Review(Action::Remove));
    assert_eq!(app.programs.plan.as_ref().unwrap().rows.len(), 1);
    app.startup = crate::release::Startup::Checking;
    let _ = app.update(Message::StartupChecked(Ok(Some(crate::release::Release {
        asset_id: 1,
        version: "9.0.0".into(),
        bytes: 200_000,
        sha256: "c".repeat(64),
    }))));
    assert!(app.startup_offer().is_none());
    let _ = app.update(Message::Request(crate::model::Job::Overview));
    assert!(app.busy.is_none() && app.programs.plan.is_some());
    send(&mut app, Event::Toggle(1, true));
    assert_eq!(app.programs.selected.len(), 1);
    send(&mut app, Event::Cancel);
    assert!(app.startup_offer().is_some());
    let _ = app.update(Message::RemindLater);
    assert!(app.programs.plan.is_none() && !app.programs.running());
    send(&mut app, Event::Review(Action::Repair));
    let _ = app.update(Message::Go(Page::Home));
    send(&mut app, Event::Confirm);
    assert!(app.programs.plan.is_none() && !app.programs.running());
    app.programs.work = Some(Work::Apply);
    assert!(!app.idle());
    let _ = app.update(Message::Request(crate::model::Job::Overview));
    assert!(app.busy.is_none());
    let _ = app.update(Message::Go(Page::Updates));
    assert_eq!(app.page, Page::Updates);
    let _ = app.update(Message::Close);
    assert!(app.programs.running() && app.notice.is_some());
    let _ = app.update(Message::Go(Page::Programs));
    send(&mut app, Event::Stop);
    assert!(app.programs.stopping());
    send(
        &mut app,
        Event::Finished(Box::new(Ok(panel::Outcome::Applied(
            Report {
                restart: true,
                ..Default::default()
            },
            Ok(Inventory::default()),
        )))),
    );
    assert!(
        app.idle()
            && app.restart
            && app.programs.selected.is_empty()
            && app.programs.data.rows.is_empty()
    );
}

#[test]
fn filters_and_list_do_not_convert_an_ambiguous_source_into_a_command() {
    let mut p = Panel::default();
    p.data = inventory();
    let _ = p.update(Event::Query("X86".into()), true, false);
    assert_eq!(p.matching(), [0]);
    let _ = p.update(Event::Filter(Some(Source::Portable)), true, false);
    assert!(p.matching().is_empty());
    let mut listing = format!(
        "{:<24}{:<26}{:<12}{:<12}Source\n{}\n",
        "Nom",
        "Id",
        "Version",
        "Disponible",
        "-".repeat(80)
    );
    for (name, id, source) in [
        ("Outil 1", "Vendor.One", "winget"),
        ("Outil 2", "Vendor.Two", "other"),
        ("Outil 3", "Vendor.Three…", "winget"),
        ("Outil 4", "Vendor.4 /x", "winget"),
    ] {
        listing.push_str(&format!(
            "{name:<24}{id:<26}{:<12}{:<12}{source}\n",
            "4.2", ""
        ));
    }
    let items = parse_list(&listing);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].id, "Vendor.One");
    assert!(!known_version("inconnue"));
    assert!(!known_version("4.2…"));
}

#[test]
#[cfg(not(feature = "store"))]
fn product_previews_require_the_exact_current_selection() {
    let mut panel = Panel::default();
    panel.data = inventory();
    let send = |p: &mut Panel, msg| {
        let _ = p.update(msg, true, true);
    };
    send(&mut panel, Event::Toggle(0, true));
    send(&mut panel, Event::Review(Action::Repair));
    panel.data.rows[0].version = "5.6".into();
    send(&mut panel, Event::Confirm);
    assert!(!panel.running() && panel.error.is_some() && panel.plan.is_none());
    panel.data.rows[0].remove = false;
    assert!(!panel.permitted(Action::Remove));
    send(&mut panel, Event::Review(Action::Remove));
    assert!(panel.plan.is_none());
}

#[test]
#[cfg(not(feature = "store"))]
fn application_controls_render_at_minimum_size_and_confirm_explicitly() {
    let mut app = App::default();
    app.page = Page::Programs;
    app.admin = Some(true);
    app.programs.data = inventory();
    app.programs.loaded = true;
    app.programs.data.rows[0].name = "Application de démonstration".into();
    app.programs.data.rows[0].publisher = "Éditeur de test".into();
    app.programs.data.rows[0].location = Some(PathBuf::from(r"C:\Program Files (x86)\Exemple"));
    app.programs.data.rows[0].size = Size::Estimated(123_456_789);
    app.programs.data.rows[0].reason = "Windows Installer · produit machine vérifié.";
    let _ = app.update(Message::Programs(Event::Toggle(0, true)));
    let capture = |app: &App, file: &str, button: &str| {
        let mut sim = iced_test::Simulator::with_size(
            iced::Settings::default(),
            iced::Size::new(880., 580.),
            app.view(),
        );
        let img = sim.snapshot(&crate::ui::theme()).unwrap();
        if let Some(dir) = std::env::var_os("SENTINEL_UI_TEST_DIR") {
            img.matches_image(PathBuf::from(dir).join(file)).unwrap();
        }
        sim.click(button).unwrap();
        sim.into_messages().next().unwrap()
    };
    let event = capture(&app, "Inventory-880", "Désinstaller…");
    assert!(matches!(
        event,
        Message::Programs(Event::Review(Action::Remove))
    ));
    let _ = app.update(event);
    assert!(app.programs.plan.is_some() && !app.programs.running());
    let event = capture(&app, "Review-880", "Annuler");
    let _ = app.update(event);
    assert!(app.programs.plan.is_none() && !app.programs.running());
}

#[test]
#[cfg(not(feature = "store"))]
fn application_history_keeps_outcomes_but_not_paths_or_replayable_actions() {
    let mut app = App::default();
    app.programs.work = Some(Work::Apply);
    app.page = Page::History;
    let report = Report {
        action: Some(Action::Remove),
        lines: vec![Line {
            name: "Nom local témoin".into(),
            message: "Retrait confirmé.".into(),
            success: true,
            remainder: Some(PathBuf::from(r"C:\Program Files\PrivateFolder")),
        }],
        skipped: 1,
        trace: Some("operation-12345678901234567890123.log".into()),
        ..Default::default()
    };
    let _ = app.update(Message::Programs(Event::Finished(Box::new(Ok(
        panel::Outcome::Applied(report, Ok(Inventory::default())),
    )))));
    let entry = app.entries.first().unwrap();
    assert_eq!(entry.status, crate::model::Level::Warning);
    assert_eq!(entry.task, "Désinstallation des applications");
    assert!(entry.text().contains("Nom local témoin"));
    assert!(entry.text().contains("opération(s) non lancée(s)"));
    assert!(!entry.text().contains("PrivateFolder"));
    assert!(entry.details.iter().all(|d| d.follow_up.is_none()));
    let export = crate::support::Preview::from_entry(entry);
    assert!(export.text().contains("Catégorie : Applications"));
    assert!(!export.text().contains("Nom local témoin"));
    assert!(!export.text().contains("PrivateFolder"));
}

#[test]
fn compatible_filter_preserves_selection_and_winget_includes_associations() {
    let mut p = Panel::default();
    p.data = inventory();
    p.data.rows[0].msi = None;
    p.data.combine(vec![listing("Outil 1", "Vendor.One")]);
    let send = |p: &mut Panel, msg| {
        let _ = p.update(msg, true, true);
    };
    send(&mut p, Event::Toggle(1, true));
    send(&mut p, Event::Filter(Some(Source::Winget)));
    assert_eq!(p.matching(), [0]);
    send(&mut p, Event::Compatible(true));
    assert!(p.matching().is_empty());
    send(&mut p, Event::Filter(None));
    assert_eq!(p.matching(), [1]);
    assert_eq!(p.selected.len(), 1);
    p.invalidate();
    assert!(p.selected.is_empty() && !p.loaded);
}

#[test]
#[cfg(not(feature = "store"))]
fn sort_and_review_selected_products_across_pages() {
    let mut p = Panel::default();
    p.data.rows = (1..=16).map(fixture).collect();
    p.data.rows[1].size = Size::Estimated(1024);
    p.data.rows[14].size = Size::Folder {
        bytes: 5000,
        allocated: 8192,
        partial: false,
    };
    let send = |p: &mut Panel, msg| {
        let _ = p.update(msg, true, true);
    };
    send(&mut p, Event::Toggle(0, true));
    send(&mut p, Event::Page(1));
    send(&mut p, Event::Toggle(14, true));
    send(&mut p, Event::BySize(true));
    assert_eq!(p.page, 0);
    assert_eq!(&p.matching()[..2], &[14, 1]);
    send(&mut p, Event::SelectedOnly(true));
    assert_eq!(p.matching(), [14, 0]);
    send(&mut p, Event::Query("Outil 15".into()));
    assert_eq!(p.matching(), [14]);
    send(&mut p, Event::Review(Action::Remove));
    assert_eq!(p.plan.as_ref().unwrap().rows.len(), 2);
    send(&mut p, Event::Cancel);
    send(&mut p, Event::Clear);
    assert!(!p.selected_only && p.selected.is_empty());
}
