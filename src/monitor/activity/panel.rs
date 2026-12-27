use super::*;
use crate::{app::Message, monitor::Event};
use iced::{Task, futures::channel::oneshot};
use std::{collections::BTreeSet, sync::Arc, time::Instant};

#[derive(Debug, Clone)]
pub enum Action {
    Toggle,
    Period(Period),
    Peak(Option<usize>),
    Window(i64),
    Query(String),
    Focus(String),
    Basis(Basis),
    Sort(Sort),
    ShowAll,
    Start,
    Stop,
    AskClear,
    Cancel,
    ConfirmClear,
    Loaded(Option<Arc<archive::Loaded>>),
    Saved(bool),
    Cleared(bool),
    Processes(Capture, Option<Arc<Snapshot>>),
    Sensors(Capture, Option<Temperatures>),
}

// Timestamp at request, not when iced drains its message queue. Discard
// delayed results (e.g. WMI held through sleep) instead of dating them anew.
#[derive(Clone, Copy, Debug)]
pub struct Capture {
    generation: u64,
    at: Instant,
    utc: i64,
}

impl Capture {
    pub(super) fn start(generation: u64) -> Self {
        Self {
            generation,
            at: Instant::now(),
            utc: now(),
        }
    }

    fn fresh(self, generation: u64, utc: i64, max_age: u64) -> bool {
        self.generation == generation
            && utc >= self.utc
            && utc.abs_diff(self.utc) <= max_age
            && self.at.elapsed().as_secs() <= max_age
    }
}

#[derive(Default)]
pub struct Tracker {
    pub expanded: bool,
    pub period: Period,
    pub peak: Option<usize>,
    pub selected_slot: Option<i64>,
    pub query: String,
    pub exact: bool,
    pub basis: Basis,
    pub leaders: Vec<Option<Leader>>,
    pub sort: Sort,
    pub show_all: bool,
    pub enabled: bool,
    pub confirming: bool,
    pub live: Sample,
    pub temperatures: Temperatures,
    pub summary: Bucket,
    pub trend: Vec<[Option<f64>; 3]>,
    pub last_sample: Option<i64>,
    pub last_heat: Option<i64>,
    pub failed: bool,
    pub error: Option<&'static str>,
    pub saving: bool,
    pub loading: bool,
    pub clearing: bool,
    pub loaded: bool,
    pub incomplete: bool,
    journal: Journal,
    dirty: BTreeSet<i64>,
    visible: bool,
    generation: u64,
    baseline: Option<(Instant, i64, Arc<Snapshot>)>,
    reading_apps: bool,
    reading_heat: bool,
    last_apps_request: Option<Instant>,
    last_heat_request: Option<Instant>,
    last_write: Option<Instant>,
    closing: bool,
    last_slot: Option<i64>,
    #[cfg(test)]
    test_dir: Option<std::path::PathBuf>,
    #[cfg(windows)]
    worker: Option<std::sync::mpsc::SyncSender<oneshot::Sender<Option<Snapshot>>>>,
}

fn message(action: Action) -> Message {
    Message::Monitor(Event::Activity(action))
}

fn run<T: Send + 'static>(
    work: impl FnOnce() -> Option<T> + Send + 'static,
    finish: impl Fn(Option<T>) -> Action + Send + 'static,
) -> Task<Message> {
    let (send, recv) = oneshot::channel();
    let _ = std::thread::Builder::new()
        .name("sentinel-activity".into())
        .spawn(move || {
            let _ = send.send(work());
        });
    Task::perform(recv, move |x| message(finish(x.ok().flatten())))
}

fn now() -> i64 {
    time::OffsetDateTime::now_utc().unix_timestamp()
}

// A 30 s tick can arrive a few ms "early" if iced spent longer handling
// the previous one. Waiting for the next tick would halve the sample rate.
fn due(previous: Option<Instant>, current: Instant, seconds: u64) -> bool {
    previous.is_none_or(|t| {
        current.saturating_duration_since(t) + std::time::Duration::from_millis(250)
            >= std::time::Duration::from_secs(seconds)
    })
}

