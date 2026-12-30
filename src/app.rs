#[cfg(not(feature = "store"))]
mod watch;
pub(crate) mod workspace;

use crate::{
    Destination,
    catalog::{self, Device, Offer},
    cleanup::Preview,
    history::{self, Entry},
    model::{AdminTask, Finding, Job, Level, ResultSet},
    profiles::{Environment, Profile},
    release::{Lookup, Release, Startup},
};
use iced::{Element, Subscription, Task, futures::channel::mpsc, widget::operation, window};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::Arc,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Page {
    #[default]
    Home,
    Devices,
    Monitor,
    #[cfg(not(feature = "store"))]
    Benchmark,
    Updates,
    Protection,
    Startup,
    Diagnostics,
    Profiles,
    Storage,
    Programs,
    Caches,
    Maintenance,
    History,
}

impl Page {
    pub const CACHE_PAGE: Self = if crate::store::ENABLED {
        Self::Caches
    } else {
        Self::Maintenance
    };

    pub fn label(self) -> &'static str {
        match self {
            Self::Home => "Vue d’ensemble",
            Self::Devices => "Matériel",
            Self::Monitor => "Moniteur",
            #[cfg(not(feature = "store"))]
            Self::Benchmark => "Benchmark",
            Self::Updates => "Mises à jour",
            Self::Protection => "Sécurité",
            Self::Startup => "Démarrage",
            Self::Diagnostics => "Diagnostics",
            Self::Profiles => "Profils",
            Self::Storage => "Stockage",
            Self::Programs => "Applications",
            Self::Caches => "Caches",
            Self::Maintenance => "Entretien",
            Self::History => "Historique",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Category {
    #[default]
    Drivers,
    Windows,
    Apps,
}

#[derive(Clone, Debug)]
pub enum Message {
    #[cfg(windows)]
    CatalogStatus(String),
    StartupChecked(Result<Option<Release>, String>),
    #[cfg(not(feature = "store"))]
    Watch(crate::watch::Event),
    UpdateSentinel(Release),
    RemindLater,
    Go(Page),
    #[cfg(not(feature = "store"))]
    OpenActivity,
    Appearance(crate::appearance::Appearance),
    Workspace(workspace::Action),
    SystemDark(bool),
    ReviewUpdates,
    DismissReview,
    Minimize,
    Request(Job),
    Confirm,
    Cancel,
    AcceptAndInstall,
    Close,
    CleanupTarget(usize, bool),
    CleanupAge(crate::cleanup::Age),
    CleanupAll(bool),
    RequestCleanup,
    Detail(Option<usize>),
    #[cfg(not(feature = "store"))]
    Timeline(crate::timeline::Action),
    PreviewSupport,
    SaveSupport,
    CancelSupport,
    SetProfile(Profile),
    #[cfg(not(feature = "store"))]
    Backups,
    ToggleSession,
    SelectGame(crate::profiles::session::Game),
    StopGame,
    Filter(String),
    OnlyIssues(bool),
    DiagnosticsFilter(String),
    DiagnosticsIssues(bool),
    SearchStartup(String),
    StartupFilter(crate::startup::Filter),
    StartupPage(usize),
    Storage(crate::storage::Message),
    Monitor(crate::monitor::Event),
    Programs(crate::apps::Event),
    DiagnosticsMenu,
    Repair,
    Category(Category),
    SearchUpdates(String),
    ShowSoftware(bool),
    SelectPackage(String, bool),
    InstallSelected,
    SelectGroup(&'static str, bool),
    Select(String, bool),
    SelectRecommended,
    SelectAll,
    UpdateAll,
    AppsOnly,
    IncludeApps(bool),
    Unknown(bool),
    Pinned(bool),
    QuickScan(bool),
    Optional(bool),
    Clear,
    DevicePage(usize),
    Tick,
    Progress(String),
    Completed(Arc<ResultSet>),
    Open(Destination),
    Copy(usize),
}

#[derive(Default)]
pub struct App {
    /// None: no worker, Some(false): a different account authorised Windows only.
    pub admin: Option<bool>,
    pub page: Page,
    pub appearance: crate::appearance::Appearance,
    pub system_dark: bool,
    pub appearance_unsaved: bool,
    pub effects: crate::appearance::Effects,
    pub workspace: workspace::Workspace,
    pub storage: crate::storage::Panel,
    pub monitor: crate::monitor::Panel,
    #[cfg(not(feature = "store"))]
    pub benchmark: crate::benchmark::Panel,
    pub programs: crate::apps::Panel,
    pub busy: Option<Job>,
    // Keep ownership of the operation separate from the page being viewed.
    pub origin: Option<Page>,
    pub step: String,
    pub previous_steps: Vec<String>,
    started: Option<std::time::Instant>,
    pub confirmation: Option<Job>,
    pub selected: HashSet<String>,
    pub selected_apps: HashSet<String>,
    pub update_query: String,
    pub filter: String,
    pub issues_only: bool,
    pub diagnostics_filter: String,
    pub diagnostics_issues: bool,
    pub preferences: Vec<crate::preferences::Change>,
    pub device_page: usize,
    pub category: Category,
    pub devices: Option<Vec<Device>>,
    pub offers: Option<Vec<Offer>>,
    pub applications: Option<crate::winget::Preview>,
    pub catalog_status: String,
    pub held_apps: crate::winget::Holds,
    pub software: Vec<crate::winget::Software>,
    pub show_software: bool,
    pub release: Option<Release>,
    pub startup: Startup,
    #[cfg(not(feature = "store"))]
    pub watch: crate::watch::Watch,
    pub startup_report: Option<crate::startup::Report>,
    pub startup_query: String,
    pub startup_filter: crate::startup::Filter,
    pub startup_page: usize,
    pub options: crate::preferences::Options,
    pub environment: Option<Environment>,
    pub profile: Option<Profile>,
    pub games: Vec<crate::profiles::session::Game>,
    pub selected_game: Option<crate::profiles::session::Game>,
    pub session_mode: bool,
    pub resume_profile: bool,
    #[cfg(not(feature = "store"))]
    pub show_backups: bool,
    close_after_game: bool,
    pub cleanup: Option<Preview>,
    pub store: Option<crate::components::Store>,
    pub cleanup_enabled: [bool; crate::cleanup::TARGETS.len()],
    pub entries: Vec<Entry>,
    #[cfg(not(feature = "store"))]
    pub timeline: crate::timeline::Timeline,
    pub support: Option<crate::support::Preview>,
    pub detail: Option<usize>,
    pub last: HashMap<Page, Entry>,
    pub notice: Option<Finding>,
    pub completed_page: Option<Page>,
    pub restart: bool,
    pub review_on_open: bool,
    pub advice: std::collections::BTreeSet<crate::model::Advice>,
    archive: Option<PathBuf>,
}

pub fn run() -> iced::Result {
    let rgba = include_bytes!(concat!(env!("OUT_DIR"), "/icon.rgba")).to_vec();
    iced::application(App::boot, App::update, App::view)
        .default_font(crate::ui::BODY)
        .title(if crate::store::ENABLED {
            "Sentinel   ·   Diagnostic Windows"
        } else {
            "Sentinel   ·   Maintenance Windows"
        })
        .window(window::Settings {
            size: iced::Size::new(1150., 775.),
            min_size: Some(iced::Size::new(880., 580.)),
            icon: window::icon::from_rgba(rgba, 64, 64).ok(),
            exit_on_close_request: false,
            ..Default::default()
        })
        .centered()
        .theme(App::theme)
        .subscription(|app: &App| {
            let close = Subscription::batch([
                window::close_requests().map(|_| Message::Close),
                appearance_events(),
                workspace::keys(),
            ]);
            let close = if app.workspace.slide.is_some() {
                Subscription::batch([
                    close,
                    window::frames().map(|at| Message::Workspace(workspace::Action::Frame(at))),
                ])
            } else {
                close
            };
            #[cfg(windows)]
            let close = if crate::store::ENABLED {
                close
            } else {
                Subscription::batch([close, Subscription::run(catalog_timer)])
            };
            if app.busy.is_some()
                || app.monitor.recording()
                || (app.show_monitor() && (!app.monitor.paused || app.monitor.activity_open()))
            {
                Subscription::batch([close, Subscription::run(timer)])
            } else if app.held_count() > 0 || app.monitor.background() || app.watch_enabled() {
                Subscription::batch([close, Subscription::run(expiration_timer)])
            } else {
                close
            }
        })
        .run()
}

// A custom iced theme can pin the native title bar. Read the actual user
// preference on focus too, instead of treating our own title bar as the OS.
fn appearance_events() -> Subscription<Message> {
    #[cfg(all(windows, not(test)))]
    {
        iced::event::listen_with(|event, _, _| match event {
            iced::Event::Window(window::Event::Focused | window::Event::Opened { .. }) => Some(
                Message::SystemDark(crate::windows::appearance::system_dark()),
            ),
            _ => None,
        })
    }
    #[cfg(not(all(windows, not(test))))]
    iced::system::theme_changes().map(|mode| Message::SystemDark(mode == iced::theme::Mode::Dark))
}

// The subscription lasts only while Sentinel is open. It wakes after
// sleep, never changes an existing selection and never runs maintenance.
#[cfg(windows)]
fn catalog_timer() -> mpsc::UnboundedReceiver<Message> {
    let (sender, receiver) = mpsc::unbounded();
    let _ = std::thread::Builder::new()
        .name("sentinel-catalog".into())
        .spawn(move || {
            let mut last = String::new();
            while !sender.is_closed() {
                let status = crate::windows::catalog_status(false);
                if status != last {
                    last = status.clone();
                    if sender
                        .unbounded_send(Message::CatalogStatus(status))
                        .is_err()
                    {
                        break;
                    }
                }
                std::thread::sleep(std::time::Duration::from_secs(60));
            }
        });
    receiver
}

// One-second timer for progress, slow invalidation only when an offer
// is held. Channels are closed by iced when no longer subscribed.
fn timer() -> mpsc::UnboundedReceiver<Message> {
    ticks(1)
}

fn expiration_timer() -> mpsc::UnboundedReceiver<Message> {
    ticks(30)
}

fn ticks(seconds: u64) -> mpsc::UnboundedReceiver<Message> {
    let (sender, receiver) = mpsc::unbounded();
    let _ = std::thread::Builder::new()
        .name("sentinel-elapsed".into())
        .spawn(move || {
            while !sender.is_closed() {
                std::thread::sleep(std::time::Duration::from_secs(seconds));
                if sender.unbounded_send(Message::Tick).is_err() {
                    break;
                }
            }
        });
    receiver
}

fn top() -> Task<Message> {
    operation::snap_to("page", operation::RelativeOffset::START)
}

#[cfg(windows)]
fn archive() -> Result<PathBuf, String> {
    history::directory(&crate::windows::local()?).map_err(|e| e.to_string())
}

#[cfg(windows)]
fn work(
    job: &Job,
    seen: HashSet<String>,
    optional: bool,
    held: &crate::winget::Holds,
    approved: &crate::vendors::Consent,
    progress: &crate::model::Progress,
) -> Result<ResultSet, String> {
    #[cfg(not(feature = "store"))]
    if matches!(job, Job::EditBenchmark(_)) {
        return Ok(ResultSet::default());
    }
    let mut result = crate::windows::execute_with_holds(job, held, approved, progress)?;
    if matches!(job, Job::Admin(AdminTask::Diagnostics)) {
        // HKCU must be read by the interactive account, even when UAC accepted
        // a different administrator's credentials. Never forward its backup.
        for extra in [
            Job::Tuning,
            Job::Registry,
            #[cfg(not(feature = "store"))]
            Job::Network,
            #[cfg(not(feature = "store"))]
            Job::Lifecycle,
        ] {
            match crate::windows::execute(&extra, progress) {
                Ok(more) => result.include_diagnostic(more),
                Err(e) => result.error(extra.title(), e),
            }
        }
    }
    if matches!(
        job,
        Job::Admin(AdminTask::Install(_)) | Job::UpdateAll { .. } | Job::UpdateSelected { .. }
    ) && !result.restart
    {
        progress("Nouvelle recherche après installation".into());
        match crate::windows::execute(&Job::Search, progress) {
            Ok(mut after) => {
                if matches!(job, Job::UpdateAll {keys,..} if !keys.is_empty())
                    && result.system_installed
                    && !after.restart
                    && after.level() < Level::Error
                    && result.level() < Level::Error
                {
                    let offers = after.offers.as_deref().unwrap_or_default();
                    let extra = catalog::followup(offers, &seen, optional);
                    if !extra.is_empty() {
                        progress(format!(
                            "Windows · {} nouvelle(s) mise(s) à jour sans licence supplémentaire",
                            extra.len()
                        ));
                        let followup = Job::Admin(AdminTask::InstallAll(extra));
                        match crate::windows::execute(&followup, progress) {
                            Ok(mut more) => {
                                result.restart |= more.restart;
                                result.findings.append(&mut more.findings);
                            }
                            Err(e) => result.error("Second passage Windows", e),
                        }
                        if result.restart {
                            return Ok(result);
                        }
                        after = crate::windows::execute(&Job::Search, progress)
                            .unwrap_or_else(|e| ResultSet::failure("Vérification finale", e));
                    }
                }
                if !result.app_targets.is_empty() {
                    if let Some(offers) = &after.applications {
                        offers.reconcile(&mut result);
                    }
                    let summary = after
                        .applications
                        .as_ref()
                        .map(|p| p.summary(&result.app_targets))
                        .unwrap_or_else(|| {
                            Finding::new(
                                Level::Warning,
                                "Applications non vérifiées",
                                "WinGet inaccessible pendant le contrôle final.",
                            )
                        });
                    result.findings.insert(0, summary);
                }
                result.restart |= after.restart;
                result.devices = after.devices;
                result.offers = after.offers;
                result.software = after.software;
                result.applications = after.applications;
                result.release = after.release;
                result
                    .findings
                    .extend(after.findings.into_iter().filter(|f| {
                        f.level >= Level::Warning
                            || f.title == "Windows et pilotes"
                            || f.title == "Applications · WinGet"
                    }));
            }
            Err(e) => result.error("Recherche après installation", e),
        }
    }
    Ok(result)
}

#[cfg(not(windows))]
fn work(
    _: &Job,
    _: HashSet<String>,
    _: bool,
    _: &crate::winget::Holds,
    _: &crate::vendors::Consent,
    _: &crate::model::Progress,
) -> Result<ResultSet, String> {
    Err("Cette opération nécessite Windows 10 ou 11.".into())
}

impl App {
    fn watch_enabled(&self) -> bool {
        #[cfg(all(windows, not(feature = "store")))]
        return self.watch.settings.periodic || self.watch.settings.space;
        #[cfg(not(all(windows, not(feature = "store"))))]
        false
    }

    #[cfg(not(feature = "store"))]
    pub fn benchmark_available(&self) -> bool {
        self.archive.is_some() && !self.benchmark.blocked
    }

    #[cfg(all(test, not(feature = "store")))]
    pub(crate) fn with_test_archive(dir: std::path::PathBuf) -> Self {
        Self {
            archive: Some(dir),
            page: Page::Benchmark,
            admin: Some(true),
            ..Self::default()
        }
    }

    pub fn idle(&self) -> bool {
        self.busy.is_none() && !self.storage.running() && !self.programs.running()
    }

    pub(crate) fn boot() -> (Self, Task<Message>) {
        let (app, task) = Self::startup();
        #[cfg(all(windows, not(test)))]
        let app = Self {
            appearance: crate::windows::appearance::load(),
            effects: crate::windows::appearance::effects(),
            system_dark: crate::windows::appearance::system_dark(),
            ..app
        };
        (app, task)
    }

    pub fn theme(&self) -> iced::Theme {
        crate::ui::palette::resolve(self.appearance, self.system_dark, self.effects)
    }

    fn refresh_effects(&mut self) {
        #[cfg(all(windows, not(test)))]
        {
            self.effects = crate::windows::appearance::effects();
        }
        if !self.effects.animate() {
            self.workspace.slide = None;
        }
    }

    fn choose_appearance(
        &mut self,
        next: crate::appearance::Appearance,
        save: impl FnOnce(crate::appearance::Appearance) -> bool,
    ) {
        self.appearance = next;
        self.appearance_unsaved = !save(next);
        self.refresh_effects();
    }

    fn startup() -> (Self, Task<Message>) {
        // No shared HKCU preferences, local logs, release probe, catalogue
        // timer or privileged session for the Store. Results live in RAM.
        if crate::store::ENABLED {
            return (Self::default(), Task::none());
        }
        let app = Self::new();
        #[cfg(all(windows, not(test)))]
        {
            let mut app = app;
            let task = Task::batch([
                #[cfg(not(feature = "store"))]
                app.load_watch(),
                app.check_on_open(crate::windows::latest_release),
                app.start(Job::Connect),
            ]);
            (app, task)
        }
        #[cfg(not(all(windows, not(test))))]
        (app, Task::none())
    }

    #[cfg(any(all(windows, not(test)), all(test, not(feature = "store"))))]
    pub(crate) fn check_on_open(
        &mut self,
        lookup: impl FnOnce() -> Result<Option<Release>, String> + Send + 'static,
    ) -> Task<Message> {
        // WinHTTP is synchronous. Keep this separate from both the UI loop
        // and the maintenance queue, including the initial UAC handshake.
        let (send, receive) = iced::futures::channel::oneshot::channel();
        #[cfg(not(feature = "store"))]
        {
            if self.watch.schedule.probing.is_some() {
                return Task::none();
            }
            self.watch.schedule.probing = Some(crate::watch::Probe::Opening);
        }
        self.startup = if self.startup.offered() {
            Startup::Refreshing
        } else {
            Startup::Checking
        };
        if std::thread::Builder::new()
            .name("sentinel-version".into())
            .spawn(move || {
                let _ = send.send(lookup());
            })
            .is_err()
        {
            self.startup.complete(Err("Recherche interrompue.".into()));
            #[cfg(not(feature = "store"))]
            {
                self.watch.schedule.probing = None;
                self.watch
                    .schedule
                    .checked(std::time::Instant::now(), false);
            }
            return Task::none();
        }
        Task::perform(
            async move {
                receive
                    .await
                    .unwrap_or_else(|_| Err("Recherche interrompue.".into()))
            },
            Message::StartupChecked,
        )
    }

    pub fn startup_offer(&self) -> Option<&Release> {
        if self.startup.offered()
            && self.idle()
            && self.confirmation.is_none()
            && self.support.is_none()
            && !self.monitor.recording()
            && !self.storage.previewing()
            && self.programs.plan.is_none()
        {
            self.release.as_ref()
        } else {
            None
        }
    }

    fn new() -> Self {
        #[cfg(windows)]
        {
            let mut app = Self {
                options: crate::windows::options(),
                resume_profile: crate::windows::profile_interrupted(),
                ..Self::default()
            };
            match archive().and_then(|dir| {
                app.archive = Some(dir.clone());
                #[cfg(not(feature = "store"))]
                app.benchmark.load(&dir);
                history::read(&dir).map_err(|e| e.to_string())
            }) {
                Ok(items) => {
                    // Closing just the application does not satisfy a driver
                    // reboot request. No task is scheduled outside Sentinel.
                    let uptime =
                        unsafe { windows::Win32::System::SystemInformation::GetTickCount64() };
                    let now = crate::dates::local_now();
                    let boot = now - std::time::Duration::from_millis(uptime);
                    (app.restart, app.review_on_open) = history::reboot_review(&items, boot, now);
                    app.held_apps = crate::winget::recent_attempts(&items, now);
                    app.entries = items;
                }
                Err(e) => app.notice = Some(Finding::error("Historique indisponible", e)),
            }
            app
        }
        #[cfg(not(windows))]
        {
            Self::default()
        }
    }

    pub fn view(&self) -> Element<'_, Message> {
        crate::ui::view(self)
    }

    pub fn elapsed(&self) -> String {
        let secs = self
            .started
            .map(|s| s.elapsed().as_secs())
            .unwrap_or_default();
        format!(
            "{:02}:{:02}:{:02}",
            secs / 3600,
            (secs / 60) % 60,
            secs % 60
        )
    }

    pub fn operation_page(&self) -> Page {
        match self.busy.as_ref() {
            Some(job) if job.is_update() => Page::Updates,
            _ => self.origin.unwrap_or(self.page),
        }
    }

    pub fn selection(&self) -> Vec<&Offer> {
        // The global preview is independent of the user's checkboxes. Closing
        // it must leave the exact selection, including other tabs, intact.
        self.offers
            .iter()
            .flatten()
            .filter(|o| match &self.confirmation {
                Some(Job::UpdateAll { keys, .. }) => keys.contains(&o.key()),
                _ => self.selected.contains(&o.key()),
            })
            .collect()
    }
    pub fn keys(&self) -> Vec<String> {
        self.selection().iter().map(|o| o.key()).collect()
    }

    pub fn packages(&self) -> Vec<crate::winget::Package> {
        self.applications
            .iter()
            .flat_map(|p| &p.packages)
            .filter(|p| self.selected_apps.contains(&p.key()))
            .cloned()
            .collect()
    }

    pub fn matches_package(&self, p: &crate::winget::Package) -> bool {
        let query = self.update_query.trim().to_lowercase();
        [&p.name, &p.id, &p.current, &p.available, &p.source]
            .iter()
            .any(|s| s.to_lowercase().contains(&query))
    }

    pub fn matches_offer(&self, o: &Offer) -> bool {
        let query = self.update_query.trim().to_lowercase();
        query.is_empty()
            || o.title.to_lowercase().contains(&query)
            || o.source().to_lowercase().contains(&query)
            || o.driver.as_ref().is_some_and(|d| {
                [
                    d.model.as_str(),
                    &d.class,
                    &d.vendor,
                    crate::drivers::group(&d.class),
                ]
                .iter()
                .any(|s| s.to_lowercase().contains(&query))
            })
            || o.related(self.devices.as_deref().unwrap_or_default())
                .any(|dev| dev.matches(&query))
    }

    pub fn needs_license(&self) -> bool {
        if let Some(Job::UpdateSelected { packages, .. }) = &self.confirmation {
            return !packages.is_empty() || self.selection().iter().any(|o| o.license.is_some());
        }
        matches!(
            self.confirmation,
            Some(Job::UpdateAll { apps: Some(_), .. })
        ) || (matches!(
            self.confirmation,
            Some(Job::Admin(AdminTask::Install(_)) | Job::UpdateAll { .. })
        ) && self.selection().iter().any(|o| o.license.is_some()))
    }

    pub fn can_upgrade_apps(&self) -> bool {
        self.applications.as_ref().is_some_and(|p| {
            p.can_upgrade
                && (p.store_pending
                    || p.packages
                        .iter()
                        .any(|a| self.attempt(a).is_none() && p.selectable(a)))
        })
    }

    pub fn attempt(&self, p: &crate::winget::Package) -> Option<&crate::winget::Attempt> {
        self.held_apps.get(&p.fingerprint())
    }

    pub fn held_count(&self) -> usize {
        self.applications
            .iter()
            .flat_map(|p| &p.packages)
            .filter(|p| self.attempt(p).is_some())
            .count()
    }

    pub fn automatic_keys(&self) -> Vec<String> {
        self.eligible_keys(self.options.optional)
    }

    fn eligible_keys(&self, include_optional: bool) -> Vec<String> {
        let offers = self.offers.as_deref().unwrap_or_default();
        let reasons = catalog::exclusions(offers, self.devices.as_deref().unwrap_or_default());
        offers
            .iter()
            .zip(reasons)
            .filter(|(o, reason)| reason.is_none() && (include_optional || !o.optional))
            .map(|(offer, _)| offer.key())
            .collect()
    }

    fn select_candidates(&mut self, candidates: Vec<String>) -> Task<Message> {
        let eligible: HashSet<_> = self.eligible_keys(true).into_iter().collect();
        let mut keys = self.keys();
        let mut skipped = false;
        for key in candidates {
            if self.selected.contains(&key) {
                continue;
            }
            keys.push(key.clone());
            if eligible.contains(&key)
                && catalog::resolve_for_devices(
                    self.offers.as_deref().unwrap_or_default(),
                    &keys,
                    self.devices.as_deref().unwrap_or_default(),
                )
                .is_ok()
            {
                self.selected.insert(key);
            } else {
                skipped = true;
                keys.pop();
            }
        }
        if skipped {
            self.completed_page = None;
            self.notice = Some(Finding::new(
                Level::Warning,
                "Sélection limitée",
                "Les offres incompatibles, en double, antérieures ou au-delà de la limite de 64 ont été écartées.",
            ));
            return top();
        }
        Task::none()
    }

    pub fn in_backups(&self) -> bool {
        #[cfg(not(feature = "store"))]
        {
            self.page == Page::Profiles && self.show_backups
        }
        #[cfg(feature = "store")]
        {
            false
        }
    }

    pub fn selected_profile(&self) -> Profile {
        self.profile.unwrap_or(Profile::Gaming)
    }

    fn reject(&mut self, message: impl Into<String>) -> Task<Message> {
        self.completed_page = None;
        self.notice = Some(Finding::new(Level::Warning, "Action non lancée", message));
        top()
    }

    pub(crate) fn validate(&self, job: &Job) -> Result<(), String> {
        if crate::store::ENABLED && !crate::store::job(job) {
            return Err(crate::store::READ_ONLY.into());
        }
        if self.programs.plan.is_some() {
            return Err("Annulez d’abord l’aperçu en cours dans Applications.".into());
        }
        if cfg!(all(windows, not(test))) && self.admin.is_none() && job.needs_admin() {
            return Err("Session standard. Cliquez sur « Activer les droits » dans la barre latérale pour autoriser la maintenance.".into());
        }
        if let Job::Admin(admin) = job {
            admin.validate()?;
        }
        match job {
            #[cfg(not(feature = "store"))]
            Job::ReadBenchmark | Job::EditBenchmark(_) | Job::Admin(AdminTask::Benchmark) => {
                if self.page != Page::Benchmark {
                    return Err("Ouvrez d’abord Benchmark.".into());
                }
                if matches!(job, Job::Admin(AdminTask::Benchmark))
                    && (self.restart || self.monitor.recording())
                {
                    return Err("Terminez l’essai du moniteur ou le redémarrage demandé avant cette mesure.".into());
                }
                if !matches!(job, Job::ReadBenchmark) && self.archive.is_none() {
                    return Err(
                        "Dossier d’historique indisponible. Seule la consultation est possible."
                            .into(),
                    );
                }
                self.benchmark.validate(job)?;
            }
            #[cfg(not(feature = "store"))]
            Job::ReadBackups if !self.in_backups() => {
                return Err("Ouvrez d’abord le centre de restauration.".into());
            }
            Job::ChangeStartup(change)
                if !(self.page == Page::Startup || (self.in_backups() && change.restore))
                    || !self
                        .startup_report
                        .as_ref()
                        .is_some_and(|r| r.permits(change)) =>
            {
                return Err("Actualisez le démarrage avant de modifier cette application.".into());
            }
            Job::FetchRelease(v) | Job::InstallRelease(v)
                if self.page != Page::Updates || self.release.as_ref() != Some(v) =>
            {
                return Err("Actualisez les versions de Sentinel.".into());
            }
            Job::Admin(
                AdminTask::Product(_)
                | AdminTask::InstallAll(_)
                | AdminTask::Applications { .. }
                | AdminTask::RepairAll { .. },
            ) => {
                return Err("Passez par l’aperçu du lot.".into());
            }
            Job::RepairAll { .. } if self.restart => {
                return Err("Redémarrez avant d’appliquer les corrections.".into());
            }
            Job::UpdateAll { keys, apps } => {
                if self.restart {
                    return Err("Redémarrez avant d’installer les mises à jour.".into());
                }
                if self.page != Page::Updates
                    || (keys.is_empty() && apps.is_none())
                    || (apps.is_some() && !self.can_upgrade_apps())
                    || (!keys.is_empty() && keys != &self.automatic_keys())
                {
                    return Err("Le lot a changé ou est vide. Actualisez les mises à jour.".into());
                }
                if !keys.is_empty() {
                    catalog::resolve_for_devices(
                        self.offers.as_deref().unwrap_or_default(),
                        keys,
                        self.devices.as_deref().unwrap_or_default(),
                    )?;
                }
            }
            Job::UpdateSelected { keys, packages } => {
                if self.restart
                    || self.page != Page::Updates
                    || (keys.is_empty() && packages.is_empty())
                    || keys != &self.keys()
                    || packages != &self.packages()
                    || packages.len() != self.selected_apps.len()
                    || packages
                        .iter()
                        .any(|p| self.applications.as_ref().is_none_or(|a| !a.contains(p)))
                {
                    return Err(
                        "Sélection vide, modifiée ou indisponible. Actualisez les mises à jour."
                            .into(),
                    );
                }
                if !keys.is_empty() {
                    catalog::resolve_for_devices(
                        self.offers.as_deref().unwrap_or_default(),
                        keys,
                        self.devices.as_deref().unwrap_or_default(),
                    )?;
                }
            }
            Job::Admin(AdminTask::CleanStore(store))
                if self.page != Page::Maintenance || self.store != Some(*store) || self.restart =>
            {
                return Err(
                    "Refaites l’analyse des composants après tout redémarrage demandé.".into(),
                );
            }
            Job::Preference(change)
                if self.page != Page::Profiles
                    || !self.preferences.contains(change)
                    || (self.in_backups()
                        && (change.before.backup.is_none()
                            || change.before.plan(change.setting)? != Some(*change))) =>
            {
                return Err("Actualisez les préférences dans Profils.".into());
            }
            Job::Admin(AdminTask::Install(keys)) => {
                if self.restart {
                    return Err("Redémarrez avant d’installer les mises à jour.".into());
                }
                if keys != &self.keys() {
                    return Err("La sélection a changé.".into());
                }
                catalog::resolve_for_devices(
                    self.offers.as_deref().unwrap_or_default(),
                    keys,
                    self.devices.as_deref().unwrap_or_default(),
                )?;
            }
            Job::GameWindows if self.page != Page::Profiles || !self.session_mode => {
                return Err("Choisissez une session temporaire dans Profils.".into());
            }
            Job::Play(req) => {
                let env = self.environment.as_ref().ok_or("Actualisez les profils.")?;
                if self.page != Page::Profiles
                    || !self.session_mode
                    || self.restart
                    || self.selected_game.as_ref() != Some(&req.game)
                    || !self.games.contains(&req.game)
                    || req.stop.requested()
                    || env.session_plan(self.selected_profile())? != req.plan
                {
                    return Err(
                        "Actualisez les fenêtres et vérifiez le profil et le jeu choisis.".into(),
                    );
                }
            }
            Job::Apply(plan) => {
                let env = self
                    .environment
                    .as_ref()
                    .ok_or("Actualisez les réglages.")?;
                if self.page != Page::Profiles
                    || self.session_mode
                    || (self.in_backups() && plan.profile != Profile::Restore)
                    || env.plan(self.selected_profile())? != **plan
                {
                    return Err("Aperçu obsolète.".into());
                }
            }
            Job::PreviewCleanup if self.page != Page::CACHE_PAGE => {
                return Err("Ouvrez d’abord la page d’estimation des caches.".into());
            }
            Job::Cleanup(preview)
                if self.page != Page::Maintenance
                    || preview.count() == 0
                    || self
                        .cleanup
                        .as_ref()
                        .map(|p| p.selected(self.cleanup_enabled))
                        .as_ref()
                        != Some(preview) =>
            {
                return Err("Relancez l’estimation du nettoyage.".into());
            }
            _ => (),
        }
        Ok(())
    }

    fn start(&mut self, job: Job) -> Task<Message> {
        if self.programs.running() {
            return self.reject("Attendez la fin de la tâche dans Applications.");
        }
        if self.storage.running() {
            return self.reject("Attendez la fin de la lecture ou arrêtez-la dans Stockage.");
        }
        if let Err(e) = self.validate(&job) {
            return self.reject(e);
        }
        self.supersede_startup(&job);
        self.origin = Some(self.page);
        self.completed_page = None;
        self.busy = Some(job.clone());
        if matches!(job, Job::Search) {
            self.review_on_open = false;
        }
        let seen = self
            .offers
            .iter()
            .flatten()
            .map(|o| o.id.to_lowercase())
            .collect();
        let optional = self.options.optional;
        let approved = crate::vendors::Consent::from_preview(self.applications.as_ref());
        let held = if matches!(job, Job::UpdateAll { apps: Some(_), .. }) {
            self.held_apps.clone()
        } else {
            Default::default()
        };
        self.step = "Préparation…".into();
        self.started = Some(std::time::Instant::now());
        self.previous_steps.clear();
        self.notice = None;
        if !matches!(job, Job::Connect) {
            self.last.remove(&self.page);
        }
        if self.page == Page::Maintenance
            || matches!(
                job,
                Job::Admin(AdminTask::Install(_))
                    | Job::UpdateAll { .. }
                    | Job::UpdateSelected { .. }
                    | Job::RepairAll { .. }
            )
        {
            self.store = None;
        }
        if self.page == Page::Diagnostics {
            self.diagnostics_filter.clear();
            self.diagnostics_issues = false;
        }
        if matches!(
            job,
            Job::Overview
                | Job::Search
                | Job::Admin(AdminTask::Install(_))
                | Job::UpdateAll { .. }
                | Job::UpdateSelected { .. }
        ) {
            self.last.remove(&Page::Devices);
        }
        match job {
            Job::Overview => {
                self.devices = None;
                self.advice.clear();
                self.selected.clear();
            }
            Job::Search
            | Job::Admin(AdminTask::Install(_))
            | Job::UpdateAll { .. }
            | Job::UpdateSelected { .. } => {
                self.offers = None;
                self.applications = None;
                self.software.clear();
                self.show_software = false;
                self.selected.clear();
                self.selected_apps.clear();
                self.update_query.clear();
                self.devices = None;
            }
            Job::Inventory => {
                self.devices = None;
                self.selected.clear();
            }
            #[cfg(not(feature = "store"))]
            Job::ReadBackups => {
                self.environment = None;
                self.preferences.clear();
                self.startup_report = None;
                self.games.clear();
                self.selected_game = None;
            }
            Job::ReadProfiles | Job::Apply(_) | Job::GameWindows | Job::Play(_) => {
                self.environment = None;
                self.games.clear();
                self.selected_game = None;
            }
            Job::Startup | Job::ChangeStartup(_) => self.startup_report = None,
            Job::PreviewCleanup | Job::Cleanup(_) => self.cleanup = None,
            _ => (),
        }
        let (send, stream) = mpsc::unbounded();
        #[cfg(not(feature = "store"))]
        let journal = self.benchmark.work(&job, self.archive.as_deref());
        let archive = self
            .archive
            .clone()
            .filter(|_| job != Job::Connect && !job.transient());
        let launch = std::thread::Builder::new()
            .name("sentinel-operation".into())
            .spawn(move || {
                let trace = std::cell::RefCell::new(
                    archive.map(|dir| history::Trace::start(&dir, job.title())),
                );
                let mut result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    work(&job, seen, optional, &held, &approved, &|s| {
                        let mut log = trace.borrow_mut();
                        if let Some(Ok(file)) = &mut *log
                            && let Err(e) = file.step(&s)
                        {
                            *log = Some(Err(e));
                        }
                        let _ = send.unbounded_send(Message::Progress(s));
                    })
                }))
                .unwrap_or_else(|_| {
                    Err("Opération interrompue. Vérifiez le dernier état de Windows.".into())
                })
                .unwrap_or_else(|e| ResultSet::failure(job.title(), e));
                #[cfg(not(feature = "store"))]
                if let Some(book) = journal {
                    book.finish(&job, &mut result);
                }
                if let Some(file) = trace.into_inner() {
                    match file.and_then(|log| log.finish(&result)) {
                        Ok(name) => result.trace = Some(name),
                        Err(e) => result.push(
                            Level::Warning,
                            "Journal d’étapes non enregistré",
                            e.to_string(),
                        ),
                    }
                }
                let _ = send.unbounded_send(Message::Completed(Arc::new(result)));
            });
        if let Err(e) = launch {
            self.busy = None;
            self.origin = None;
            return self.reject(e.to_string());
        }
        Task::batch([top(), Task::stream(stream)])
    }

    pub(crate) fn supersede_startup(&mut self, job: &Job) {
        if matches!(
            job,
            Job::CheckRelease | Job::FetchRelease(_) | Job::InstallRelease(_)
        ) {
            // Never replace a newer search or an agreed offer with a late
            // response from the background request.
            self.startup = Startup::Idle;
        }
    }

    fn remember(&mut self, entry: &Entry) {
        if crate::store::ENABLED {
            return;
        }
        if let Some(dir) = &self.archive {
            if let Err(e) = history::record(dir, entry) {
                self.notice = Some(Finding::error("Rapport non enregistré", e));
            }
        } else if cfg!(all(windows, not(test))) {
            self.notice = Some(Finding::error(
                "Rapport non enregistré",
                "Dossier local inaccessible.",
            ));
        }
        if self.page == Page::History {
            self.detail = self
                .detail
                .and_then(|i| i.checked_add(1))
                .filter(|&i| i < 30);
        }
        self.entries.insert(0, entry.clone());
        self.entries.truncate(30);
        self.held_apps = crate::winget::recent_attempts(&self.entries, crate::dates::local_now());
    }

    fn finish(&mut self, mut result: ResultSet) {
        let destination = if matches!(self.busy, Some(Job::RepairAll { .. })) {
            Page::Maintenance
        } else {
            self.operation_page()
        };
        let Some(job) = self.busy.take() else {
            return;
        };
        if matches!(job, Job::Apply(_) | Job::Play(_)) {
            self.refresh_effects();
        }
        let origin = self.origin.take().unwrap_or(self.page);
        #[cfg(not(feature = "store"))]
        self.benchmark.finish(&job, &mut result);
        if matches!(job, Job::UpdateAll { .. } | Job::UpdateSelected { .. }) {
            self.programs.invalidate();
        }
        #[cfg(all(windows, not(test)))]
        if !crate::store::ENABLED {
            self.admin = crate::windows::session();
        }
        if job == Job::Connect {
            self.step.clear();
            self.started = None;
            self.previous_steps.clear();
            self.notice = if let Some(first) = result.findings.first() {
                Some(Finding::new(
                    Level::Info,
                    "Session standard",
                    format!(
                        "{} Vous pouvez consulter les bilans et activer les droits plus tard.",
                        first.detail
                    ),
                ))
            } else if self.admin == Some(false) {
                Some(Finding::new(
                    Level::Warning,
                    "Autre compte administrateur",
                    "Les droits sont disponibles pour Windows. Les applications restent sur votre compte.",
                ))
            } else {
                None
            };
            return;
        }
        if matches!(job, Job::RepairAll { .. }) {
            self.advice.clear();
            self.last.remove(&Page::Home);
            self.last.remove(&Page::Diagnostics);
            self.last.remove(&Page::Protection);
            if self.page == origin {
                self.page = Page::Maintenance;
            }
        }
        if matches!(job, Job::GameWindows) {
            self.games = std::mem::take(&mut result.games);
        }
        if matches!(job, Job::Play(_)) && result.environment.is_none() {
            self.resume_profile = true;
        }
        #[cfg(not(feature = "store"))]
        if matches!(job, Job::ReadBackups) {
            self.preferences = std::mem::take(&mut result.preferences);
        }
        if matches!(
            job,
            Job::ReadProfiles
                | Job::Apply(_)
                | Job::GameWindows
                | Job::Play(_)
                | Job::Preference(_)
        ) {
            self.preferences = std::mem::take(&mut result.preferences);
        }
        if destination == Page::Diagnostics {
            self.diagnostics_issues = matches!(job, Job::Admin(AdminTask::Diagnostics))
                && result.level() >= Level::Warning;
            if !matches!(job, Job::Preference(_)) {
                result
                    .findings
                    .sort_by_key(|item| std::cmp::Reverse(item.level));
            }
        }
        if matches!(job, Job::Admin(AdminTask::InspectStore)) && result.level() < Level::Warning {
            self.store = result.store.filter(|s| s.can_clean());
        }
        if matches!(job, Job::Overview) {
            self.advice = std::mem::take(&mut result.advice);
            result
                .findings
                .sort_by_key(|item| std::cmp::Reverse(item.level));
        }
        if result.restart {
            self.restart = true;
        }
        // A fresh search can miss an INF-only NeedReboot flag. Never clear
        // it in this process: a genuine reboot always starts a new session.
        if let Some(item) = result
            .findings
            .iter()
            .find(|f| f.title == "Catalogue Sentinel")
        {
            self.catalog_status = item.detail.clone();
        }
        if let Some(devices) = result.devices.take() {
            self.device_page = 0;
            self.devices = Some(devices);
        }
        if let Some(offers) = result.offers.take() {
            if matches!(job, Job::Search) {
                self.category = if !offers.is_empty() && offers.iter().all(|o| o.driver.is_none()) {
                    Category::Windows
                } else {
                    Category::Drivers
                };
            }
            self.offers = Some(offers);
        }
        if job.is_update() && !matches!(job, Job::FetchRelease(_) | Job::InstallRelease(_)) {
            // A catalogue refresh requested from the overview
            // can finish before the startup query. Only a verified response
            // supersedes it. A deferred offer is never prompted twice.
            match std::mem::take(&mut result.release) {
                Lookup::Available(release) => {
                    if self.startup.checking() || self.startup.offered() {
                        self.startup = Startup::Offered;
                    }
                    #[cfg(not(feature = "store"))]
                    {
                        self.watch.schedule.checked(std::time::Instant::now(), true);
                        self.respect_reminder(&release.version);
                    }
                    self.release = Some(release);
                }
                Lookup::Current => {
                    #[cfg(not(feature = "store"))]
                    self.watch.schedule.checked(std::time::Instant::now(), true);
                    self.startup = Startup::Idle;
                    self.release = None;
                }
                Lookup::Unverified => (),
            }
        }
        if let Some(applications) = result.applications.take() {
            if (matches!(job, Job::Search) || !result.app_attempts.is_empty())
                && self.offers.as_ref().is_none_or(Vec::is_empty)
            {
                self.category = Category::Apps;
            }
            self.applications = Some(applications);
        }
        if !result.software.is_empty() {
            self.software = std::mem::take(&mut result.software);
        }
        if let Some(env) = result.environment.take() {
            self.resume_profile = env.backup.as_ref().is_some_and(|b| b.temporary);
            if self.resume_profile {
                self.session_mode = false;
                self.profile = Some(Profile::Restore);
            }
            self.environment = Some(env);
        }
        if let Some(report) = result.startup_report.take() {
            self.startup_report = Some(report);
            self.startup_page = 0;
        }
        if let Some(cleanup) = result.cleanup.take() {
            self.cleanup_enabled = [false; crate::cleanup::TARGETS.len()];
            self.cleanup = Some(cleanup);
        }
        self.notice = None;
        self.step.clear();
        self.started = None;
        self.previous_steps.clear();
        let entry = Entry::from_result(job.title(), &result);
        if !job.transient() {
            self.remember(&entry);
        }
        if destination != self.page && self.notice.is_none() {
            self.completed_page = Some(destination);
            self.notice = Some(Finding::new(
                entry.status,
                format!("{} · opération terminée", job.title()),
                format!("Résultat disponible dans « {} ».", destination.label()),
            ));
        }
        self.last.insert(destination, entry);
    }

    fn show_monitor(&self) -> bool {
        self.page == Page::Monitor
            && self.confirmation.is_none()
            && (self.busy.is_none()
                || self.operation_page() != Page::Monitor
                || self.busy == Some(Job::Connect))
    }

    pub fn update(&mut self, msg: Message) -> Task<Message> {
        if matches!(msg, Message::Workspace(workspace::Action::Frame(_))) {
            return self.handle(msg);
        }
        let before = self.page;
        let navigating = matches!(
            msg,
            Message::Go(_) | Message::Workspace(workspace::Action::Enter)
        );
        let tick = matches!(msg, Message::Tick);
        if matches!(msg, Message::Go(_)) {
            self.workspace.focus = None;
        }
        let task = self.handle(msg);
        if before != self.page {
            self.workspace
                .begin(navigating && self.effects.animate() && self.confirmation.is_none());
        }
        if self.confirmation.is_some() {
            self.workspace.focus = None;
            self.workspace.slide = None;
            self.workspace.editor = None;
        }
        let visibility = self.monitor.show(self.show_monitor());
        let poll = if tick {
            self.monitor.tick()
        } else {
            Task::none()
        };
        #[cfg(not(feature = "store"))]
        let poll = Task::batch([poll, self.monitor.activity_tick(tick)]);
        #[cfg(not(feature = "store"))]
        let poll = Task::batch([poll, self.watch_tick(tick)]);
        Task::batch([task, visibility, poll])
    }

    fn handle(&mut self, msg: Message) -> Task<Message> {
        use Message::*;
        if crate::store::ENABLED && !crate::store::permits(&msg) {
            return self.reject(crate::store::READ_ONLY);
        }
        match msg {
            #[cfg(not(feature = "store"))]
            Monitor(crate::monitor::Event::Begin)
                if matches!(
                    self.busy.as_ref().or(self.confirmation.as_ref()),
                    Some(Job::Admin(AdminTask::Benchmark))
                ) =>
            {
                return self.reject("Terminez le benchmark avant de lancer un essai du moniteur.");
            }
            Monitor(event) => return self.monitor.update(event),
            #[cfg(not(feature = "store"))]
            Watch(event) => return self.watch_event(event),
            #[cfg(not(feature = "store"))]
            OpenActivity => {
                if self.page != Page::Home
                    || self.confirmation.is_some()
                    || self.monitor.recording()
                {
                    return Task::none();
                }
                // Use normal navigation (including the origin of any running job).
                // Expand before update() syncs visibility, avoiding a redundant hardware poll.
                let navigation = self.handle(Go(Page::Monitor));
                if self.show_monitor() && !self.monitor.activity.expanded {
                    let open = self
                        .monitor
                        .activity
                        .update(crate::monitor::activity::Action::Toggle, true);
                    return Task::batch([navigation, open]);
                }
                return navigation;
            }
            #[cfg(not(feature = "store"))]
            Timeline(action) => {
                use crate::timeline::Action;
                if matches!(action, Action::Received(_)) {
                    return self.timeline.update(action);
                }
                if self.page != Page::History
                    || self.detail.is_some()
                    || self.support.is_some()
                    || self.confirmation.is_some()
                    || (!self.timeline.open && !matches!(action, Action::Toggle))
                {
                    return Task::none();
                }
                if matches!(action, Action::Preview) {
                    if self.idle() && !self.timeline.reading {
                        self.support =
                            crate::support::Preview::from_period(&self.timeline, &self.entries);
                        self.notice = None;
                        return top();
                    }
                    return Task::none();
                }
                let task = self.timeline.update(action);
                return Task::batch([task, top()]);
            }
            Workspace(action) => return self.layout_action(action),
            SystemDark(dark) => {
                self.system_dark = dark;
                self.refresh_effects();
                return Task::none();
            }
            Appearance(next) => {
                #[cfg(all(windows, not(test)))]
                {
                    self.choose_appearance(next, crate::windows::appearance::save);
                    self.system_dark = crate::windows::appearance::system_dark();
                }
                #[cfg(not(all(windows, not(test))))]
                self.choose_appearance(next, |_| true);
                return Task::none();
            }
            _ => {}
        }
        if let Programs(event) = msg {
            use crate::apps::{Event, Work};
            let available = self.busy.is_none()
                && !self.storage.running()
                && self.confirmation.is_none()
                && self.page == Page::Programs;
            if !available && !matches!(event, Event::Progress(_) | Event::Finished(_)) {
                return Task::none();
            }
            let reposition = matches!(
                event,
                Event::Page(_) | Event::Review(_) | Event::Confirm | Event::Cancel | Event::Refresh
            );
            let finished = matches!(event, Event::Finished(_)) && self.programs.running();
            let changed = finished && self.programs.work == Some(Work::Apply);
            if matches!(event, Event::Confirm) {
                self.programs.archive.clone_from(&self.archive);
            }
            let task = self
                .programs
                .update(event, available, self.admin == Some(true) && !self.restart)
                .map(Programs);
            if changed {
                self.restart |= self.programs.report.as_ref().is_some_and(|r| r.restart);
                if let Some(report) = &self.programs.report
                    && let Some(action) = report.action
                {
                    let entry = Entry::from_result(action.title(), &report.history());
                    self.remember(&entry);
                }
                self.applications = None;
                self.selected_apps.clear();
                self.software.clear();
                #[cfg(all(windows, not(test)))]
                {
                    self.admin = crate::windows::session();
                }
            }
            if finished && self.page != Page::Programs && self.notice.is_none() {
                self.completed_page = Some(Page::Programs);
                self.notice = Some(Finding::new(
                    Level::Info,
                    "Applications · tâche terminée",
                    "Consultez les résultats et les éventuelles exclusions dans Applications.",
                ));
            }
            return if reposition {
                Task::batch([task, top()])
            } else {
                task
            };
        }
        if let Storage(event) = msg {
            use crate::storage::Message as Event;
            let available = self.busy.is_none()
                && !self.programs.running()
                && self.confirmation.is_none()
                && self.page == Page::Storage;
            if (self.page != Page::Storage || self.confirmation.is_some())
                && !matches!(event, Event::Finish(_) | Event::Progress(_))
            {
                return Task::none();
            }
            let reposition = available
                && matches!(
                    event,
                    Event::Visit(_)
                        | Event::Page(_)
                        | Event::Select(_)
                        | Event::Compare
                        | Event::Scan
                        | Event::Prepare(..)
                        | Event::Saves
                        | Event::PreviewBackup
                        | Event::PreviewRestore(..)
                        | Event::BrowseDisk
                        | Event::Cancel
                        | Event::Confirm
                );
            let report_completion = self.page != Page::Storage
                && matches!(event, Event::Finish(_))
                && matches!(
                    self.storage.work,
                    Some(
                        crate::storage::Work::Scan
                            | crate::storage::Work::Duplicates
                            | crate::storage::Work::Change
                    )
                );
            #[cfg(not(feature = "store"))]
            let scanned = matches!(event, Event::Finish(Ok(_)))
                && self.storage.work == Some(crate::storage::Work::Scan);
            let task = self.storage.update(event, available).map(Storage);
            #[cfg(not(feature = "store"))]
            if scanned && let Some(tree) = self.storage.tree.as_deref() {
                self.timeline
                    .remember_scan(tree, self.storage.changes.as_deref());
            }
            if self.page != Page::Storage {
                self.storage.dismiss();
            }
            if report_completion {
                self.completed_page = Some(Page::Storage);
                self.notice = Some(if let Some(e) = &self.storage.error {
                    Finding::new(
                        Level::Warning,
                        "Opération de stockage interrompue",
                        e.as_str(),
                    )
                } else {
                    Finding::new(
                        Level::Info,
                        "Opération de stockage terminée",
                        self.storage.result.as_deref().unwrap_or(
                            "Consultez les résultats et les éventuelles exclusions dans Stockage.",
                        ),
                    )
                });
            }
            return if reposition {
                Task::batch([task, top()])
            } else {
                task
            };
        }
        #[cfg(windows)]
        if let CatalogStatus(value) = msg {
            self.catalog_status = value;
            return Task::none();
        }
        // Never expand a frozen batch between preview and consent. A new
        // preview uses the current time even after sleep or a long idle day.
        if self.busy.is_none() && self.confirmation.is_none() && !self.held_apps.is_empty() {
            let now = time::OffsetDateTime::now_utc();
            self.held_apps
                .retain(|_, a| a.until.is_none_or(|t| t > now));
        }
        if let StartupChecked(result) = msg {
            #[cfg(not(feature = "store"))]
            {
                self.watch.schedule.probing = None;
                if self.startup.checking() {
                    self.watch
                        .schedule
                        .checked(std::time::Instant::now(), result.is_ok());
                    if matches!(result, Ok(None)) {
                        self.release = None;
                    }
                }
            }
            if let Some(release) = self.startup.complete(result) {
                #[cfg(not(feature = "store"))]
                self.respect_reminder(&release.version);
                self.release = Some(release);
            }
            return Task::none();
        }
        if let Minimize = msg {
            self.monitor.minimize();
            return window::oldest().and_then(|id| window::minimize(id, true));
        }
        if matches!(msg, StopGame | Close)
            && let Some(Job::Play(req)) = &self.busy
        {
            self.close_after_game |= matches!(msg, Close);
            req.stop.request();
            self.step =
                "Fin de session demandée. Vérification des réglages avant fermeture…".into();
            return top();
        }
        if let Close = msg {
            if self.programs.plan.take().is_some() {
                return top();
            }
            if self.programs.work == Some(crate::apps::Work::Apply) {
                return self.reject("Une installation est en cours. Réduisez la fenêtre ou demandez l’arrêt entre deux produits.");
            }
            if self.storage.dismiss() {
                return top();
            }
            if self.storage.work == Some(crate::storage::Work::Change) {
                return self.reject(
                    "Attendez la fin de l’opération sur le fichier ou réduisez la fenêtre.",
                );
            }
            if self.support.take().is_some() {
                return top();
            }
            if self.busy.as_ref().is_some_and(Job::confirm) {
                return self.reject(
                    "Cette opération est en cours. Utilisez « Réduire » pour la laisser continuer.",
                );
            }
            if self.confirmation.take().is_some() {
                return top();
            }
            self.storage.cancel();
            #[cfg(not(feature = "store"))]
            if let Some(task) = self.monitor.activity.close() {
                return task;
            }
            return iced::exit();
        }
        if self.busy.is_some() {
            match msg {
                Go(page) => {
                    // Switching pages must not run a second provider or lose
                    // the owner of the in-flight task.
                    self.origin.get_or_insert(self.page);
                    self.page = page;
                    self.notice = None;
                    self.detail = None;
                    return top();
                }
                Progress(step) if step != self.step => {
                    if self.previous_steps.len() >= 4 {
                        self.previous_steps.remove(0);
                    }
                    self.previous_steps.push(std::mem::replace(&mut self.step, step));
                    return Task::none();
                }
                Completed(result) => {
                    let following = self.page == self.operation_page();
                    let quit =
                        matches!(self.busy, Some(Job::InstallRelease(_))) && result.setup_launched
                        || (matches!(self.busy, Some(Job::Play(_))) && self.close_after_game
                            && result.level() < Level::Warning
                            && result.environment.as_ref().is_some_and(|env| env.backup.is_none()));
                    self.close_after_game = false;
                    self.finish(Arc::unwrap_or_clone(result));
                    if quit {
                        #[cfg(not(feature="store"))]
                        if let Some(task) = self.monitor.activity.close() {return task;}
                        return iced::exit();
                    }
                    return if following { top() } else {Task::none()};
                }
                // Permit browsing cached results, not writes or new jobs.
                SearchStartup(_) | StartupFilter(_) | StartupPage(_) |
                Filter(_) | OnlyIssues(_) | DevicePage(_) | DiagnosticsFilter(_)
                | DiagnosticsIssues(_) | Category(_) | SearchUpdates(_) | ShowSoftware(_)
                | Detail(_) | Copy(_) | SetProfile(_) | SelectPackage(_, _) | Clear
                | SelectGroup(_, _) | Select(_, _) | SelectAll | SelectRecommended
                | Open(_) | DismissReview => (),
                Tick | Progress(_) | Confirm | Cancel | AcceptAndInstall | UpdateSentinel(_)
                | RemindLater => return Task::none(),
                _ => return self.reject("Une opération est déjà en cours. Vous pouvez consulter les autres pages et revenir au suivi."),
            }
        }
        if self.confirmation.is_some() {
            match msg {
                Open(dest @ (Destination::IntelLicense | Destination::NvidiaLicense)) => {
                    #[cfg(windows)]
                    if let Err(e) = crate::windows::open(dest) {
                        return self.reject(e);
                    }
                    #[cfg(not(windows))]
                    let _ = dest;
                }
                IncludeApps(enabled) => {
                    if self.can_upgrade_apps()
                        && let Some(Job::UpdateAll { keys, apps }) = &mut self.confirmation
                        && !keys.is_empty()
                    {
                        *apps = enabled.then_some(self.options.apps);
                    }
                }
                Cancel => {
                    self.confirmation = None;
                    self.notice = None;
                    return top();
                }
                Confirm | AcceptAndInstall
                    if matches!(msg, AcceptAndInstall) == self.needs_license() =>
                {
                    let job = self.confirmation.take().unwrap();
                    return self.start(job);
                }
                _ => (),
            }
            return Task::none();
        }
        match msg {
            ReviewUpdates if self.review_on_open => {
                self.page = Page::Updates;
                return self.start(Job::Search);
            }
            DismissReview => self.review_on_open = false,
            RemindLater if self.startup_offer().is_some() => {
                #[cfg(not(feature = "store"))]
                self.defer_offer();
                // Hide this offer, but consume an in-flight reply. It sets
                // the next deadline and may identify a different version.
                self.startup = if self.startup.checking() {
                    Startup::Checking
                } else {
                    Startup::Idle
                };
            }
            UpdateSentinel(release) if self.startup_offer() == Some(&release) => {
                self.page = Page::Updates;
                return self.start(Job::InstallRelease(release));
            }
            Go(page) => {
                self.completed_page = None;
                self.storage.dismiss();
                self.programs.plan = None;
                self.support = None;
                self.notice = None;
                self.page = page;
                self.detail = None;
                if cfg!(all(windows, not(test)))
                    && !self.storage.running()
                    && !self.programs.running()
                {
                    match page {
                        Page::Programs if !self.programs.loaded => {
                            return Task::batch([
                                top(),
                                self.update(Programs(crate::apps::Event::Refresh)),
                            ]);
                        }
                        Page::Storage if self.storage.volumes.is_empty() => {
                            return Task::batch([
                                top(),
                                self.storage
                                    .update(crate::storage::Message::Refresh, true)
                                    .map(Storage),
                            ]);
                        }
                        Page::Startup if self.startup_report.is_none() => {
                            return self.start(Job::Startup);
                        }
                        Page::Updates
                            if self.offers.is_none()
                                && self.applications.is_none()
                                && !self.last.contains_key(&page) =>
                        {
                            return self.start(Job::Search);
                        }
                        Page::Devices if self.devices.is_none() => {
                            return self.start(Job::Inventory);
                        }
                        #[cfg(not(feature = "store"))]
                        Page::Profiles
                            if self.show_backups
                                && (self.startup_report.is_none()
                                    || self.environment.is_none()) =>
                        {
                            return self.start(Job::ReadBackups);
                        }
                        Page::Profiles if self.environment.is_none() => {
                            return self.start(Job::ReadProfiles);
                        }
                        Page::Protection if !self.last.contains_key(&page) => {
                            return self.start(Job::Protection);
                        }
                        _ => (),
                    }
                }
                return top();
            }
            Request(job) => {
                if self.programs.running() {
                    return self.reject("Attendez la fin de la tâche dans Applications.");
                }
                if self.storage.running() {
                    return self
                        .reject("Attendez la fin de la lecture ou arrêtez-la dans Stockage.");
                }
                if !cfg!(windows) && !cfg!(test) {
                    return self.reject("Windows 10 ou 11 est requis.");
                }
                if let Err(e) = self.validate(&job) {
                    return self.reject(e);
                }
                if job.confirm() && !(self.admin.is_some() && job.direct()) {
                    self.confirmation = Some(job);
                    self.notice = None;
                    return top();
                }
                return self.start(job);
            }
            CleanupAge(age) => {
                if let Some(preview) = &mut self.cleanup
                    && preview.age != age
                {
                    preview.age = age;
                    self.cleanup_enabled.fill(false);
                }
            }
            CleanupAll(enabled) => {
                if let Some(preview) = &self.cleanup {
                    self.cleanup_enabled = std::array::from_fn(|i| {
                        enabled && preview.stats[i].totals(preview.age).count > 0
                    });
                }
            }
            CleanupTarget(i, enabled) => {
                if let Some(flag) = self.cleanup_enabled.get_mut(i) {
                    *flag = enabled;
                }
            }
            RequestCleanup => {
                if let Some(preview) = &self.cleanup {
                    let subset = preview.selected(self.cleanup_enabled);
                    return self.update(Request(Job::Cleanup(subset)));
                }
                return self.reject("Commencez par une estimation.");
            }
            Filter(q) => {
                self.filter = q;
                self.device_page = 0;
            }
            SearchStartup(q) => {
                self.startup_query = q.chars().take(100).collect();
                self.startup_page = 0;
            }
            StartupFilter(filter) => {
                self.startup_filter = filter;
                self.startup_page = 0;
                return top();
            }
            StartupPage(page) => {
                self.startup_page = page;
                return top();
            }
            DiagnosticsFilter(text) => self.diagnostics_filter = text.chars().take(100).collect(),
            DiagnosticsIssues(flag) => self.diagnostics_issues = flag,
            DiagnosticsMenu => {
                self.last.remove(&Page::Diagnostics);
                self.diagnostics_issues = false;
                self.diagnostics_filter.clear();
                return top();
            }
            Repair => {
                return self.update(Request(Job::RepairAll {
                    quick_scan: self.options.quick_scan,
                }));
            }
            Unknown(value) | Pinned(value) | QuickScan(value) | Optional(value)
                if self.page == Page::Profiles =>
            {
                let mut options = self.options;
                match msg {
                    Unknown(_) => options.apps.unknown = value,
                    Pinned(_) => options.apps.pinned = value,
                    QuickScan(_) => options.quick_scan = value,
                    _ => options.optional = value,
                }
                #[cfg(all(windows, not(test)))]
                if let Err(e) = crate::windows::save_options(options) {
                    return self.reject(e);
                }
                self.options = options;
                self.notice = None;
            }
            OnlyIssues(flag) => {
                self.issues_only = flag;
                self.device_page = 0;
            }
            DevicePage(index) => {
                self.device_page = index;
                return top();
            }
            Category(tab) => {
                self.category = tab;
                self.show_software = false;
                self.update_query.clear();
                return top();
            }
            SearchUpdates(value) => self.update_query = value.chars().take(100).collect(),
            ShowSoftware(value) => {
                self.show_software = value && self.category == crate::app::Category::Apps
            }
            SelectPackage(key, enabled) => {
                if !enabled {
                    self.selected_apps.remove(&key);
                } else if self
                    .applications
                    .as_ref()
                    .is_some_and(|a| a.packages.iter().any(|p| p.key() == key && a.selectable(p)))
                {
                    self.selected_apps.insert(key);
                }
            }
            InstallSelected => {
                return self.update(Request(Job::UpdateSelected {
                    keys: self.keys(),
                    packages: self.packages(),
                }));
            }
            SelectGroup(name, enabled) => {
                let keys: Vec<_> = self
                    .offers
                    .iter()
                    .flatten()
                    .filter(|o| {
                        o.driver
                            .as_ref()
                            .is_some_and(|d| crate::drivers::group(&d.class) == name)
                            && self.matches_offer(o)
                    })
                    .map(Offer::key)
                    .collect();
                if enabled {
                    return self.select_candidates(keys);
                } else {
                    self.selected.retain(|key| !keys.contains(key));
                }
            }
            Select(key, checked) => {
                if checked {
                    if self.selected.len() >= catalog::MAX_BATCH {
                        return self.reject("Sélectionnez 64 mises à jour au maximum.");
                    }
                    if self
                        .offers
                        .iter()
                        .flatten()
                        .any(|o| o.key() == key && o.blocked().is_none())
                    {
                        self.selected.insert(key);
                    }
                } else {
                    self.selected.remove(&key);
                }
            }
            Clear => {
                self.selected.clear();
                self.selected_apps.clear();
            }
            UpdateAll | AppsOnly => {
                let keys = if matches!(msg, AppsOnly) {
                    Vec::new()
                } else {
                    self.automatic_keys()
                };
                let apps = self.can_upgrade_apps().then_some(self.options.apps);
                if keys.is_empty() && apps.is_none() {
                    return self.reject(
                        "Aucune offre disponible pour ce lot. Actualisez les mises à jour.",
                    );
                }
                return self.update(Request(Job::UpdateAll { keys, apps }));
            }
            SelectRecommended | SelectAll => {
                let all = matches!(msg, SelectAll);
                if self.category == crate::app::Category::Apps {
                    if let Some(apps) = &self.applications {
                        let rows: Vec<_> = apps
                            .packages
                            .iter()
                            .filter(|p| {
                                apps.selectable(p)
                                    && self.matches_package(p)
                                    && self.attempt(p).is_none()
                            })
                            .map(|p| p.key())
                            .collect();
                        self.selected_apps.extend(rows);
                    }
                    return Task::none();
                }
                let drivers = self.category == crate::app::Category::Drivers;
                let candidates = self
                    .offers
                    .iter()
                    .flatten()
                    .filter(|o| {
                        (o.recommended() || (all && o.blocked().is_none()))
                            && o.driver.is_some() == drivers
                            && self.matches_offer(o)
                    })
                    .map(Offer::key)
                    .collect();
                return self.select_candidates(candidates);
            }
            #[cfg(not(feature = "store"))]
            Backups => {
                if self.page == Page::Profiles && self.idle() {
                    self.show_backups = !self.show_backups;
                    if self.show_backups {
                        self.session_mode = false;
                        self.profile = Some(Profile::Restore);
                        return self.start(Job::ReadBackups);
                    }
                    return top();
                }
            }
            SetProfile(p) => {
                #[cfg(not(feature = "store"))]
                {
                    self.show_backups = false;
                }
                self.profile = Some(p);
                if !p.game() {
                    self.session_mode = false;
                    self.games.clear();
                    self.selected_game = None;
                }
            }
            ToggleSession => {
                if self.page == Page::Profiles && self.idle() && self.selected_profile().game() {
                    self.session_mode = !self.session_mode;
                    self.games.clear();
                    self.selected_game = None;
                }
            }
            SelectGame(game) => {
                if self.page == Page::Profiles && self.session_mode && self.games.contains(&game) {
                    self.selected_game = Some(game);
                }
            }
            StopGame => (),
            PreviewSupport if self.page == Page::History && self.idle() => {
                if let Some(entry) = self.detail.and_then(|i| self.entries.get(i)) {
                    self.support = Some(crate::support::Preview::from_entry(entry));
                    self.notice = None;
                    return top();
                }
            }
            CancelSupport => self.support = None,
            SaveSupport if self.page == Page::History && self.idle() => {
                if let Some(preview) = self.support.as_ref() {
                    let Some(dir) = self.archive.as_deref() else {
                        return self.reject("Le dossier des rapports est indisponible.");
                    };
                    match preview.save(dir) {
                        Ok(path) => {
                            self.support = None;
                            self.completed_page = None;
                            self.notice = Some(Finding::new(
                                Level::Ok,
                                "ZIP enregistré sur ce PC",
                                path.display().to_string(),
                            ));
                            return top();
                        }
                        Err(e) => {
                            return self.reject(format!("Impossible d’enregistrer le ZIP : {e}"));
                        }
                    }
                }
            }
            SaveSupport | PreviewSupport => (),
            Detail(index) => {
                self.support = None;
                self.detail = index;
                return top();
            }
            Copy(index) => {
                if let Some(item) = self.entries.get(index) {
                    self.completed_page = None;
                    self.notice = Some(Finding::new(
                        Level::Info,
                        "Rapport copié",
                        "Vérifiez les éventuelles données personnelles avant de le partager.",
                    ));
                    return iced::clipboard::write(item.text());
                }
            }
            Open(dest) => {
                #[cfg(windows)]
                if let Err(e) = crate::windows::open(dest) {
                    return self.reject(e);
                }
                #[cfg(not(windows))]
                {
                    let _ = dest;
                    return self.reject("Lien accessible uniquement sous Windows.");
                }
            }
            #[cfg(windows)]
            CatalogStatus(_) => (),
            #[cfg(not(feature = "store"))]
            Timeline(_) | OpenActivity | Watch(_) => (),
            Appearance(_) | SystemDark(_) | Workspace(_) | Programs(_) | Storage(_)
            | Monitor(_) | StartupChecked(_) | RemindLater | UpdateSentinel(_) | ReviewUpdates
            | Minimize | Tick | Confirm | Cancel | AcceptAndInstall | Progress(_)
            | Completed(_) | Close | IncludeApps(_) | Unknown(_) | Pinned(_) | QuickScan(_)
            | Optional(_) => (),
        }
        Task::none()
    }
}
