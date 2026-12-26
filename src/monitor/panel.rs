use super::*;
use crate::{app::Message, model::Finding};
use iced::{Task, window};
use std::sync::Arc;
#[cfg(windows)]
use {iced::futures::channel::oneshot, std::sync::mpsc};

#[derive(Debug)]
pub struct Sensors {
    pub stamp: Stamp,
    pub findings: Vec<Finding>,
}

#[derive(Clone, Debug)]
pub enum Event {
    #[cfg(not(feature = "store"))]
    Activity(activity::Action),
    Frames(frames::Action),
    Compare,
    Begin,
    CancelTrial,
    ClearTrials,
    Toggle,
    Reset,
    Span(Span),
    Minimized(bool),
    Sample(u64, Option<Arc<Frame>>),
    Sensors(u64, Option<Arc<Sensors>>),
}

#[derive(Default)]
pub struct Panel {
    #[cfg(not(feature = "store"))]
    pub activity: activity::Tracker,
    pub imports: frames::Imports,
    pub comparison: Comparison,
    pub charts: BTreeMap<Device, Chart>,
    pub unavailable: Vec<(&'static str, Missing)>,
    pub span: Span,
    pub paused: bool,
    pub last: Option<Stamp>,
    pub sensors: Option<Arc<Sensors>>,
    pub failed: bool,
    pub sensors_failed: bool,
    pub limited: bool,
    open: bool,
    minimized: bool,
    generation: u64,
    gap: bool,
    sampling: Option<Instant>,
    reading_sensors: bool,
    requested_sensors: Option<Instant>,
    #[cfg(windows)]
    worker: Option<mpsc::SyncSender<oneshot::Sender<Frame>>>,
    // Only the explicit, ignored Windows integration test may touch hardware.
    // Ordinary render/navigation tests keep their deterministic fixtures.
    #[cfg(all(windows, test))]
    pub(crate) test_native: bool,
}

impl Panel {
    pub fn background(&self) -> bool {
        #[cfg(not(feature = "store"))]
        {
            self.activity.enabled
        }
        #[cfg(feature = "store")]
        {
            false
        }
    }

    #[cfg(not(feature = "store"))]
    pub fn activity_tick(&mut self, tick: bool) -> Task<Message> {
        self.activity.sync(self.open && !self.minimized, tick)
    }

    pub fn recording(&self) -> bool {
        self.comparison.active.is_some()
    }

    pub fn running(&self) -> bool {
        self.recording() || (self.open && !self.minimized && !self.paused && !self.activity_open())
    }
    pub fn activity_open(&self) -> bool {
        #[cfg(not(feature = "store"))]
        {
            self.activity.expanded
        }
        #[cfg(feature = "store")]
        {
            false
        }
    }

    pub fn delayed(&self) -> bool {
        self.running() && self.sampling.is_some_and(|start| start.elapsed() > GAP)
    }

    pub fn sensors_delayed(&self) -> bool {
        self.running()
            && self.reading_sensors
            && self
                .requested_sensors
                .is_some_and(|t| t.elapsed() > Duration::from_secs(10))
    }

    pub fn now(&self) -> Instant {
        let now = Instant::now();
        // Anchor the x-axis to the newest frame. Redrawing for a pointer
        // move must not make the plots creep or lose the leftmost sample.
        if let Some(s) = self.last
            && (self.paused || now.saturating_duration_since(s.at) <= GAP)
        {
            return s.at;
        }
        now
    }

    fn interrupt(&mut self) {
        self.comparison
            .cancel("Collecte interrompue. Relancez l’essai.");
        self.generation = self.generation.wrapping_add(1);
        self.gap = true;
        #[cfg(windows)]
        {
            self.worker = None;
        }
        // Keep outstanding flags until delivery. A slow or stalled provider
        // must not accumulate threads if the user rapidly changes pages.
    }

    pub fn show(&mut self, open: bool) -> Task<Message> {
        if self.open == open {
            return Task::none();
        }
        self.open = open;
        self.minimized = false;
        if self.recording() {
            return Task::none();
        }
        self.interrupt();
        self.collect()
    }

    pub fn minimize(&mut self) {
        // A button press isn't a sampling tick. Don't drop an in-flight
        // Task returned by collect() when a trial continues in the background.
        if self.open && !self.minimized {
            self.minimized = true;
            if !self.recording() {
                self.interrupt();
            }
        }
    }

    // Only poll window state while the page is open. An unfocused but visible
    // window (e.g. on a second screen) can continue plotting normally.
    pub fn tick(&mut self) -> Task<Message> {
        if self.recording() {
            self.expire(Instant::now());
            if !self.open {
                return self.collect();
            }
        }
        if !self.open || (self.paused && !self.activity_open()) {
            return Task::none();
        }
        window::oldest()
            .and_then(window::is_minimized)
            .map(|state| Message::Monitor(Event::Minimized(state.unwrap_or(false))))
    }

    fn expire(&mut self, now: Instant) {
        self.comparison.expire(now);
        if !self.running() {
            self.interrupt();
        }
    }

