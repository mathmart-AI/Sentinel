use super::*;
use crate::{
    app::{App, Message as Action, Page},
    storage::Message,
};
use std::sync::Arc;

struct Fixture {
    _tmp: tempfile::TempDir,
    roots: Roots,
    game: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().canonicalize().unwrap();
        #[cfg(windows)]
        let path = PathBuf::from(path.to_str().unwrap().trim_start_matches(r"\\?\"));
        let roots = Roots {
            local: path.join("Local"),
            saved: Some(path.join("Saved Games")),
            games: Some(path.join("My Games")),
        };
        let game = roots.saved.as_ref().unwrap().join("Galaxie").join("Saves");
        fs::create_dir_all(&game).unwrap();
        fs::create_dir(&roots.local).unwrap();
        fs::write(game.join("Partie 1.sav"), b"debut").unwrap();
        fs::write(game.join("Route étoilée.SAVE"), b"fin").unwrap();
        Self {
            _tmp: tmp,
            roots,
            game,
        }
    }

    fn preview(&self) -> Plan {
        Plan::at(
            &self.roots,
            self.game.clone(),
            None,
            Mode::Backup,
            &Control::default(),
            &|_| {},
        )
        .unwrap()
    }
    fn backup(&self) -> PathBuf {
        self.preview().copy_at(&self.roots, &|_| {}).unwrap()
    }
    fn restore(&self, source: &Path, compare: bool) -> Result<Plan, String> {
        Plan::at(
            &self.roots,
            source.to_owned(),
            compare.then(|| self.game.clone()),
            Mode::Restore,
            &Control::default(),
            &|_| {},
        )
    }
}

#[test]
fn only_direct_recognised_saves_are_backed_up_and_verified() {
    let f = Fixture::new();
    fs::create_dir(f.game.join("Mods")).unwrap();
    fs::write(f.game.join("Mods/nested.sav"), b"nested").unwrap();
    fs::write(f.game.join("ignore.sav.exe"), b"ignore").unwrap();
    fs::write(f.game.join("prefs.ini"), b"settings").unwrap();
    let plan = f.preview();
    assert_eq!(
        (plan.files().len(), plan.bytes(), plan.ignored()),
        (2, 8, 3)
    );
    assert!(list_at(&f.roots).unwrap().is_empty());
    assert!(!plan.target.exists());
    let saved = plan.copy_at(&f.roots, &|_| {}).unwrap();
    assert_eq!(copy_name(&saved), Some("Galaxie"));
    let another = f.roots.saved.as_ref().unwrap().join("Une autre galaxie");
    fs::create_dir(&another).unwrap();
    assert!(
        Plan::at(
            &f.roots,
            saved.clone(),
            Some(another),
            Mode::Restore,
            &Control::default(),
            &|_| {}
        )
        .is_err()
    );
    assert_eq!(list_at(&f.roots).unwrap()[0].path, saved);
    assert_eq!(fs::read_dir(&saved).unwrap().count(), 3);
    let meta = fs::read_to_string(saved.join(MANIFEST)).unwrap();
    assert!(!meta.contains(f.game.to_str().unwrap()));
    assert_eq!(fs::read(saved.join("Partie 1.sav")).unwrap(), b"debut");
    assert_eq!(fs::read(f.game.join("ignore.sav.exe")).unwrap(), b"ignore");
    assert!(f.restore(&saved, false).is_ok());
}

#[test]
fn restoration_is_separate_even_with_conflicts_or_missing_game() {
    let f = Fixture::new();
    fs::write(f.game.join("Ancienne.ess"), b"trois").unwrap();
    let saved = f.backup();
    fs::write(f.game.join("Partie 1.sav"), b"autre").unwrap();
    fs::rename(f.game.join("Ancienne.ess"), f.game.join("Bonus.ess")).unwrap();
    let plan = f.restore(&saved, true).unwrap();
    assert_eq!(plan.extra(), 1);
    assert_eq!(plan.status("Partie 1.sav"), Some("Différent"));
    assert_eq!(plan.status("Ancienne.ess"), Some("Absent"));
    assert_eq!(plan.status("Route étoilée.SAVE"), Some("Identique"));
    let dest = plan.copy_at(&f.roots, &|_| {}).unwrap();
    assert!(dest.starts_with(f.roots.vault(Mode::Restore)));
    assert_eq!(fs::read(dest.join("Partie 1.sav")).unwrap(), b"debut");
    assert_eq!(fs::read(f.game.join("Partie 1.sav")).unwrap(), b"autre");
    assert!(!dest.join("Bonus.ess").exists());
    assert!(!dest.join(MANIFEST).exists());
    assert_eq!(list_at(&f.roots).unwrap().len(), 1);
    assert!(f.restore(&dest, false).is_err());
    fs::rename(&f.game, f.game.with_file_name("Old")).unwrap();
    assert!(f.restore(&saved, true).is_err());
    let restored = f
        .restore(&saved, false)
        .unwrap()
        .copy_at(&f.roots, &|_| {})
        .unwrap();
    assert_ne!(dest, restored);
    assert!(!f.game.exists());
}

#[test]
fn same_size_edits_in_either_folder_invalidate_approval() {
    let f = Fixture::new();
    let plan = f.preview();
    fs::write(f.game.join("Partie 1.sav"), b"autre").unwrap();
    assert!(plan.copy_at(&f.roots, &|_| {}).is_err());
    assert!(!plan.target.exists());
    let copy = f.backup();
    let plan = f.restore(&copy, true).unwrap();
    fs::write(f.game.join("Partie 1.sav"), b"tiers").unwrap();
    assert!(plan.copy_at(&f.roots, &|_| {}).is_err());
    let plan = f.restore(&copy, false).unwrap();
    fs::write(copy.join("Partie 1.sav"), b"tiers").unwrap();
    assert!(plan.copy_at(&f.roots, &|_| {}).is_err());
    assert!(!plan.target.exists());
}

#[test]
fn incomplete_modified_or_foreign_copies_are_never_restored() {
    let f = Fixture::new();
    let copy = f.backup();
    fs::write(copy.join("other.sav"), b"tiers").unwrap();
    assert!(f.restore(&copy, false).is_err());
    fs::rename(copy.join("other.sav"), copy.join("other.txt")).unwrap();
    assert!(f.restore(&copy, false).is_err());
    fs::rename(copy.join("other.txt"), f.game.join("other.txt")).unwrap();
    let manifest = copy.join(MANIFEST);
    fs::write(
        &manifest,
        br#"["sentinel-parties-v1",[{"name":"../../evil.sav"}]]"#,
    )
    .unwrap();
    assert!(f.restore(&copy, false).is_err());
    assert!(!f.roots.vault(Mode::Backup).join("evil.sav").exists());
    fs::write(&manifest, vec![b'x'; MAX_MANIFEST as usize + 1]).unwrap();
    assert!(f.restore(&copy, false).is_err());
    fs::rename(manifest, f.game.join(MANIFEST)).unwrap();
    assert!(list_at(&f.roots).unwrap().is_empty());
    assert!(f.restore(&copy, false).is_err());
    assert!(f.restore(&f.game, false).is_err());
    assert!(!f.roots.vault(Mode::Restore).exists());
}

#[test]
fn no_links_cloud_parents_or_broad_scans() {
    let f = Fixture::new();
    let saved = f.roots.saved.as_ref().unwrap();
    let game = f.roots.games.as_ref().unwrap();
    let local = &f.roots.local;
    for path in [
        saved.clone(),
        game.clone(),
        local.clone(),
        local.join("very/Saved"),
        local.join("SentinelMaintenance/Saved/SaveGames"),
        local.join("other"),
    ] {
        assert!(!f.roots.accepts_game(&path));
    }
    for path in [
        game.join("Arcade/Saves"),
        local.join("Orbite/Saved/SaveGames/Slot01"),
    ] {
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join("slot.sl2"), b"data").unwrap();
        assert!(
            Plan::at(
                &f.roots,
                path,
                None,
                Mode::Backup,
                &Control::default(),
                &|_| {}
            )
            .is_ok()
        );
    }
    for n in [
        "OneDrive - Jeux",
        "Dropbox",
        "WGS",
        "cloud",
        "SteamApps",
        "remote",
    ] {
        let path = saved.join(n);
        fs::create_dir(&path).unwrap();
        fs::write(path.join("slot.save"), b"data").unwrap();
        assert!(
            Plan::at(
                &f.roots,
                path,
                None,
                Mode::Backup,
                &Control::default(),
                &|_| {}
            )
            .is_err()
        );
    }
    let alias = saved.join("linked.sav");
    fs::hard_link(f.game.join("Partie 1.sav"), alias).unwrap();
    assert!(inventory(&f.game, false, &Control::default(), &|_| {}).is_err());
}

