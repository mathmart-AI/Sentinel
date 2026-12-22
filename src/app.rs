use crate::{
    Destination,
    catalog::{self, Device, Offer},
    cleanup::Preview,
    history::{self, Entry},
    model::{AdminTask, Finding, Job, Level, ResultSet},
    profiles::{Environment, Profile},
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
    Updates,
    Protection,
    Diagnostics,
    Profiles,
    Maintenance,
    History,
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
    Go(Page),
    Request(Job),
    Confirm,
    Cancel,
    Consent(bool),
    Close,
    CleanupTarget(usize, bool),
    RequestCleanup,
    Detail(Option<usize>),
    SetProfile(Profile),
    Filter(String),
    OnlyIssues(bool),
    DiagnosticsFilter(String),
    DiagnosticsIssues(bool),
    DiagnosticsMenu,
    TogglePreferences,
    Category(Category),
    Select(String, bool),
    SelectRecommended,
    SelectAll,
    UpdateAll,
    AppsOnly,
    IncludeApps(bool),
    Unknown(bool),
    Pinned(bool),
    QuickScan(bool),
    RepairPreferences(bool),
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
    pub page: Page,
    pub busy: Option<Job>,
    pub step: String,
    pub previous_steps: Vec<String>,
    started: Option<std::time::Instant>,
    pub confirmation: Option<Job>,
    pub consent: bool,
    pub selected: HashSet<String>,
    pub filter: String,
    pub issues_only: bool,
    pub diagnostics_filter: String,
    pub diagnostics_issues: bool,
    pub show_preferences: bool,
    pub preferences: Vec<crate::preferences::Change>,
    pub device_page: usize,
    pub category: Category,
    pub devices: Option<Vec<Device>>,
    pub offers: Option<Vec<Offer>>,
    pub applications: Option<crate::winget::Preview>,
    pub repair_options: Vec<crate::preferences::Change>,
    pub environment: Option<Environment>,
    pub profile: Option<Profile>,
    pub cleanup: Option<Preview>,
    pub store: Option<crate::components::Store>,
    pub cleanup_enabled: [bool; crate::cleanup::TARGETS.len()],
    pub entries: Vec<Entry>,
    pub detail: Option<usize>,
    pub last: HashMap<Page, Entry>,
    pub notice: Option<Finding>,
    pub restart: bool,
    pub advice: std::collections::BTreeSet<crate::model::Advice>,
    archive: Option<PathBuf>,
}

pub fn run() -> iced::Result {
    let rgba = include_bytes!(concat!(env!("OUT_DIR"), "/icon.rgba")).to_vec();
    iced::application(App::new, App::update, App::view)
        .default_font(crate::ui::BODY)
        .title("Sentinel   ·   Maintenance Windows")
        .window(window::Settings {
            size: iced::Size::new(1150., 775.),
            min_size: Some(iced::Size::new(880., 580.)),
            icon: window::icon::from_rgba(rgba, 64, 64).ok(),
            exit_on_close_request: false,
            ..Default::default()
        })
        .centered()
        .theme(|_: &App| crate::ui::theme())
        .subscription(|app: &App| {
            let close = window::close_requests().map(|_| Message::Close);
            if app.busy.is_some() {
                Subscription::batch([close, Subscription::run(timer)])
            } else {
                close
            }
        })
        .run()
}

