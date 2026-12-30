//! Store edition policy. Unknown pages, jobs and commands are denied by
//! default. This is decided at build time, never by a preference or argument.
use crate::{
    Destination,
    app::{Message, Page},
    apps::Event as Program,
    model::Job,
    storage::Message as Disk,
};

pub const ENABLED: bool = cfg!(feature = "store");
pub const READ_ONLY: &str = "Édition Microsoft Store : diagnostic en lecture seule.";

pub fn page(page: Page) -> bool {
    matches!(
        page,
        Page::Home
            | Page::Devices
            | Page::Monitor
            | Page::Protection
            | Page::Startup
            | Page::Storage
            | Page::Caches
            | Page::Programs
    )
}

pub fn job(job: &Job) -> bool {
    matches!(
        job,
        Job::Overview | Job::Inventory | Job::Startup | Job::Protection | Job::PreviewCleanup
    )
}

pub fn permits(action: &Message) -> bool {
    use crate::app::workspace::Action as Layout;
    use Message::*;
    match action {
        Go(p) => page(*p),
        Request(j) => job(j),
        Minimize
        | Appearance(_)
        | Workspace(
            Layout::Configure
            | Layout::Simple(_)
            | Layout::Show(..)
            | Layout::Select(_)
            | Layout::Period(_)
            | Layout::Hints(_)
            | Layout::Reset
            | Layout::Focus
            | Layout::Next(_)
            | Layout::Enter
            | Layout::Escape
            | Layout::ChartKey(..)
            | Layout::Frame(_),
        )
        | SystemDark(_)
        | Close
        | Tick
        | Progress(_)
        | Completed(_)
        | Filter(_)
        | CleanupAge(_)
        | OnlyIssues(_)
        | DevicePage(_)
        | SearchStartup(_)
        | StartupPage(_)
        | StartupFilter(_)
        | Open(Destination::Defender | Destination::Privacy | Destination::Support) => true,
        Monitor(event) => matches!(
            event,
            crate::monitor::Event::Frames(
                crate::monitor::frames::Action::Toggle
                    | crate::monitor::frames::Action::Pick(_)
                    | crate::monitor::frames::Action::Select(..)
                    | crate::monitor::frames::Action::Loaded(..)
                    | crate::monitor::frames::Action::Cancel
                    | crate::monitor::frames::Action::Clear
            ) | crate::monitor::Event::Toggle
                | crate::monitor::Event::Compare
                | crate::monitor::Event::Begin
                | crate::monitor::Event::CancelTrial
                | crate::monitor::Event::ClearTrials
                | crate::monitor::Event::Reset
                | crate::monitor::Event::Span(_)
                | crate::monitor::Event::Minimized(_)
                | crate::monitor::Event::Sample(..)
                | crate::monitor::Event::Sensors(..)
        ),
        Programs(event) => matches!(
            event,
            Program::Refresh
                | Program::Pick
                | Program::Forget(_)
                | Program::Measure(_)
                | Program::BySize(_)
                | Program::Query(_)
                | Program::Filter(_)
                | Program::Page(_)
                | Program::Details(_)
                | Program::Progress(_)
                | Program::Finished(_)
        ),
        Storage(event) => matches!(
            event,
            Disk::Refresh
                | Disk::Pick
                | Disk::Path(_)
                | Disk::Scan
                | Disk::Drive(_)
                | Disk::Pause
                | Disk::Stop
                | Disk::Visit(_)
                | Disk::Select(_)
                | Disk::Reveal(_)
                | Disk::Tab(_)
                | Disk::GamesQuery(_)
                | Disk::KnownGames(_)
                | Disk::GameDetails(_)
                | Disk::Page(_)
                | Disk::Extension(_)
                | Disk::Minimum(_)
                | Disk::Age(_)
                | Disk::Apply
                | Disk::Compare
                | Disk::Progress(_)
                | Disk::Finish(_)
        ),
        _ => false,
    }
}

#[cfg(all(test, feature = "store"))]
mod tests {
    use super::*;
    use crate::{
        app::App,
        apps,
        model::{AdminTask, ResultSet},
        storage, ui,
    };
    use std::path::PathBuf;

    #[test]
    fn boot_is_idle_no_release_and_no_writable_history() {
        let (mut app, task) = App::boot();
        assert_eq!(task.units(), 0);
        assert!(app.admin.is_none() && app.busy.is_none() && app.release.is_none());
        assert_eq!(app.page, Page::Home);
        app.busy = Some(Job::Overview);
        let _ = app.update(Message::Completed(ResultSet::default().into()));
        assert!(app.last.contains_key(&Page::Home));
        assert!(app.entries.is_empty() && app.notice.is_none());
    }

