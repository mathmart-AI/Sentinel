use super::*;
use std::sync::Arc;

fn fixture() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    #[cfg(unix)]
    let path = dir.path().canonicalize().unwrap();
    #[cfg(windows)]
    let path = dir.path().to_path_buf();
    (dir, path)
}

fn measure(path: &Path) -> Tree {
    scan(path.to_owned(), &Control::default(), |_| {}).unwrap()
}

fn find(tree: &Tree, name: &str) -> usize {
    tree.nodes.iter().position(|n| n.name == name).unwrap()
}

#[test]
fn nested_tree_sorted_allocated_and_hardlinks_count_once() {
    let (_temp, root) = fixture();
    fs::create_dir_all(root.join("Sous dossier/深い")).unwrap();
    fs::write(root.join("Sous dossier/深い/jeu.iso"), [7; 15_623]).unwrap();
    fs::write(root.join("copie"), [7; 31]).unwrap();
    fs::hard_link(root.join("copie"), root.join("alias")).unwrap();
    fs::write(root.join("vide"), []).unwrap();
    let tree = measure(&root);
    let first = tree.children(0)[0];
    assert_eq!(tree.path(first), root.join("Sous dossier"));
    assert_eq!(tree.nodes[0].size.files, 3);
    assert_eq!(tree.nodes[0].size.bytes, 15_654);
    assert!(tree.nodes[0].size.allocated > 0);
    assert_eq!(tree.skipped.aliases, 1);
    assert!(!tree.skipped.partial());
    assert_eq!(tree.range(first).len(), 3);
    assert_eq!(
        tree.path(find(&tree, "jeu.iso")),
        root.join("Sous dossier/深い/jeu.iso")
    );
    assert_eq!(tree.children(0).len(), 3);
}

#[test]
fn rejects_relative_parent_missing_and_non_folder_paths() {
    let (_temp, root) = fixture();
    fs::write(root.join("file"), b"").unwrap();
    for path in [
        PathBuf::from("relative"),
        root.join(".."),
        root.join("absent"),
        root.join("file"),
    ] {
        assert!(scan(path, &Control::default(), |_| {}).is_err());
    }
}

#[cfg(unix)]
#[test]
fn skips_symlinks_and_refuses_a_redirected_parent() {
    use std::os::unix::fs::symlink;
    let (_temp, root) = fixture();
    fs::create_dir(root.join("real")).unwrap();
    fs::write(root.join("real/a"), b"data").unwrap();
    symlink(&root, root.join("loop")).unwrap();
    symlink(root.join("real/a"), root.join("file")).unwrap();
    let tree = measure(&root);
    assert_eq!(tree.skipped.excluded, 2);
    assert_eq!(tree.nodes[0].size.bytes, 4);
    assert!(scan(root.join("loop/real"), &Control::default(), |_| {}).is_err());
}

#[test]
fn stop_unblocks_paused_worker_and_returns_partial_counts() {
    let (_temp, root) = fixture();
    fs::write(root.join("file"), b"hello").unwrap();
    let signal = Arc::new(Control::default());
    signal.pause(true);
    let (tx, rx) = std::sync::mpsc::channel();
    let control = signal.clone();
    let handle =
        std::thread::spawn(move || scan(root, &control, |_| tx.send(()).unwrap()).unwrap());
    rx.recv_timeout(Duration::from_secs(5)).unwrap();
    signal.stop();
    let tree = handle.join().unwrap();
    assert_eq!(tree.nodes.len(), 1);
    assert!(tree.skipped.cancelled && tree.skipped.partial());
    assert_eq!(tree.range(0), 0..1);
}

#[test]
fn bounded_inventory_finishes_every_open_folder() {
    let (_temp, root) = fixture();
    fs::create_dir(root.join("set")).unwrap();
    for n in 0..8 {
        fs::write(root.join("set").join(n.to_string()), b"data").unwrap();
    }
    let tree = scan::inventory(root, &Control::default(), |_| {}, 5).unwrap();
    assert!(tree.skipped.limited);
    assert_eq!(tree.nodes[0].size.bytes, 12);
    assert_eq!(tree.nodes[1].size.bytes, 12);
    assert_eq!(tree.range(1), 1..5);
}