// Only tick while a job is active. The channel is closed by iced on completion.
fn timer() -> mpsc::UnboundedReceiver<Message> {
    let (sender, receiver) = mpsc::unbounded();
    let _ = std::thread::Builder::new()
        .name("sentinel-elapsed".into())
        .spawn(move || {
            while !sender.is_closed() {
                std::thread::sleep(std::time::Duration::from_secs(1));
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
fn work(job: &Job, progress: &crate::model::Progress) -> Result<ResultSet, String> {
    let mut result = crate::windows::execute(job, progress)?;
    if matches!(job, Job::Admin(AdminTask::Diagnostics)) {
        // HKCU must be read by the interactive account, even when UAC accepted
        // a different administrator's credentials. Never forward its backup.
        for extra in [Job::Tuning, Job::Registry] {
            match crate::windows::execute(&extra, progress) {
                Ok(more) => result.include_diagnostic(more),
                Err(e) => result.error(extra.title(), e),
            }
        }
    }
    if matches!(
        job,
        Job::Admin(AdminTask::Install(_)) | Job::UpdateAll { .. }
    ) && !result.restart
    {
        match crate::windows::execute(&Job::Inventory, progress) {
            Ok(devices) => {
                result.devices = devices.devices;
                result.findings.extend(devices.findings);
            }
            Err(e) => result.error("Inventaire après installation", e),
        }
    }
    Ok(result)
}

#[cfg(not(windows))]
fn work(_: &Job, _: &crate::model::Progress) -> Result<ResultSet, String> {
    Err("Cette opération nécessite Windows 10 ou 11.".into())
}

impl App {
    fn new() -> Self {
        #[cfg(windows)]
        {
            let mut app = Self::default();
            match archive().and_then(|dir| {
                app.archive = Some(dir.clone());
                history::read(&dir).map_err(|e| e.to_string())
            }) {
                Ok(items) => app.entries = items,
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

    pub fn selection(&self) -> Vec<&Offer> {
        self.offers
            .iter()
            .flatten()
            .filter(|o| self.selected.contains(&o.key()))
            .collect()
    }
    pub fn keys(&self) -> Vec<String> {
        self.selection().iter().map(|o| o.key()).collect()
    }
    pub fn needs_license(&self) -> bool {
        matches!(
            self.confirmation,
            Some(Job::UpdateAll { apps: Some(_), .. })
        ) || (matches!(
            self.confirmation,
            Some(Job::Admin(AdminTask::Install(_)) | Job::UpdateAll { .. })
        ) && self.selection().iter().any(|o| o.license.is_some()))
    }

    pub fn can_upgrade_apps(&self) -> bool {
        self.applications.as_ref().is_some_and(|p| p.can_upgrade)
    }

    pub fn automatic_keys(&self) -> Vec<String> {
        let offers = self.offers.as_deref().unwrap_or_default();
        let reasons = catalog::exclusions(offers, self.devices.as_deref().unwrap_or_default());
        offers
            .iter()
            .zip(reasons)
            .filter(|(_, reason)| reason.is_none())
            .map(|(offer, _)| offer.key())
            .collect()
    }
    pub fn selected_profile(&self) -> Profile {
        self.profile.unwrap_or(Profile::Gaming)
    }

    fn reject(&mut self, message: impl Into<String>) -> Task<Message> {
        self.notice = Some(Finding::new(Level::Warning, "Action non lancée", message));
        top()
    }

    fn validate(&self, job: &Job) -> Result<(), String> {
        if let Job::Admin(admin) = job {
            admin.validate()?;
        }
        match job {
            Job::Admin(AdminTask::InstallAll(_) | AdminTask::RepairAll { .. }) => {
                return Err("Passez par l’aperçu du lot.".into());
            }
            Job::PlanRepairs | Job::RepairAll { .. } if self.restart => {
                return Err("Redémarrez avant d’appliquer les corrections.".into());
            }
            Job::RepairAll { preferences, .. } => {
                if !preferences.is_empty()
                    && (preferences != &self.repair_options
                        || preferences.iter().any(|change| {
                            change.before.backup.is_some()
                                || change.after != Some(change.setting.target())
                        }))
                {
                    return Err("Refaites l’aperçu des corrections.".into());
                }
            }
            Job::UpdateAll { keys, apps } => {
                if self.restart {
                    return Err("Redémarrez avant d’installer les mises à jour.".into());
                }
                if self.page != Page::Updates
                    || (keys.is_empty() && apps.is_none())
                    || (apps.is_some() && !self.can_upgrade_apps())
                    || keys != &self.keys()
                    || (!keys.is_empty() && keys != &self.automatic_keys())
                {
                    return Err("Le lot a changé ou est vide. Actualisez les mises à jour.".into());
                }
                if !keys.is_empty() {
                    catalog::resolve(self.offers.as_deref().unwrap_or_default(), keys)?;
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
                if self.page != Page::Diagnostics || !self.preferences.contains(change) =>
            {
                return Err(
                    "Relancez l’audit du registre avant de corriger cette préférence.".into(),
                );
            }
            Job::Admin(AdminTask::Install(keys)) => {
                if self.restart {
                    return Err("Redémarrez avant d’installer les mises à jour.".into());
                }
                if keys != &self.keys() {
                    return Err("La sélection a changé.".into());
                }
                catalog::resolve(self.offers.as_deref().unwrap_or_default(), keys)?;
            }
            Job::Apply(plan) => {
                let env = self
                    .environment
                    .as_ref()
                    .ok_or("Actualisez les réglages.")?;
                if env.plan(self.selected_profile())? != **plan {
                    return Err("Aperçu obsolète.".into());
                }
            }
            Job::Cleanup(preview)
                if preview.count() == 0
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
        if let Err(e) = self.validate(&job) {
            return self.reject(e);
        }
        self.busy = Some(job.clone());
        self.step = "Préparation…".into();
        self.started = Some(std::time::Instant::now());
        self.previous_steps.clear();
        self.notice = None;
        if !matches!(job, Job::PlanRepairs) {
            self.last.remove(&self.page);
        }
        if self.page == Page::Maintenance
            || matches!(
                job,
                Job::Admin(AdminTask::Install(_)) | Job::UpdateAll { .. } | Job::RepairAll { .. }
            )
        {
            self.store = None;
        }
        if self.page == Page::Diagnostics && !matches!(job, Job::PlanRepairs) {
            self.diagnostics_filter.clear();
            self.diagnostics_issues = false;
            self.show_preferences = false;
            self.preferences.clear();
        }
        if matches!(
            job,
            Job::Overview | Job::Search | Job::Admin(AdminTask::Install(_)) | Job::UpdateAll { .. }
        ) {
            self.last.remove(&Page::Devices);
        }
        match job {
            Job::Overview => {
                self.devices = None;
                self.advice.clear();
                self.selected.clear();
            }
            Job::Search | Job::Admin(AdminTask::Install(_)) | Job::UpdateAll { .. } => {
                self.offers = None;
                self.applications = None;
                self.selected.clear();
                self.devices = None;
            }
            Job::Inventory => {
                self.devices = None;
                self.selected.clear();
            }
            Job::ReadProfiles | Job::Apply(_) => self.environment = None,
            Job::PreviewCleanup | Job::Cleanup(_) => self.cleanup = None,
            _ => (),
        }
        let (send, stream) = mpsc::unbounded();
        let archive = self.archive.clone().filter(|_| {
            !matches!(
                job,
                Job::PlanRepairs | Job::ReadProfiles | Job::PreviewCleanup
            )
        });
        let launch = std::thread::Builder::new()
            .name("sentinel-operation".into())
            .spawn(move || {
                let trace = std::cell::RefCell::new(
                    archive.map(|dir| history::Trace::start(&dir, job.title())),
                );
                let mut result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    work(&job, &|s| {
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
            return self.reject(e.to_string());
        }
        Task::batch([top(), Task::stream(stream)])
    }

    fn finish(&mut self, mut result: ResultSet) {
        let Some(job) = self.busy.take() else {
            return;
        };
        if matches!(job, Job::PlanRepairs) {
            self.step.clear();
            self.started = None;
            self.previous_steps.clear();
            self.consent = false;
            self.repair_options = result
                .preferences
                .into_iter()
                .filter(|change| {
                    change.before.backup.is_none() && change.after == Some(change.setting.target())
                })
                .collect();
            if result.findings.iter().any(|f| f.level >= Level::Error) {
                self.notice = Some(Finding::new(
                    Level::Warning,
                    "Aperçu partiel",
                    "Certaines préférences n’ont pas pu être vérifiées et ne seront pas modifiées.",
                ));
            }
            self.confirmation = Some(Job::RepairAll {
                quick_scan: false,
                preferences: self.repair_options.clone(),
            });
            return;
        }
        if matches!(job, Job::RepairAll { .. }) {
            self.repair_options.clear();
            self.advice.clear();
            self.preferences.clear();
            self.last.remove(&Page::Home);
            self.last.remove(&Page::Diagnostics);
            self.last.remove(&Page::Protection);
            self.page = Page::Maintenance;
        }
        if self.page == Page::Diagnostics {
            self.preferences = std::mem::take(&mut result.preferences);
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
        if matches!(job, Job::Overview | Job::Search) && result.level() < Level::Error {
            self.restart = result.restart;
        }
        if let Some(devices) = result.devices.take() {
            self.device_page = 0;
            self.devices = Some(devices);
        }
        if let Some(offers) = result.offers.take() {
            self.category = if !offers.is_empty() && offers.iter().all(|o| o.driver.is_none()) {
                Category::Windows
            } else {
                Category::Drivers
            };
            self.offers = Some(offers);
        }
        if let Some(applications) = result.applications.take() {
            if self.offers.as_ref().is_none_or(Vec::is_empty) {
                self.category = Category::Apps;
            }
            self.applications = Some(applications);
        }
        if let Some(env) = result.environment.take() {
            self.environment = Some(env);
        }
        if let Some(cleanup) = result.cleanup.take() {
            self.cleanup_enabled = cleanup.counts.map(|(count, _)| count > 0);
            self.cleanup = Some(cleanup);
        }
        self.notice = None;
        self.step.clear();
        self.started = None;
        self.previous_steps.clear();
        let entry = Entry::from_result(job.title(), &result);
        if !matches!(job, Job::ReadProfiles | Job::PreviewCleanup) {
            if let Some(dir) = &self.archive {
                if let Err(e) = history::record(dir, &entry) {
                    self.notice = Some(Finding::error("Rapport non enregistré", e));
                }
            } else if cfg!(windows) {
                self.notice = Some(Finding::error(
                    "Rapport non enregistré",
                    "Dossier local inaccessible.",
                ));
            }
            self.entries.insert(0, entry.clone());
            self.entries.truncate(30);
        }
        self.last.insert(self.page, entry);
    }

    pub fn update(&mut self, msg: Message) -> Task<Message> {
        use Message::*;
        if let Close = msg {
            if self.busy.as_ref().is_some_and(Job::confirm) {
                return self
                    .reject("Attendez la fin de l’opération en cours avant de fermer Sentinel.");
            }
            if self.confirmation.take().is_some() {
                self.consent = false;
                return top();
            }
            return iced::exit();
        }
        if self.busy.is_some() {
            match msg {
                Progress(step) if step != self.step => {
                    if self.previous_steps.len() >= 4 {
                        self.previous_steps.remove(0);
                    }
                    self.previous_steps
                        .push(std::mem::replace(&mut self.step, step));
                }
                Completed(result) => {
                    self.finish(Arc::unwrap_or_clone(result));
                    return top();
                }
                _ => (),
            }
            return Task::none();
        }
        if self.confirmation.is_some() {
            match msg {
                Consent(value) => self.consent = value,
                IncludeApps(enabled) => {
                    if let Some(Job::UpdateAll { keys, apps }) = &mut self.confirmation
                        && !keys.is_empty()
                        && self.applications.as_ref().is_some_and(|p| p.can_upgrade)
                    {
                        *apps = enabled.then(crate::winget::Options::default);
                        self.consent = false;
                    }
                }
                Unknown(value) | Pinned(value) => {
                    if let Some(Job::UpdateAll {
                        apps: Some(options),
                        ..
                    }) = &mut self.confirmation
                    {
                        if matches!(msg, Unknown(_)) {
                            options.unknown = value;
                        } else {
                            options.pinned = value;
                        }
                        self.consent = false;
                    }
                }
                QuickScan(value) => {
                    if let Some(Job::RepairAll { quick_scan, .. }) = &mut self.confirmation {
                        *quick_scan = value;
                    }
                }
                RepairPreferences(enabled) => {
                    if let Some(Job::RepairAll { preferences, .. }) = &mut self.confirmation {
                        *preferences = if enabled {
                            self.repair_options.clone()
                        } else {
                            Vec::new()
                        };
                    }
                }
                Cancel => {
                    self.confirmation = None;
                    self.consent = false;
                    self.notice = None;
                    return top();
                }
                Confirm if self.consent || !self.needs_license() => {
                    let job = self.confirmation.take().unwrap();
                    self.consent = false;
                    return self.start(job);
                }
                _ => (),
            }
            return Task::none();
        }
        match msg {
            Go(page) => {
                self.notice = None;
                self.page = page;
                self.detail = None;
                if cfg!(all(windows, not(test))) {
                    match page {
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
                if !cfg!(windows) && !cfg!(test) {
                    return self.reject("Windows 10 ou 11 est requis.");
                }
                if let Err(e) = self.validate(&job) {
                    return self.reject(e);
                }
                if job.confirm() {
                    self.confirmation = Some(job);
                    self.consent = false;
                    self.notice = None;
                    return top();
                }
                return self.start(job);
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
            DiagnosticsFilter(text) => self.diagnostics_filter = text.chars().take(100).collect(),
            DiagnosticsIssues(flag) => self.diagnostics_issues = flag,
            DiagnosticsMenu => {
                self.last.remove(&Page::Diagnostics);
                self.preferences.clear();
                self.show_preferences = false;
                self.diagnostics_issues = false;
                self.diagnostics_filter.clear();
                return top();
            }
            TogglePreferences => self.show_preferences = !self.show_preferences,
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
                return top();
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
            Clear => self.selected.clear(),
            UpdateAll | AppsOnly => {
                let keys = if matches!(msg, AppsOnly) {
                    Vec::new()
                } else {
                    self.automatic_keys()
                };
                let apps = self
                    .can_upgrade_apps()
                    .then(crate::winget::Options::default);
                if keys.is_empty() && apps.is_none() {
                    return self.reject(
                        "Aucune offre disponible pour ce lot. Actualisez les mises à jour.",
                    );
                }
                self.selected = keys.iter().cloned().collect();
                return self.update(Request(Job::UpdateAll { keys, apps }));
            }
            SelectRecommended | SelectAll => {
                let all = matches!(msg, SelectAll);
                if self.category == crate::app::Category::Apps {
                    return Task::none();
                }
                let drivers = self.category == crate::app::Category::Drivers;
                let devices = self.devices.as_deref().unwrap_or_default();
                let mut skipped = false;
                let mut candidates: Vec<_> = self
                    .offers
                    .iter()
                    .flatten()
                    .filter(|o| {
                        (o.recommended() || (all && o.blocked().is_none()))
                            && o.driver.is_some() == drivers
                            && !o.older_than_installed(devices)
                    })
                    .collect();
                candidates.sort_by_key(|o| o.optional);
                for o in candidates {
                    let mut keys = self.keys();
                    let key = o.key();
                    if self.selected.contains(&key) {
                        continue;
                    }
                    if keys.len() >= catalog::MAX_BATCH {
                        skipped = true;
                        break;
                    }
                    keys.push(key.clone());
                    if catalog::resolve(self.offers.as_deref().unwrap_or_default(), &keys).is_ok() {
                        self.selected.insert(key);
                    } else {
                        skipped = true;
                    }
                }
                if skipped {
                    self.notice = Some(Finding::new(
                        Level::Warning,
                        "Sélection limitée",
                        "Certains paquets sont incompatibles entre eux, en double ou au-delà de la limite de 64. Vérifiez la liste.",
                    ));
                    return top();
                }
            }
            SetProfile(p) => self.profile = Some(p),
            Detail(index) => {
                self.detail = index;
                return top();
            }
            Copy(index) => {
                if let Some(item) = self.entries.get(index) {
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
            Tick | Confirm | Cancel | Consent(_) | Progress(_) | Completed(_) | Close
            | IncludeApps(_) | Unknown(_) | Pinned(_) | QuickScan(_) | RepairPreferences(_) => (),
        }
        Task::none()
    }
}