    #[test]
    fn mutation_and_external_update_commands_are_unreachable() {
        assert!(serde_json::from_str::<AdminTask>(r#""Benchmark""#).is_err());
        let mut app = App::default();
        for msg in [
            Message::Go(Page::Updates),
            Message::Go(Page::Maintenance),
            Message::CleanupAll(true),
            Message::CleanupTarget(0, true),
            Message::RequestCleanup,
            Message::Request(Job::Cleanup(Default::default())),
            Message::Go(Page::Profiles),
            Message::Request(Job::GameWindows),
            Message::StopGame,
            Message::ToggleSession,
            Message::SelectGame(crate::profiles::session::Game {
                name: "jeu.exe".into(),
                pid: 7,
                created: 32,
            }),
            Message::Repair,
            Message::Confirm,
            Message::AcceptAndInstall,
            Message::UpdateAll,
            Message::Open(Destination::Reports),
            Message::Request(Job::Connect),
            Message::Request(Job::Search),
            Message::Request(Job::CheckRelease),
            Message::StartupChecked(Ok(None)),
            Message::Request(Job::Admin(AdminTask::CheckSystem)),
            Message::Request(Job::RepairAll { quick_scan: true }),
            Message::Storage(Disk::Prepare(0, storage::Action::Move)),
            Message::Storage(Disk::Prepare(0, storage::Action::Recycle)),
            Message::Storage(Disk::Saves),
            Message::Storage(Disk::PreviewBackup),
            Message::Storage(Disk::PreviewRestore(0, true)),
            Message::Storage(Disk::RevealCopy),
            Message::Storage(Disk::Confirm),
            Message::Programs(Program::Review(apps::Action::Remove)),
            Message::Programs(Program::Review(apps::Action::Repair)),
            Message::Programs(Program::Confirm),
        ] {
            assert!(!permits(&msg), "{msg:?}");
            let _ = app.update(msg);
            assert!(app.idle() && app.confirmation.is_none() && app.page == Page::Home);
            assert!(app.notice.take().is_some());
        }
        assert!(permits(&Message::Storage(Disk::Compare)));
        assert!(permits(&Message::Programs(Program::Measure(0))));
        for job in [
            Job::Overview,
            Job::Inventory,
            Job::Protection,
            Job::Startup,
            Job::PreviewCleanup,
        ] {
            assert!(permits(&Message::Request(job)));
        }
    }

    #[test]
    fn only_diagnostic_controls_at_minimum_size() {
        let mut app = App::default();
        for page in [
            Page::Home,
            Page::Devices,
            Page::Monitor,
            Page::Protection,
            Page::Storage,
            Page::Caches,
            Page::Startup,
            Page::Programs,
        ] {
            let _ = app.update(Message::Go(page));
            assert_eq!(app.page, page);
            let mut sim = iced_test::Simulator::with_size(
                iced::Settings::default(),
                iced::Size::new(880., 580.),
                app.view(),
            );
            for label in [
                "Tout corriger",
                "Benchmark",
                "Voir le benchmark",
                "Dernier WinSAT",
                "Mesurer A",
                "Mises à jour",
                "Activer les droits",
                "Profils",
                "Entretien",
                "Tout désélectionner",
                "Nettoyer après vérification",
                "Analyser les composants",
                "Audit avancé",
                "Lancer l’analyse rapide",
                "Désinstaller…",
                "Déplacer…",
                "Corbeille…",
                "Gérables",
            ] {
                assert!(sim.click(label).is_err(), "{label} on {page:?}");
            }
            sim.snapshot(&ui::theme()).unwrap();
            sim.snapshot(&ui::palette::theme(true)).unwrap();
        }
    }

    // Render the actual views with public example data, never a runner's inventory.
    #[test]
    fn listing_images() {
        let target = std::env::var_os("SENTINEL_STORE_IMAGES").map(PathBuf::from);
        let mut app = App::default();
        app.programs.loaded = true;
        for (i, (name, version, size)) in [
            ("Atelier photo", "4.1", 870),
            ("Bibliothèque audio", "2.7", 260),
            ("Carnet de voyage", "1.5", 193),
            ("Éditeur vidéo", "5.0", 620),
            ("Lecteur de documents", "2.1", 72),
            ("Notes", "1.2", 16),
        ]
        .into_iter()
        .enumerate()
        {
            let mut p = apps::Product::new(
                apps::Identity::Package(format!("demo{i}")),
                name.into(),
                version.into(),
            );
            p.publisher = "Éditeur de démonstration".into();
            p.size = apps::Size::Estimated(size * 1_048_576);
            p.arch = "x64".into();
            app.programs.data.rows.push(p);
        }
        for (page, appearance, suffix) in [
            (Page::Home, crate::appearance::Appearance::System, ""),
            (Page::Home, crate::appearance::Appearance::Glass, "-glass"),
            (Page::Programs, crate::appearance::Appearance::Light, ""),
        ] {
            let mut demo;
            let view = if appearance == crate::appearance::Appearance::Glass {
                // Only the synthetic capture, not the hardware of the build host.
                demo = crate::app::workspace::tests::fixture();
                demo.programs.loaded = true;
                demo.programs.data.rows.clone_from(&app.programs.data.rows);
                &mut demo
            } else {
                &mut app
            };
            view.appearance = appearance;
            view.page = page;
            let mut sim = iced_test::Simulator::with_size(
                iced::Settings::default(),
                iced::Size::new(1440., 900.),
                view.view(),
            );
            let image = sim.snapshot(&view.theme()).unwrap();
            if let Some(dir) = &target {
                assert!(
                    image
                        .matches_image(dir.join(format!("{page:?}{suffix}")))
                        .unwrap()
                );
            }
        }
    }
}
