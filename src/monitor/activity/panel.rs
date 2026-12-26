use super::*;
use crate::{app::Message, monitor::Event};
use iced::{Task, futures::channel::oneshot};
use std::{collections::BTreeSet, sync::Arc, time::Instant};

#[derive(Debug, Clone)]
pub enum Action {
    Toggle,
    Period(Period),
    Peak(Option<usize>),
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
    #[cfg(all(windows, not(test)))]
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

fn local() -> Option<std::path::PathBuf> {
    #[cfg(all(windows, not(test)))]
    {
        crate::windows::local().ok()
    }
    #[cfg(any(not(windows), test))]
    {
        None
    }
}

impl Tracker {
    pub fn active(&self) -> bool {
        self.enabled || (self.expanded && self.visible)
    }
    pub fn has_data(&self) -> bool {
        self.incomplete || !self.journal.buckets.is_empty()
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
        #[cfg(all(windows, not(test)))]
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

    #[cfg(all(windows, not(test)))]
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
        if self.enabled && self.last_write.is_none_or(|t| t.elapsed().as_secs() >= 60) {
            tasks.push(self.save());
        }
        #[cfg(all(windows, not(test)))]
        {
            use crate::windows::monitor::activity;
            let seconds = if self.visible && self.expanded { 5 } else { 30 };
            if !self.reading_apps
                && self
                    .last_apps_request
                    .is_none_or(|t| t.elapsed().as_secs() >= seconds)
            {
                self.reading_apps = true;
                let id = Capture::start(self.generation);
                self.last_apps_request = Some(id.at);
                tasks.push(self.processes(id));
            }

            if !self.reading_heat
                && self
                    .last_heat_request
                    .is_none_or(|t| t.elapsed().as_secs() >= 60)
            {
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
                self.refresh(utc);
            }
            Peak(index) => {
                self.peak = index;
                if self.peak_window().is_none() {
                    self.peak = None;
                }
            }
            Sort(sort) => self.sort = sort,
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
                return run(|| archive::clear(&local()?).ok(), |s| Cleared(s.is_some()));
            }
            Start | Stop | AskClear | ConfirmClear => {}
        }
        Task::none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    const BASE: i64 = 1_800_000_000;
    fn counters() -> Option<Arc<Snapshot>> {
        Some(Arc::new(Snapshot {
            cores: 2,
            ..Default::default()
        }))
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
