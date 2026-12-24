use super::*;
use iced::{Task, futures::channel::mpsc};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

pub const PAGE: usize = 12;
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Work {
    Collect,
    Measure,
    Pick,
    Apply,
}

#[derive(Clone, Debug)]
pub enum Event {
    Refresh,
    Pick,
    Forget(usize),
    Measure(usize),
    Compatible(bool),
    BySize(bool),
    SelectedOnly(bool),
    Query(String),
    Filter(Option<Source>),
    Page(usize),
    Details(usize),
    Toggle(usize, bool),
    Clear,
    Review(Action),
    Cancel,
    Confirm,
    Stop,
    Progress(String),
    Finished(Box<Result<Outcome, String>>),
}
#[derive(Clone, Debug)]
pub enum Outcome {
    Inventory(Inventory),
    Size(Identity, Size),
    Pick(Option<Product>),
    Applied(Report, Result<Inventory, String>),
}

#[derive(Default)]
pub struct Panel {
    pub data: Inventory,
    pub loaded: bool,
    pub work: Option<Work>,
    pub step: String,
    pub error: Option<String>,
    pub query: String,
    pub source: Option<Source>,
    pub compatible: bool,
    pub by_size: bool,
    pub selected_only: bool,
    pub page: usize,
    pub details: Option<usize>,
    pub selected: HashSet<Identity>,
    pub plan: Option<Plan>,
    pub report: Option<Report>,
    pub archive: Option<PathBuf>,
    stop: Arc<AtomicBool>,
    portables: Vec<PathBuf>,
}

#[cfg(windows)]
use crate::windows::apps as native;
#[cfg(not(windows))]
mod native {
    use super::*;
    pub fn collect(_: &[PathBuf], _: &dyn Fn(String)) -> Result<Inventory, String> {
        Err("Windows requis.".into())
    }
    pub fn measure(_: &Product) -> Result<Size, String> {
        Err("Windows requis.".into())
    }
    pub fn pick() -> Result<Option<Product>, String> {
        Err("Windows requis.".into())
    }
    pub fn apply(_: &Product, _: &Request) -> Result<(String, bool, Option<PathBuf>), String> {
        Err("Windows requis.".into())
    }
}