#[test]
#[cfg(unix)]
fn symlinks_are_refused_in_sources_and_destinations() {
    use std::os::unix::fs::symlink;
    let f = Fixture::new();
    let plan = f.preview();
    let parent = plan.target.parent().unwrap();
    symlink(&f.game, parent).unwrap();
    assert!(plan.copy_at(&f.roots, &|_| {}).is_err());
    assert!(!f.game.join("Parties").exists());
    symlink(f.game.join("Partie 1.sav"), f.game.join("alias.sav")).unwrap();
    assert!(inventory(&f.game, false, &Control::default(), &|_| {}).is_err());
}

#[test]
#[cfg(windows)]
fn a_save_still_open_for_writing_is_refused() {
    let f = Fixture::new();
    let plan = f.preview();
    let _writer = OpenOptions::new()
        .write(true)
        .open(f.game.join("Partie 1.sav"))
        .unwrap();
    assert!(plan.copy_at(&f.roots, &|_| {}).is_err());
    assert!(!plan.target.exists());
}

#[test]
fn paused_preview_can_be_cancelled_and_existing_files_are_never_overwritten() {
    let f = Fixture::new();
    let c = Control::default();
    c.pause(true);
    c.stop();
    assert!(Plan::at(&f.roots, f.game.clone(), None, Mode::Backup, &c, &|_| {}).is_err());
    assert!(!f.roots.vault(Mode::Backup).exists());
    let file = f.game.join("Partie 1.sav");
    assert!(fresh(&file).is_err());
    assert_eq!(fs::read(&file).unwrap(), b"debut");
}