    pub fn update(&mut self, event: Event) -> Task<Message> {
        match event {
            #[cfg(not(feature = "store"))]
            Event::Activity(action) => {
                let before = self.activity_open();
                let task = self.activity.update(action, self.open);
                if self.activity_open() != before && !self.recording() {
                    self.interrupt();
                    return Task::batch([task, self.collect()]);
                }
                return task;
            }
            Event::Frames(action) => {
                if matches!(action, frames::Action::Loaded(..)) || self.open {
                    return self.imports.update(action);
                }
            }
            Event::Sample(id, frame) => {
                self.sampling = None;
                if self.running() && self.generation == id {
                    self.failed = frame.is_none();
                    if let Some(frame) = frame {
                        self.record(&frame);
                    } else {
                        self.interrupt();
                    }
                }
            }
            Event::Sensors(id, sensors) => {
                self.reading_sensors = false;
                if self.running() && self.generation == id {
                    self.sensors_failed = sensors.is_none();
                    self.sensors = sensors;
                } else {
                    self.requested_sensors = None;
                }
            }
            Event::CancelTrial if self.recording() => {
                self.comparison
                    .cancel("Essai annulé. Aucune mesure partielle conservée.");
                if !self.running() {
                    self.interrupt();
                }
            }
            _ if !self.open => {}
            Event::Compare if !self.recording() => {
                self.comparison.expanded = !self.comparison.expanded
            }
            Event::Begin if self.running() && self.comparison.expanded => {
                self.comparison.begin(self.span, Instant::now());
            }
            Event::ClearTrials if !self.recording() => {
                self.comparison = Comparison {
                    expanded: true,
                    ..Comparison::default()
                };
            }
            Event::Compare | Event::Begin | Event::ClearTrials | Event::CancelTrial => {}
            Event::Toggle | Event::Reset | Event::Span(_) if self.recording() => {}
            Event::Toggle => {
                self.paused = !self.paused;
                self.interrupt();
                return self.collect();
            }
            Event::Reset => {
                self.last = None;
                self.charts.clear();
                self.unavailable.clear();
                self.sensors = None;
                self.requested_sensors = None;
                self.limited = false;
                self.failed = false;
                self.sensors_failed = false;
                self.interrupt();
                return self.collect();
            }
            Event::Span(span) => self.span = span,
            Event::Minimized(minimized) => {
                if self.minimized != minimized {
                    self.minimized = minimized;
                    if !self.recording() {
                        self.interrupt();
                    }
                }
                return self.collect();
            }
        }
        Task::none()
    }

    pub(crate) fn record(&mut self, frame: &Frame) {
        let stamp = frame.stamp;
        if self.last.is_some_and(|s| stamp.at <= s.at) {
            return;
        }
        let continuous = !self.gap && self.last.is_some_and(|s| stamp.at - s.at <= GAP);
        self.gap = false;
        self.last = Some(stamp);
        self.unavailable.clone_from(&frame.unavailable);
        self.limited = frame.readings.len() > MAX_DEVICES;
        // A removed device must not keep displaying its last speed, and a
        // replacement must never inherit its baseline, even with the same label.
        self.charts
            .retain(|id, _| frame.readings.iter().take(MAX_DEVICES).any(|r| r.id == *id));
        for row in frame.readings.iter().take(MAX_DEVICES) {
            let chart = self.charts.entry(row.id.clone()).or_default();
            chart.name.clone_from(&row.name);
            chart.capacity = row.capacity;
            chart
                .tracks
                .retain(|m, _| row.values.iter().any(|(metric, _)| metric == m));
            for &(metric, value) in &row.values {
                let series = chart.tracks.entry(metric).or_default();
                series.prune(stamp.at);
                series.record(metric, stamp, value, continuous);
            }
        }
        if let Some(active) = &mut self.comparison.active {
            active.limited |= self.limited;
            self.comparison.record(stamp, &self.charts);
            if !self.running() {
                self.interrupt();
            }
        }
    }

    #[cfg(not(windows))]
    fn collect(&mut self) -> Task<Message> {
        Task::none()
    }
}

#[cfg(windows)]
impl Panel {
    fn collect(&mut self) -> Task<Message> {
        #[cfg(test)]
        if !self.test_native {
            return Task::none();
        }
        if !self.running() {
            return Task::none();
        }
        let mut tasks = Vec::new();
        let id = self.generation;
        if self.sampling.is_none() {
            let (send, receive) = oneshot::channel();
            if self.worker.is_none() {
                let (requests, inbox) = mpsc::sync_channel::<oneshot::Sender<Frame>>(1);
                if std::thread::Builder::new()
                    .name("sentinel-monitor".into())
                    .spawn(move || {
                        let mut sampler = crate::windows::monitor::Sampler::default();
                        for reply in inbox {
                            if reply.is_canceled() || reply.send(sampler.sample()).is_err() {
                                break;
                            }
                        }
                    })
                    .is_ok()
                {
                    self.worker = Some(requests);
                }
            }
            if self
                .worker
                .as_ref()
                .is_some_and(|worker| worker.try_send(send).is_ok())
            {
                self.sampling = Some(Instant::now());
                tasks.push(Task::perform(receive, move |result| {
                    Message::Monitor(Event::Sample(id, result.ok().map(Arc::new)))
                }));
            } else {
                self.failed = true;
                self.interrupt();
            }
        }
        // Storage WMI providers can be slow. They neither hold up the fast
        // counters nor get a second request while one is already outstanding.
        if self.open
            && !self.minimized
            && !self.reading_sensors
            && self.requested_sensors.is_none_or(|t| t.elapsed() >= SLOW)
        {
            self.requested_sensors = Some(Instant::now());
            let (send, receive) = oneshot::channel();
            if std::thread::Builder::new()
                .name("sentinel-sensors".into())
                .spawn(move || {
                    let _ = send.send(crate::windows::monitor::sensors());
                })
                .is_ok()
            {
                self.reading_sensors = true;
                tasks.push(Task::perform(receive, move |result| {
                    Message::Monitor(Event::Sensors(id, result.ok().map(Arc::new)))
                }));
            } else {
                self.sensors_failed = true;
            }
        }
        Task::batch(tasks)
    }
}