#[test]
fn duplicates_verify_content_and_skip_files_changed_since_inventory() {
    let (_temp, root) = fixture();
    let mut bytes = vec![4u8; 256 * 1024 + 15];
    for name in ["a", "b", "replaced", "c"] {
        fs::write(root.join(name), &bytes).unwrap();
    }
    *bytes.last_mut().unwrap() = 0;
    fs::write(root.join("different"), &bytes).unwrap();
    fs::write(root.join("empty-a"), []).unwrap();
    fs::write(root.join("empty-b"), []).unwrap();
    let tree = measure(&root);
    fs::rename(root.join("replaced"), root.join("old")).unwrap();
    fs::write(root.join("replaced"), &bytes).unwrap();
    let report = tree.duplicates(0, &Control::default(), |_| {});
    assert_eq!(report.groups.len(), 1);
    assert_eq!(report.groups[0].len(), 3);
    assert_eq!(report.extra_bytes, 2 * bytes.len() as u64);
    assert_eq!(report.skipped, 1);
    assert!(!report.cancelled);
    for name in ["a", "b", "c"] {
        assert!(report.groups[0].contains(&find(&tree, name)));
    }
    let control = Control::default();
    control.stop();
    assert!(tree.duplicates(0, &control, |_| {}).cancelled);
}

#[test]
fn photos_require_same_root_and_reveal_additions_changes_and_removals() {
    let (_temp, root) = fixture();
    fs::create_dir(root.join("dir")).unwrap();
    fs::write(root.join("dir/a"), b"12").unwrap();
    fs::write(root.join("old"), b"xyz").unwrap();
    let before = measure(&root);
    fs::rename(root.join("old"), root.join("new")).unwrap();
    fs::write(root.join("dir/a"), b"123456789").unwrap();
    let mut after = measure(&root);
    let before = before.snapshot().unwrap();
    let diff = after.snapshot().unwrap().difference(&before).unwrap();
    assert_eq!(diff.count, 3);
    assert_eq!(diff.changes[0].name, "dir");
    assert_eq!(diff.changes[0].before, 2);
    assert_eq!(diff.changes[0].after, 9);
    assert!(
        measure(&root.join("dir"))
            .snapshot()
            .unwrap()
            .difference(&before)
            .is_none()
    );
    after.skipped.cancelled = true;
    assert!(after.snapshot().is_none());
}

#[test]
fn storage_navigation_pause_and_reentry_are_independent_of_admin_jobs() {
    use crate::app::{App, Message as AppMessage, Page};
    let mut app = App::default();
    let mut ui = iced_test::simulator(app.view());
    ui.click("Stockage").unwrap();
    for message in ui.into_messages() {
        let _ = app.update(message);
    }
    assert_eq!(app.page, Page::Storage);
    assert!(!app.storage.running());
    app.storage.work = Some(Work::Scan);
    let _ = app.update(AppMessage::Storage(Message::Pause));
    let _ = app.update(AppMessage::Go(Page::Home));
    assert!(app.storage.paused && app.storage.running());
    assert!(app.busy.is_none());
    let _ = app.update(AppMessage::Go(Page::Storage));
    let _ = app.update(AppMessage::Storage(Message::Stop));
    assert!(!app.storage.paused && app.storage.stopping());
    let _ = app.update(AppMessage::Storage(Message::Finish(Err(
        "Interrompue".into()
    ))));
    assert!(!app.storage.running());
}