impl Panel {
    pub fn invalidate(&mut self) {
        self.selected_only = false;
        self.loaded = false;
        self.data = Inventory::default();
        self.plan = None;
        self.selected.clear();
        self.reset_filter();
    }
    pub fn running(&self) -> bool {
        self.work.is_some()
    }
    pub fn stopping(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }
    pub fn matching(&self) -> Vec<usize> {
        let q = self.query.trim().to_lowercase();
        let mut rows: Vec<usize> = self
            .data
            .rows
            .iter()
            .enumerate()
            .filter(|(_, p)| {
                (!self.selected_only || self.selected.contains(&p.id))
                    && (!self.compatible
                        || p.request(Action::Repair).is_some()
                        || p.request(Action::Remove).is_some())
                    && self.source.is_none_or(|source| {
                        p.source() == source || (source == Source::Winget && p.winget.is_some())
                    })
                    && (q.is_empty()
                        || [
                            p.name.as_str(),
                            &p.publisher,
                            &p.version,
                            p.winget.as_deref().unwrap_or_default(),
                            &p.arch,
                        ]
                        .iter()
                        .any(|v| v.to_lowercase().contains(&q)))
            })
            .map(|(i, _)| i)
            .collect();
        if self.by_size {
            rows.sort_by_key(|i| std::cmp::Reverse(self.data.rows[*i].size.bytes()));
        }
        rows
    }
    pub fn permitted(&self, action: Action) -> bool {
        !self.selected.is_empty()
            && self
                .data
                .rows
                .iter()
                .filter(|p| self.selected.contains(&p.id))
                .all(|p| p.request(action).is_some())
    }
    fn task(
        &mut self,
        work: Work,
        perform: impl FnOnce(&AtomicBool, &dyn Fn(String)) -> Result<Outcome, String> + Send + 'static,
    ) -> Task<Event> {
        self.stop = Arc::default();
        self.work = Some(work);
        self.error = None;
        self.step = "Préparation…".into();
        let stop = self.stop.clone();
        let (sender, stream) = mpsc::unbounded();
        let started = std::thread::Builder::new()
            .name("sentinel-apps".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    perform(&stop, &|step| {
                        if sender.unbounded_send(Event::Progress(step)).is_err() {
                            stop.store(true, Ordering::Release);
                        }
                    })
                }))
                .unwrap_or_else(|_| {
                    Err("Tâche interrompue. Vérifiez l’état avant de réessayer.".into())
                });
                let _ = sender.unbounded_send(Event::Finished(Box::new(result)));
            });
        if let Err(e) = started {
            self.work = None;
            self.error = Some(e.to_string());
            return Task::none();
        }
        Task::stream(stream)
    }
    fn reset_filter(&mut self) {
        self.page = 0;
        self.details = None;
    }
    fn finish(&mut self, result: Result<Outcome, String>) {
        let Some(work) = self.work.take() else {
            return;
        };
        self.step.clear();
        let data = match result {
            Ok(Outcome::Size(id, size)) => {
                if let Some(p) = self.data.rows.iter_mut().find(|p| p.id == id) {
                    p.size = size;
                }
                return;
            }
            Ok(Outcome::Pick(value)) => {
                if let Some(p) = value
                    && let Identity::Portable(path) = &p.id
                {
                    if !self
                        .portables
                        .iter()
                        .any(|f| f.as_os_str().eq_ignore_ascii_case(path.as_os_str()))
                    {
                        self.portables.push(path.clone());
                        self.data.rows.push(p);
                    }
                    self.query.clear();
                    self.compatible = false;
                    self.selected_only = false;
                    self.source = Some(Source::Portable);
                    self.reset_filter();
                }
                return;
            }
            Ok(Outcome::Applied(report, data)) => {
                self.report = Some(report);
                data
            }
            Ok(Outcome::Inventory(data)) => Ok(data),
            Err(e) => Err(e),
        };
        if matches!(work, Work::Pick | Work::Measure) {
            self.error = data.err();
            return;
        }
        self.selected.clear();
        self.selected_only = false;
        self.reset_filter();
        self.plan = None;
        self.data = Inventory::default();
        match data {
            Ok(inventory) => {
                self.data = inventory;
                self.loaded = true;
            }
            Err(e) => {
                self.error = Some(e);
                self.loaded = false;
            }
        }
    }

    pub fn update(&mut self, msg: Event, available: bool, authorized: bool) -> Task<Event> {
        use Event::*;
        if crate::store::ENABLED && matches!(msg, Review(_) | Confirm) {
            return Task::none();
        }
        match msg {
            Finished(result) => self.finish(*result),
            Progress(step) if self.running() => self.step = step,
            Stop if self.work == Some(Work::Apply) => self.stop.store(true, Ordering::Release),
            Cancel => self.plan = None,
            _ if !available || self.running() => (),
            Confirm => {
                if let Some(plan) = self.plan.take()
                    && authorized
                {
                    let Ok(check) = Plan::from_selection(&self.data, &self.selected, plan.action)
                    else {
                        self.error = Some("Sélection obsolète.".into());
                        return Task::none();
                    };
                    if check.rows != plan.rows {
                        self.error = Some("Sélection modifiée.".into());
                        return Task::none();
                    }
                    let paths = self.portables.clone();
                    let archive = self.archive.clone();
                    self.report = None;
                    return self.task(Work::Apply, move |stop, notify| {
                        let trace =
                            std::cell::RefCell::new(archive.map(|dir| {
                                crate::history::Trace::start(&dir, plan.action.title())
                            }));
                        let mut report = execute(&plan, stop, native::apply, &|step| {
                            let mut state = trace.borrow_mut();
                            if let Some(Ok(log)) = &mut *state
                                && let Err(e) = log.step(&step)
                            {
                                *state = Some(Err(e));
                            }
                            notify(step);
                        });
                        if let Some(trace) = trace.into_inner() {
                            match trace.and_then(|log| log.finish(&report.history())) {
                                Ok(name) => report.trace = Some(name),
                                Err(_) => report.log_error = true,
                            }
                        }
                        notify("Contrôle de l’inventaire après opération".into());
                        Ok(Outcome::Applied(report, native::collect(&paths, notify)))
                    });
                }
            }
            _ if self.plan.is_some() => (),
            Refresh => {
                let paths = self.portables.clone();
                return self.task(Work::Collect, move |_, notify| {
                    native::collect(&paths, notify).map(Outcome::Inventory)
                });
            }
            Pick if self.portables.len() < 100 => {
                return self.task(Work::Pick, |_, _| native::pick().map(Outcome::Pick));
            }
            Pick => self.error = Some("Limite de 100 portables par session.".into()),
            Compatible(v) => {
                self.compatible = v;
                self.reset_filter();
            }
            BySize(v) => {
                self.by_size = v;
                self.reset_filter();
            }
            SelectedOnly(v) => {
                self.selected_only = v && !self.selected.is_empty();
                self.reset_filter();
            }
            Measure(i) => {
                if let Some(p) = self.data.rows.get(i).cloned()
                    && p.location.is_some()
                    && p.source() != Source::Portable
                {
                    return self.task(Work::Measure, move |_, notify| {
                        notify(format!("Mesure du dossier · {}", p.name));
                        Ok(Outcome::Size(p.id.clone(), native::measure(&p)?))
                    });
                }
            }
            Forget(i) => {
                if let Some(Identity::Portable(path)) = self.data.rows.get(i).map(|p| &p.id) {
                    self.portables.retain(|p| p != path);
                    self.data.rows.remove(i);
                    self.reset_filter();
                }
            }
            Query(q) => {
                self.query = q;
                self.reset_filter();
            }
            Filter(s) => {
                self.source = s;
                self.reset_filter();
            }
            Page(i) if i <= self.matching().len().saturating_sub(1) / PAGE => {
                self.page = i;
                self.details = None;
            }
            Details(i) if i < self.data.rows.len() => {
                self.details = (self.details != Some(i)).then_some(i)
            }
            Toggle(i, on) => {
                if let Some(p) = self.data.rows.get(i)
                    && (p.request(Action::Repair).is_some() || p.request(Action::Remove).is_some())
                {
                    self.error = None;
                    if !on {
                        self.selected.remove(&p.id);
                        if self.selected_only {
                            if self.selected.is_empty() {
                                self.selected_only = false;
                            }
                            self.page = self
                                .page
                                .min(self.matching().len().saturating_sub(1) / PAGE);
                        }
                    } else if self.selected.len() >= MAX_BATCH {
                        self.error = Some(format!("Limite de {MAX_BATCH} produits par lot."));
                    } else {
                        self.selected.insert(p.id.clone());
                    }
                }
            }
            Clear => {
                self.selected.clear();
                self.selected_only = false;
                self.error = None;
            }
            Review(action) if authorized => {
                match Plan::from_selection(&self.data, &self.selected, action) {
                    Ok(plan) => {
                        self.error = None;
                        self.plan = Some(plan);
                    }
                    Err(e) => self.error = Some(e),
                }
            }
            _ => (),
        }
        Task::none()
    }
}