#[test]
fn copies_render_and_previews_are_dismissed_before_navigation_or_close() {
    let f = Fixture::new();
    let copy = f.backup();
    fs::write(f.game.join("Partie 1.sav"), b"nouvelle").unwrap();
    let restore = f.restore(&copy, true).unwrap();
    let mut app = App::default();
    app.page = Page::Storage;
    app.storage.input = "D:\\".into();
    let click = |app: &App, n: &'static str| {
        let mut sim = iced_test::Simulator::with_size(
            iced::Settings::default(),
            iced::Size::new(1150., 1420.),
            app.view(),
        );
        sim.click(n).unwrap();
        sim.into_messages().next().unwrap()
    };
    assert!(matches!(
        click(&app, "Sauvegardes de jeux"),
        Action::Storage(Message::Saves)
    ));
    app.storage.saves_open = true;
    app.storage.copies = list_at(&f.roots).unwrap();
    let _ = app.update(Action::Storage(Message::Path(
        r"C:\Users\Joueur\Saved Games\Galaxie\Saves".into(),
    )));
    assert_eq!(app.storage.input, "D:\\");
    assert!(matches!(
        click(&app, "Comparer"),
        Action::Storage(Message::PreviewRestore(0, true))
    ));
    assert!(matches!(
        click(&app, "Aperçu"),
        Action::Storage(Message::PreviewRestore(0, false))
    ));
    assert!(matches!(
        click(&app, "Préparer une copie"),
        Action::Storage(Message::PreviewBackup)
    ));
    for (name, plan) in [
        ("list", None),
        ("backup", Some(f.preview())),
        ("restore", Some(restore.clone())),
    ] {
        app.storage.save_plan = plan.map(Arc::new);
        for (w, h) in [(880, 580), (1150, 940)] {
            let mut sim = iced_test::Simulator::with_size(
                iced::Settings::default(),
                iced::Size::new(w as f32, h as f32),
                app.view(),
            );
            for dark in [false, true] {
                let png = sim.snapshot(&crate::ui::palette::theme(dark)).unwrap();
                if let Some(dir) = std::env::var_os("SENTINEL_UI_TEST_DIR") {
                    png.matches_image(
                        PathBuf::from(dir).join(format!("parties-{name}-{w}-{dark}")),
                    )
                    .unwrap();
                }
            }
        }
    }
    assert!(matches!(
        click(&app, "Restaurer à part"),
        Action::Storage(Message::Confirm)
    ));
    let _ = app.update(click(&app, "Annuler"));
    assert!(!app.storage.previewing());
    for event in [Action::Close, Action::Go(Page::Home)] {
        app.storage.save_plan = Some(Arc::new(restore.clone()));
        let _ = app.update(event);
        assert!(!app.storage.previewing());
    }
    assert_eq!(app.page, Page::Home);
    assert!(!restore.target.exists());
}

#[test]
fn no_stale_confirmation_when_copy_finishes_on_another_page() {
    use crate::storage::{Work, panel::Outcome};
    let f = Fixture::new();
    let mut app = App::default();
    app.page = Page::Storage;
    app.storage.saves_open = true;
    app.storage.work = Some(Work::SavePreview);
    let _ = app.update(Action::Go(Page::Home));
    let _ = app.update(Action::Storage(Message::Finish(Ok(Outcome::SavePlan(
        Arc::new(f.preview()),
    )))));
    assert!(app.idle() && !app.storage.previewing());
    let _ = app.update(Action::Storage(Message::Confirm));
    assert!(!f.roots.vault(Mode::Backup).exists());
}