impl Tracker {
    // Resolve the account folder on the file worker, never on the iced thread.
    // Tests have no access to the user's real history.
    fn location(&self) -> impl FnOnce() -> Option<std::path::PathBuf> + Send + 'static + use<> {
        #[cfg(test)]
        {
            let dir = self.test_dir.clone();
            move || dir
        }
        #[cfg(all(windows, not(test)))]
        {
            || crate::windows::local().ok()
        }
        #[cfg(all(not(windows), not(test)))]
        {
            || None
        }
    }

    #[cfg(windows)]
    fn native_readers(&self) -> bool {
        #[cfg(test)]
        {
            self.test_dir.is_some()
        }
        #[cfg(not(test))]
        {
            true
        }
    }
    pub fn active(&self) -> bool {
        self.enabled || (self.expanded && self.visible)
    }
    pub fn has_data(&self) -> bool {
        self.incomplete || !self.journal.buckets.is_empty()
    }
    pub fn selected_window(&self) -> Option<&Bucket> {
        self.peak_window()
            .or_else(|| self.journal.buckets.get(&self.selected_slot?))
    }

    fn update_leaders(&mut self, utc: i64) {
        self.leaders = self.journal.leaders(
            utc,
            self.period,
            self.sort,
            self.basis,
            &self.query,
            self.exact,
        );
        if self
            .selected_slot
            .is_some_and(|s| !self.leaders.iter().flatten().any(|l| l.start == s))
        {
            self.selected_slot = None;
        }
    }
    pub fn peak_window(&self) -> Option<&Bucket> {
        let h = self.summary.heat.get(self.peak?)?;
        if self.period == Period::Now || h.count == 0 {
            return None;
        }
        self.journal.buckets.get(&slot(h.peak_at))
    }
    pub fn ready(&self) -> bool {
        self.loaded && !self.loading && !self.clearing && !self.closing
    }
    fn reset(&mut self) {
        #[cfg(windows)]
        {
            self.worker = None;
        }
        self.generation = self.generation.wrapping_add(1);
        self.baseline = None;
        self.last_apps_request = None;
        self.last_heat_request = None;
        self.last_sample = None;
        self.last_heat = None;
        self.live = Sample::default();
        self.temperatures = Temperatures::default();
        self.failed = false;
    }

    pub fn sync(&mut self, visible: bool, tick: bool) -> Task<Message> {
        let changed = self.visible != visible;
        self.visible = visible;
        if !visible {
            self.confirming = false;
        }
        if !self.active() || self.closing {
            if changed && !self.active() {
                self.reset();
            }
            return Task::none();
        }
        let utc = now();
        if self.last_slot != Some(slot(utc)) || (changed && visible && self.expanded) {
            self.last_slot = Some(slot(utc));
            self.refresh(utc);
        }
        if !tick && !changed {
            return Task::none();
        }
        self.poll()
    }

    fn refresh(&mut self, utc: i64) {
        self.journal.prune(utc);
        self.dirty
            .retain(|start| self.journal.buckets.contains_key(start));
        if self.expanded && self.visible {
            self.summary = self.journal.summary(utc, self.period);
            self.trend = self.journal.trend(utc, self.period);
            self.update_leaders(utc);
            if self.peak_window().is_none() {
                self.peak = None;
            }
        }
    }
    fn record_at(&mut self, captured: i64, utc: i64) {
        self.dirty.insert(slot(captured));
        self.refresh(utc);
    }

    fn sample(&mut self, data: Option<Arc<Snapshot>>, at: Instant, utc: i64, received: i64) {
        self.last_sample = Some(utc);
        self.failed = data.is_none();
        let Some(next) = data else {
            self.baseline = None;
            self.live = Sample::default();
            return;
        };
        let duration = self.baseline.as_ref().map_or(0, |(before, wall, _)| {
            let ms = at.saturating_duration_since(*before).as_millis() as u64;
            // A monotonic timer can exclude suspend on some systems. Reject
            // gaps and wall-clock changes, including time going backwards.
            if utc < *wall
                || (utc - wall)
                    .unsigned_abs()
                    .saturating_mul(1000)
                    .abs_diff(ms)
                    > 2000
            {
                0
            } else {
                ms
            }
        });
        self.live = next.compare(self.baseline.as_ref().map(|(_, _, s)| s.as_ref()), duration);
        self.baseline = Some((at, utc, next));
        if self.enabled && self.live.elapsed_ms > 0 {
            self.journal
                .current_at(utc, received)
                .observe(&self.live, utc);
            self.record_at(utc, received);
        }
    }

    #[cfg(windows)]
    fn processes(&mut self, id: Capture) -> Task<Message> {
        if self.worker.is_none() {
            let (send, receive) =
                std::sync::mpsc::sync_channel::<oneshot::Sender<Option<Snapshot>>>(1);
            if std::thread::Builder::new()
                .name("sentinel-apps".into())
                .spawn(move || {
                    let mut sampler = crate::windows::monitor::activity::Sampler::default();
                    for request in receive {
                        if request.send(sampler.sample()).is_err() {
                            break;
                        }
                    }
                })
                .is_ok()
            {
                self.worker = Some(send);
            }
        }
        let (send, receive) = oneshot::channel();
        if self
            .worker
            .as_ref()
            .is_some_and(|w| w.try_send(send).is_ok())
        {
            Task::perform(receive, move |r| {
                message(Action::Processes(id, r.ok().flatten().map(Arc::new)))
            })
        } else {
            self.worker = None;
            Task::done(message(Action::Processes(id, None)))
        }
    }

    fn poll(&mut self) -> Task<Message> {
        let mut tasks = Vec::new();
        let current = Instant::now();
        if self.enabled && due(self.last_write, current, 60) {
            tasks.push(self.save());
        }
        #[cfg(windows)]
        if self.native_readers() {
            use crate::windows::monitor::activity;
            let seconds = if self.visible && self.expanded { 5 } else { 30 };
            if !self.reading_apps && due(self.last_apps_request, current, seconds) {
                self.reading_apps = true;
                let id = Capture::start(self.generation);
                self.last_apps_request = Some(id.at);
                tasks.push(self.processes(id));
            }

            if !self.reading_heat && due(self.last_heat_request, current, 60) {
                self.reading_heat = true;
                let id = Capture::start(self.generation);
                self.last_heat_request = Some(id.at);
                tasks.push(run(
                    || Some(activity::temperatures()),
                    move |x| Action::Sensors(id, x),
                ));
            }
        }
        Task::batch(tasks)
    }

    fn save(&mut self) -> Task<Message> {
        if self.saving || self.clearing || self.dirty.is_empty() {
            return Task::none();
        }
        let records = std::mem::take(&mut self.dirty)
            .into_iter()
            .filter_map(|s| self.journal.buckets.get(&s).cloned())
            .collect::<Vec<_>>();
        self.saving = true;
        self.last_write = Some(Instant::now());
        let local = self.location();
        run(
            move || {
                let path = local()?;
                for b in &records {
                    archive::save(&path, b).ok()?
                }
                Some(())
            },
            |s| Action::Saved(s.is_some()),
        )
    }

    // Called only after the application's normal close guards. Finish a
    // pending write before re-requesting a normal close; never wait on WMI.
    pub fn close(&mut self) -> Option<Task<Message>> {
        if self.saving || self.clearing || !self.dirty.is_empty() {
            self.enabled = false;
            self.closing = true;
            self.reset();
            Some(self.save())
        } else {
            None
        }
    }

    pub fn update(&mut self, event: Action, open: bool) -> Task<Message> {
        use Action::*;
        let utc = now();
        match event {
            Loaded(value) => {
                self.loading = false;
                if let Some(data) = value {
                    let loaded = Arc::unwrap_or_clone(data);
                    self.journal = loaded.journal;
                    self.incomplete = loaded.incomplete;
                    self.loaded = true;
                    self.refresh(utc);
                } else {
                    self.error = Some("Lecture impossible. Le suivi en direct reste disponible.")
                }
            }

            Saved(ok) => {
                self.saving = false;
                if !ok {
                    self.enabled = false;
                    self.dirty.clear();
                    self.error = Some(
                        "Écriture interrompue. Suivi arrêté ; les dernières mesures peuvent manquer sur disque.",
                    );
                }
                if self.closing {
                    self.closing = false;
                    return Task::done(Message::Close);
                }
                if !self.enabled {
                    return self.save();
                }
            }
            Cleared(ok) => {
                self.clearing = false;
                self.incomplete = !ok;
                if ok {
                    self.error = None;
                    self.query.clear();
                    self.exact = false;
                    self.leaders.clear();
                    self.summary = Bucket::default();
                    self.trend.clear();
                    self.selected_slot = None;
                    self.peak = None;
                    self.journal = Journal::default();
                    self.refresh(utc);
                } else {
                    self.error = Some("Effacement incomplet. Vérifiez le dossier Activite-v1.");
                }
                if self.closing {
                    self.closing = false;
                    return Task::done(Message::Close);
                }
            }
            Processes(id, data) => {
                self.reading_apps = false;
                if self.active() && id.fresh(self.generation, utc, 15) {
                    self.sample(data, id.at, id.utc, utc);
                } else {
                    self.baseline = None;
                }
            }
            Sensors(id, data) => {
                self.reading_heat = false;
                if self.active() && id.fresh(self.generation, utc, 45) {
                    self.last_heat = Some(id.utc);
                    self.temperatures = data.unwrap_or_default();
                    if self.enabled {
                        self.journal
                            .current_at(id.utc, utc)
                            .temperatures(self.temperatures, id.utc);
                        self.record_at(id.utc, utc);
                    }
                }
            }
            _ if !open || self.closing => {}
            Toggle => {
                self.expanded = !self.expanded;
                self.confirming = false;
                if !self.active() {
                    self.reset();
                }
                if self.expanded {
                    self.refresh(utc);
                    if !self.loaded && !self.loading {
                        self.loading = true;
                        self.error = None;
                        let local = self.location();
                        return Task::batch([
                            self.poll(),
                            run(
                                || Some(Arc::new(archive::load(&local()?, now()).ok()?)),
                                Loaded,
                            ),
                        ]);
                    }
                    return self.poll();
                }
            }

            _ if !self.expanded => {}
            Period(period) => {
                self.period = period;
                self.peak = None;
                self.selected_slot = None;
                self.refresh(utc);
            }
            Window(start)
                if self.period != super::Period::Now
                    && self.leaders.iter().flatten().any(|v| v.start == start) =>
            {
                self.peak = None;
                self.selected_slot = (self.selected_slot != Some(start)).then_some(start);
            }
            Peak(index) => {
                self.selected_slot = None;
                self.peak = index;
                if self.peak_window().is_none() {
                    self.peak = None;
                }
            }
            Sort(sort) => {
                self.sort = sort;
                self.update_leaders(utc);
            }
            Query(q) => {
                self.query = q.chars().filter(|c| !c.is_control()).take(128).collect();
                self.exact = false;
                self.update_leaders(utc);
            }
            Focus(name) => {
                if valid_name(&name) && self.rows().iter().any(|r| r.name == name) {
                    self.query = name;
                    self.exact = true;
                    self.peak = None;
                    self.selected_slot = None;
                    self.update_leaders(utc);
                }
            }
            Basis(basis) => {
                self.basis = basis;
                self.update_leaders(utc);
            }
            ShowAll => self.show_all = !self.show_all,
            Start if self.ready() && !self.enabled && !self.confirming && !self.saving => {
                self.reset();
                self.error = None;
                self.enabled = true;
                return self.poll();
            }
            Stop if self.enabled => {
                self.enabled = false;
                self.reset();
                return self.save();
            }
            AskClear if self.ready() && !self.enabled && !self.saving && self.has_data() => {
                self.confirming = true
            }
            Cancel => self.confirming = false,
            ConfirmClear if self.ready() && self.confirming && !self.saving && !self.enabled => {
                self.confirming = false;
                self.clearing = true;
                self.dirty.clear();
                let local = self.location();
                return run(|| archive::clear(&local()?).ok(), |s| Cleared(s.is_some()));
            }
            Start | Stop | AskClear | ConfirmClear | Window(_) => {}
        }
        Task::none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[cfg(windows)]
    #[test]
    #[ignore = "Two real background intervals; aggregates only inside a temporary test directory."]
    fn live_background() {
        use iced::futures::{StreamExt, executor::block_on};
        use iced_test::runtime::{Action as Runtime, task::into_stream};
        fn deliver(t: &mut Tracker, task: Task<Message>) {
            if let Some(mut actions) = into_stream(task) {
                while let Some(action) = block_on(actions.next()) {
                    let Runtime::Output(Message::Monitor(Event::Activity(event))) = action else {
                        panic!("Unexpected background action");
                    };
                    let next = t.update(event, true);
                    deliver(t, next);
                }
            }
        }

        let dir = tempfile::tempdir().unwrap();
        let mut t = Tracker {
            test_dir: Some(dir.path().into()),
            visible: true,
            expanded: true,
            loaded: true,
            ..Default::default()
        };
        let task = t.update(Action::Start, true);
        deliver(&mut t, task);
        assert!(t.enabled && t.baseline.is_some());
        let task = t.sync(false, false);
        deliver(&mut t, task);
        for _ in 0..2 {
            std::thread::sleep(Duration::from_secs(31));
            let task = t.sync(false, true);
            deliver(&mut t, task);
            assert!(t.active() && !t.visible && !t.failed);
            assert!(t.live.elapsed_ms >= 30_000);
        }
        let task = t.update(Action::Stop, true);
        deliver(&mut t, task);
        assert!(!t.enabled && !t.saving && t.error.is_none());
        let archive = archive::load(dir.path(), now()).unwrap();
        assert!(!archive.incomplete);
        let saved = archive.journal.summary(now(), Period::Week);
        assert!(saved.elapsed_ms >= 60_000);
        assert!(saved.apps.values().any(|a| a.cpu_ms > 0 && a.ram_peak > 0));
        println!(
            "Background verified: {} ms observed; {} groups recovered from disk; no names or identifiers logged.",
            saved.elapsed_ms,
            saved.apps.len()
        );
        let task = t.update(Action::AskClear, true);
        deliver(&mut t, task);
        let task = t.update(Action::ConfirmClear, true);
        deliver(&mut t, task);
        assert!(
            !t.has_data()
                && archive::load(dir.path(), now())
                    .unwrap()
                    .journal
                    .buckets
                    .is_empty()
        );
    }

    const BASE: i64 = 1_800_000_000;
    fn counters() -> Option<Arc<Snapshot>> {
        Some(Arc::new(Snapshot {
            cores: 2,
            ..Default::default()
        }))
    }
    #[test]
    fn scheduler_jitter_does_not_skip_an_entire_background_tick() {
        let start = Instant::now();
        assert!(due(None, start, 30));
        for seconds in [5, 30, 60] {
            let expected = start + Duration::from_secs(seconds);
            assert!(!due(
                Some(start),
                expected - Duration::from_secs(1),
                seconds
            ));
            assert!(due(
                Some(start),
                expected - Duration::from_millis(35),
                seconds
            ));
            assert!(due(
                Some(start),
                expected + Duration::from_secs(600),
                seconds
            ));
            assert!(!due(Some(expected), expected, seconds));
        }
    }

    #[test]
    fn background_stop_resume_clock_shift_and_flush_before_close() {
        let mut t = Tracker {
            loaded: true,
            expanded: true,
            enabled: true,
            ..Default::default()
        };
        let start = Instant::now();
        t.sample(counters(), start, BASE, BASE);
        t.sample(
            counters(),
            start + Duration::from_secs(30),
            BASE + 30,
            BASE + 30,
        );
        assert_eq!(
            t.journal.summary(BASE + 30, Period::Hour).elapsed_ms,
            30_000
        );
        t.sample(
            counters(),
            start + Duration::from_secs(60),
            BASE + 300,
            BASE + 300,
        );
        assert_eq!(t.live.elapsed_ms, 0);
        // No real native provider, disk or I/O operation required to verify gating.
        t.saving = true;
        assert!(t.close().is_some() && t.closing && !t.enabled);
        let _ = t.update(Action::Saved(true), false);
        assert!(!t.closing);
        let _ = t.close();
        assert!(t.saving && t.closing);
        let _ = t.update(Action::Saved(true), false);
        assert!(!t.saving && !t.closing);
        assert!(t.close().is_none());
    }

    #[test]
    fn late_or_future_counters_and_superseded_requests_do_not_fill_gaps() {
        let mut t = Tracker {
            enabled: true,
            ..Default::default()
        };
        let mut stalled = Capture::start(t.generation);
        stalled.utc -= 120;
        let _ = t.update(Action::Processes(stalled, counters()), false);
        let _ = t.update(
            Action::Sensors(stalled, Some(Temperatures::default())),
            false,
        );
        assert!(t.baseline.is_none() && t.last_heat.is_none() && !t.has_data());
        let reference = Capture::start(t.generation);
        assert!(!reference.fresh(t.generation, reference.utc - 1, 45));
        assert!(!reference.fresh(t.generation, reference.utc + 46, 45));
        assert!(reference.fresh(t.generation, reference.utc + 1, 45));
        t.reset();
        let _ = t.update(Action::Processes(reference, counters()), false);
        assert!(t.last_sample.is_none());
    }

    #[test]
    fn a_slow_sensor_cannot_discard_a_process_sample_from_the_next_quarter() {
        let mut log = Journal::default();
        log.current_at(BASE + 6, BASE + 7).elapsed_ms = 5000;
        log.current_at(BASE - 1, BASE + 8).temperatures(
            Temperatures {
                cpu: Some(51.),
                ..Default::default()
            },
            BASE - 1,
        );
        let hour = log.summary(BASE + 9, Period::Hour);
        assert_eq!(hour.elapsed_ms, 5000);
        assert_eq!(hour.heat[0].peak_at, BASE - 1);
        assert_eq!(log.buckets.len(), 2);
    }

    #[test]
    fn peak_filters_only_the_relevant_quarter_and_resets_on_period_change() {
        let utc = now();
        let mut t = Tracker {
            expanded: true,
            visible: true,
            period: Period::Day,
            ..Default::default()
        };
        for (n, temp, ms) in [(0, 52., 2000), (1, 76., 3000)] {
            let captured = utc - n * SLOT;
            let bucket = t.journal.current_at(captured, utc);
            bucket.temperatures(
                Temperatures {
                    cpu: Some(temp),
                    ..Default::default()
                },
                captured,
            );
            bucket.observe(
                &Sample {
                    apps: BTreeMap::from([(
                        "game.exe".into(),
                        Reading {
                            name: "game.exe".into(),
                            cpu: Some(temp),
                            ..Default::default()
                        },
                    )]),
                    elapsed_ms: ms,
                    ..Default::default()
                },
                captured,
            );
        }
        t.refresh(utc);
        let _ = t.update(Action::Peak(Some(0)), true);
        assert_eq!(t.peak_window().unwrap().elapsed_ms, 3000);
        assert_eq!(t.rows()[0].cpu, Some(76.));
        let _ = t.update(Action::Peak(Some(1)), true); // no GPU readings
        assert!(t.peak.is_none());
        assert_eq!(t.rows()[0].cpu, Some(66.4));
        let _ = t.update(Action::Peak(Some(0)), true);
        let _ = t.update(Action::Period(Period::Hour), true);
        assert!(t.peak.is_none());
    }

    #[test]
    fn select_a_quarter_without_a_thermometer_and_filter_by_application() {
        let utc = now() - SLOT;
        let mut t = Tracker {
            loaded: true,
            expanded: true,
            visible: true,
            period: Period::Day,
            ..Default::default()
        };
        for (time, name, cpu, gpu) in [
            (utc, "Mixage.exe", 10., 51.),
            (utc - SLOT, "jeu.exe", 55., 2.),
        ] {
            t.journal.current_at(time, utc).observe(
                &Sample {
                    apps: BTreeMap::from([(
                        name.to_lowercase(),
                        Reading {
                            name: name.into(),
                            cpu: Some(cpu),
                            gpu: Some(gpu),
                            ..Default::default()
                        },
                    )]),
                    elapsed_ms: 30_000,
                    ..Default::default()
                },
                time,
            );
        }
        t.refresh(utc);
        assert_eq!(t.leaders.iter().flatten().count(), 2);
        assert_eq!(t.leaders.iter().flatten().next().unwrap().value, 55.);
        let _ = t.update(Action::Window(slot(utc) - SLOT), true);
        assert_eq!(t.rows()[0].name, "jeu.exe");
        assert_eq!(t.rows()[0].cpu, Some(55.));
        let _ = t.update(Action::Sort(Sort::Gpu), true);
        assert_eq!(t.rows()[0].gpu, Some(2.));
        let _ = t.update(Action::Query("  MIXAGE ".into()), true);
        assert!(t.selected_slot.is_none());
        assert_eq!(t.leaders.iter().flatten().count(), 1);
        assert_eq!(t.rows().len(), 1);
        assert_eq!(t.rows()[0].gpu, Some(25.5));
        let _ = t.update(Action::Window(slot(utc)), true);
        assert_eq!(t.rows()[0].gpu, Some(51.));
        let _ = t.update(Action::Period(Period::Now), true);
        assert!(t.leaders.is_empty() && t.selected_window().is_none());
        let _ = t.update(Action::Cleared(true), false);
        assert!(t.query.is_empty() && t.summary.apps.is_empty() && !t.has_data());
    }

    #[test]
    fn focus_exact_app_and_compare_its_impact_while_present() {
        let utc = now() - SLOT;
        let mut t = Tracker {
            loaded: true,
            expanded: true,
            visible: true,
            period: Period::Week,
            ..Default::default()
        };
        let data = t.journal.current_at(utc, utc);
        for n in 0..4 {
            let mut apps = BTreeMap::new();
            apps.insert(
                "autrejeu.exe".into(),
                Reading {
                    name: "autreJeu.exe".into(),
                    cpu: Some(30.),
                    io: Some(1),
                    ..Default::default()
                },
            );
            if n < 2 {
                apps.insert(
                    "jeu.exe".into(),
                    Reading {
                        name: "Jeu.exe".into(),
                        cpu: (n == 0).then_some(90.),
                        gpu: (n == 1).then_some(60.),
                        ram: Some(1000),
                        io: Some(80),
                        ..Default::default()
                    },
                );
            }
            data.observe(
                &Sample {
                    apps,
                    elapsed_ms: 5000,
                    limited: false,
                },
                utc,
            );
        }
        t.refresh(now());
        assert_eq!(t.rows()[0].name, "autreJeu.exe");
        assert_eq!(t.rows()[1].cpu, Some(22.5));
        assert_eq!(t.leaders.iter().flatten().next().unwrap().value, 30.);
        let _ = t.update(Action::Basis(Basis::Present), true);
        let game = &t.rows()[0];
        assert_eq!(game.name, "Jeu.exe");
        assert_eq!(
            (game.cpu, game.gpu, game.ram, game.io),
            (Some(90.), Some(60.), Some(1000), Some(160))
        );
        assert_eq!(t.rows()[1].gpu, None);
        assert_eq!(t.leaders.iter().flatten().next().unwrap().value, 90.);
        let _ = t.update(Action::Window(slot(utc)), true);
        let _ = t.update(Action::Focus("unknown.exe".into()), true);
        assert!(!t.exact && t.selected_window().is_some());
        let _ = t.update(Action::Focus("Jeu.exe".into()), true);
        assert!(t.exact && t.selected_window().is_none());
        let _ = t.update(Action::Basis(Basis::Period), true);
        assert_eq!(t.rows().len(), 1);
        assert_eq!(t.rows()[0].ram, Some(500));
        assert_eq!(t.leaders.iter().flatten().next().unwrap().value, 22.5);
        let _ = t.update(Action::Sort(Sort::Io), true);
        assert_eq!(t.leaders.iter().flatten().next().unwrap().value, 160.);
        let _ = t.update(Action::Query("jeu.exe".into()), true);
        assert!(!t.exact);
        assert_eq!(t.rows().len(), 2);
    }

    #[test]
    fn no_erasure_while_writing_or_after_cancelling() {
        let mut t = Tracker {
            loaded: true,
            expanded: true,
            incomplete: true,
            saving: true,
            ..Default::default()
        };
        let _ = t.update(Action::AskClear, true);
        assert!(!t.confirming);
        let _ = t.update(Action::Saved(true), true);
        let _ = t.update(Action::AskClear, true);
        assert!(t.confirming);
        let _ = t.update(Action::Cancel, true);
        let _ = t.update(Action::ConfirmClear, true);
        assert!(!t.clearing && t.has_data());
    }
}