#[test]
fn storage_render_with_real_inventory_at_both_sizes() {
    use crate::app::{App, Page};
    let (_temp, root) = fixture();
    for (name, len) in [
        ("Jeux", 5200),
        ("Images", 1970),
        ("Documents", 880),
        ("Projets", 1543),
        ("Divers", 342),
    ] {
        fs::create_dir(root.join(name)).unwrap();
        fs::write(root.join(name).join("Fichier.bin"), vec![1; len]).unwrap();
    }
    fs::write(root.join("archive du mois.zip"), vec![2; 1543]).unwrap();
    let mut tree = measure(&root);
    tree.root = PathBuf::from(r"D:\Bibliothèque");
    let mut app = App::default();
    app.page = Page::Storage;
    if !crate::store::ENABLED {
        app.admin = Some(true);
    }
    let p = &mut app.storage;
    p.input = tree.root.display().to_string();
    p.volumes = vec![
        Volume {
            root: PathBuf::from(r"C:\"),
            total: 512 << 30,
            free: 33 << 30,
        },
        Volume {
            root: PathBuf::from(r"D:\"),
            total: 1024 << 30,
            free: 300 << 30,
        },
    ];
    p.tree = Some(Arc::new(tree));
    if let Some(dir) = std::env::var_os("SENTINEL_STORE_IMAGES")
        && crate::store::ENABLED
    {
        let mut sim = iced_test::Simulator::with_size(
            iced::Settings::default(),
            iced::Size::new(1440., 900.),
            app.view(),
        );
        assert!(
            sim.snapshot(&crate::ui::theme())
                .unwrap()
                .matches_image(PathBuf::from(dir).join("Storage"))
                .unwrap()
        );
    }
    for tab in [Tab::Folders, Tab::Largest, Tab::Changes, Tab::Duplicates] {
        app.storage.tab = tab;
        for (w, h) in [(880, 580), (1150, 775)] {
            let mut sim = iced_test::Simulator::with_size(
                iced::Settings::default(),
                iced::Size::new(w as f32, h as f32),
                app.view(),
            );
            for (dark, suffix) in [(false, ""), (true, "-dark")] {
                let png = sim.snapshot(&crate::ui::palette::theme(dark)).unwrap();
                if let Some(dir) = std::env::var_os("SENTINEL_UI_TEST_DIR") {
                    png.matches_image(
                        PathBuf::from(dir).join(format!("Storage-{tab:?}-{w}{suffix}")),
                    )
                    .unwrap();
                }
            }
        }
    }
}

fn deliver(app: &mut crate::app::App, task: iced::Task<crate::app::Message>) {
    use iced::futures::{StreamExt, executor::block_on};
    use iced_test::runtime::{Action, task};
    let mut actions = task::into_stream(task).unwrap();
    while let Some(action) = block_on(actions.next()) {
        if let Action::Output(event) = action {
            let _ = app.update(event);
        }
    }
}

#[test]
fn worker_result_survives_navigation_and_an_interrupted_scan_keeps_the_baseline() {
    use crate::app::{App, Message as Event, Page};
    let (_temp, root) = fixture();
    fs::write(root.join("x"), b"1234").unwrap();
    let mut app = App::default();
    let _ = app.update(Event::Go(Page::Storage));
    let _ = app.update(Event::Storage(Message::Path(root.display().to_string())));
    let task = app.update(Event::Storage(Message::Scan));
    assert_eq!(app.storage.work, Some(Work::Scan));
    let other = if crate::store::ENABLED {
        Page::Devices
    } else {
        Page::History
    };
    let _ = app.update(Event::Go(other));
    let _ = app.update(Event::Request(crate::model::Job::Overview));
    assert!(app.busy.is_none() && app.notice.is_some());
    deliver(&mut app, task);
    assert_eq!(app.page, other);
    assert!(!app.storage.running());
    assert_eq!(app.storage.tree.as_ref().unwrap().nodes[0].size.bytes, 4);
    let _ = app.update(Event::Go(Page::Storage));
    let task = app.update(Event::Storage(Message::Scan));
    let _ = app.update(Event::Storage(Message::Pause));
    let _ = app.update(Event::Storage(Message::Stop));
    deliver(&mut app, task);
    assert!(!app.storage.running());
    fs::write(root.join("x"), b"1234567").unwrap();
    let task = app.update(Event::Storage(Message::Scan));
    deliver(&mut app, task);
    let diff = app.storage.changes.as_ref().unwrap();
    assert_eq!(diff.total_before.bytes, 4);
    assert_eq!(diff.changes[0].after, 7);
    let task = app.update(Event::Storage(Message::Tab(Tab::Largest)));
    deliver(&mut app, task);
    assert_eq!(app.storage.largest.len(), 1);
    let _ = app.update(Event::Storage(Message::Tab(Tab::Duplicates)));
    let task = app.update(Event::Storage(Message::Compare));
    deliver(&mut app, task);
    assert!(app.storage.matches.as_ref().unwrap().groups.is_empty());
}
