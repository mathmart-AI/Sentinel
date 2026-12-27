//! Two opt-in, time-bounded samples of the *whole PC*. Keep aggregates, not
//! another copy of the live curves. Never join devices by their display names.
use super::*;

#[derive(Default)]
pub struct Comparison {
    pub expanded: bool,
    pub first: Option<Session>,
    pub second: Option<Session>,
    pub active: Option<Session>,
    pub notice: Option<&'static str>,
}

pub struct Session {
    pub span: Span,
    pub start: Option<Stamp>,
    pub end: Option<Stamp>,
    pub frames: usize,
    pub limited: bool,
    pub devices: BTreeMap<Device, Measurements>,
    requested: Instant,
}

pub struct Measurements {
    pub name: String,
    pub tracks: BTreeMap<Metric, Summary>,
    capacity: Option<u64>,
    changed: bool,
}

#[derive(Default)]
pub struct Summary {
    pub peak: f64,
    pub measured: Duration,
    integral: f64,
}

impl Summary {
    pub fn mean(&self) -> Option<f64> {
        if self.measured.is_zero() {
            None
        } else {
            Some(self.integral / self.measured.as_secs_f64())
        }
    }
}

impl Measurements {
    pub fn same_device(&self, other: &Self) -> bool {
        !self.changed
            && !other.changed
            && self.capacity == other.capacity
            && self.name == other.name
    }
}

impl Session {
    pub fn elapsed(&self) -> Duration {
        self.start
            .zip(self.end)
            .map_or(Duration::ZERO, |(a, b)| b.at - a.at)
            .min(self.span.duration())
    }

    fn last(&self) -> Instant {
        self.end.map_or(self.requested, |s| s.at)
    }

    pub fn difference(&self, other: &Self, id: &Device, metric: Metric) -> Option<String> {
        let a = self.devices.get(id)?;
        let b = other.devices.get(id)?;
        if self.span != other.span || !a.same_device(b) {
            return None;
        }
        let full = |s: &Summary| {
            (s.measured == self.span.duration())
                .then(|| s.mean())
                .flatten()
        };
        let left = full(a.tracks.get(&metric)?)?;
        let right = full(b.tracks.get(&metric)?)?;
        Some(metric.unit().delta(left, right))
    }

    fn sample(&mut self, stamp: Stamp, charts: &BTreeMap<Device, Chart>) {
        // The first counter delta can include time before the user clicked.
        // It defines the boundary, never contributes to either measurement.
        let start = *self.start.get_or_insert(stamp);
        let elapsed = self.elapsed();
        let duration = (stamp.at - start.at).min(self.span.duration());
        let interval = duration - elapsed;
        self.frames += 1;
        self.end = Some(stamp);
        for (id, chart) in charts {
            if self.devices.len() >= MAX_DEVICES && !self.devices.contains_key(id) {
                self.limited = true;
                continue;
            }
            let device = self
                .devices
                .entry(id.clone())
                .or_insert_with(|| Measurements {
                    name: chart.name.clone(),
                    capacity: chart.capacity,
                    tracks: BTreeMap::new(),
                    changed: self.frames != 1,
                });
            if chart.capacity != device.capacity || chart.name != device.name {
                device.changed = true;
            }
            for (&metric, series) in &chart.tracks {
                let summary = device.tracks.entry(metric).or_default();
                if !interval.is_zero()
                    && let Some(value) = series.last_at(stamp)
                {
                    summary.integral += value * interval.as_secs_f64();
                    summary.measured += interval;
                    summary.peak = summary.peak.max(value);
                }
            }
        }
    }
}

impl Comparison {
    pub fn begin(&mut self, span: Span, now: Instant) {
        // A re-run replaces B only on success, never on a cancellation or timeout.
        if self.active.is_some() {
            return;
        }
        self.expanded = true;
        self.notice = None;
        self.active = Some(Session {
            span: self.first.as_ref().map_or(span, |a| a.span),
            requested: now,
            start: None,
            end: None,
            frames: 0,
            limited: false,
            devices: BTreeMap::new(),
        });
    }

    pub fn cancel(&mut self, why: &'static str) {
        if self.active.take().is_some() {
            self.notice = Some(why);
        }
    }

    pub fn expire(&mut self, now: Instant) {
        if self
            .active
            .as_ref()
            .is_some_and(|s| now.saturating_duration_since(s.last()) > GAP)
        {
            self.cancel("Essai interrompu : plus de 3 s sans relevé. Relancez l’essai.");
        }
    }

    pub fn record(&mut self, stamp: Stamp, charts: &BTreeMap<Device, Chart>) {
        self.expire(stamp.at);
        let Some(active) = &mut self.active else {
            return;
        };
        if stamp.at <= active.last() {
            return;
        }
        active.sample(stamp, charts);
        if active.elapsed() < active.span.duration() {
            return;
        }
        if !active
            .devices
            .values()
            .any(|d| d.tracks.values().any(|s| s.mean().is_some()))
        {
            self.cancel("Aucune mesure disponible. Vérifiez les compteurs Windows.");
        } else if self.first.is_none() {
            self.first = self.active.take();
        } else {
            self.second = self.active.take();
        }
    }
}
