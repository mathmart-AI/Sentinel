//! Volatile, read-only measurements. Only the Windows sampler deals with native
//! handles. Everything below can also be exercised with a deterministic clock.
#[cfg(not(feature = "store"))]
pub mod activity;
mod counters;
pub mod frames;
mod sessions;
#[cfg(any(test, windows))]
pub(crate) use counters::*;
pub(crate) use sessions::{Comparison, Session};
mod panel;
#[cfg(windows)]
pub use panel::Sensors;
pub use panel::{Event, Panel};
#[cfg(test)]
mod tests;
#[cfg(all(test, windows))]
pub(crate) use tests::native_lifecycle;

use std::{
    collections::{BTreeMap, VecDeque},
    time::{Duration, Instant},
};

pub const HISTORY: Duration = Duration::from_secs(900);
pub const GAP: Duration = Duration::from_secs(3);
pub const SLOW: Duration = Duration::from_secs(60);
const MAX_POINTS: usize = 901;
const MAX_DEVICES: usize = 64;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Span {
    #[default]
    Minute,
    Five,
    Fifteen,
}

impl Span {
    pub const ALL: [Self; 3] = [Self::Minute, Self::Five, Self::Fifteen];

    pub fn duration(self) -> Duration {
        match self {
            Self::Minute => SLOW,
            Self::Five => Duration::from_secs(300),
            Self::Fifteen => HISTORY,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Minute => "1 min",
            Self::Five => "5 min",
            Self::Fifteen => "15 min",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Device {
    Cpu,
    Ram,
    Gpu(u64, u32),
    Disk(String),
    Network(u128),
    Battery,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Percent,
    Bytes,
    BytesPerSec,
}

impl Unit {
    pub fn delta(self, a: f64, b: f64) -> String {
        let diff = b - a;
        if self == Self::Percent {
            if diff.abs() < 0.05 {
                return "0,0 pt".into();
            }
            return format!("{diff:+.1} pt").replace('.', ",");
        }
        let sign = if diff.abs() < 0.5 {
            ""
        } else if diff > 0. {
            "+"
        } else {
            "−"
        };
        format!("{sign}{}", self.format(diff.abs()))
    }

    pub fn format(self, n: f64) -> String {
        match self {
            Self::Percent => format!("{n:.1} %").replace('.', ","),
            Self::Bytes => crate::model::bytes(n.round() as u64),
            Self::BytesPerSec => format!("{}/s", crate::model::bytes(n.round() as u64)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Metric {
    Cpu,
    Memory,
    Engine,
    Dedicated,
    Shared,
    Read,
    Write,
    Receive,
    Send,
    Charge,
}

impl Metric {
    pub fn unit(self) -> Unit {
        match self {
            Self::Cpu | Self::Engine | Self::Charge => Unit::Percent,
            Self::Memory | Self::Dedicated | Self::Shared => Unit::Bytes,
            Self::Read | Self::Write | Self::Receive | Self::Send => Unit::BytesPerSec,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Cpu => "Utilisation",
            Self::Memory => "Utilisée",
            Self::Engine => "Moteur le plus actif",
            Self::Dedicated => "Vidéo dédiée",
            Self::Shared => "Partagée",
            Self::Read => "Lecture",
            Self::Write => "Écriture",
            Self::Receive => "Réception",
            Self::Send => "Envoi",
            Self::Charge => "Charge",
        }
    }

    pub fn source(self) -> &'static str {
        match self {
            Self::Cpu => "GetSystemTimes",
            Self::Memory => "GlobalMemoryStatusEx",
            Self::Engine => "PDH · GPU Engine",
            Self::Dedicated | Self::Shared => "PDH · GPU Adapter Memory",
            Self::Read | Self::Write => "PDH · PhysicalDisk",
            Self::Receive | Self::Send => "GetIfTable2",
            Self::Charge => "GetSystemPowerStatus",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Missing {
    Warming,
    Denied,
    Unsupported,
    Interrupted,
    Reset,
    MultipleGroups,
    NoBattery,
    NoLink,
    Stale,
}

impl Missing {
    pub fn label(self) -> &'static str {
        match self {
            Self::Warming => "Deuxième relevé attendu",
            Self::Denied => "Accès refusé par Windows",
            Self::Unsupported => "Non fourni par Windows ou le pilote",
            Self::Interrupted => "Lecture interrompue",
            Self::Reset => "Compteur réinitialisé",
            Self::MultipleGroups => "Plusieurs groupes de processeurs",
            Self::NoBattery => "Aucune batterie détectée",
            Self::NoLink => "Aucune interface active",
            Self::Stale => "Mesure périmée",
        }
    }
}

pub type Value = Result<f64, Missing>;

#[derive(Debug)]
pub struct Reading {
    pub id: Device,
    pub name: String,
    pub capacity: Option<u64>,
    pub values: Vec<(Metric, Value)>,
}

impl Reading {
    pub fn new(
        id: Device,
        name: impl Into<String>,
        values: impl Into<Vec<(Metric, Value)>>,
    ) -> Self {
        Self {
            id,
            name: name.into(),
            capacity: None,
            values: values.into(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Stamp {
    pub at: Instant,
    pub clock: time::Time,
}

impl Stamp {
    pub fn now() -> Self {
        Self {
            at: Instant::now(),
            clock: crate::dates::local_now().time(),
        }
    }

    pub fn label(self) -> String {
        let (h, m, s) = self.clock.as_hms();
        format!("{h:02}:{m:02}:{s:02}")
    }
}

#[derive(Debug)]
pub struct Frame {
    pub stamp: Stamp,
    pub readings: Vec<Reading>,
    pub unavailable: Vec<(&'static str, Missing)>,
}

impl Frame {
    pub fn new(stamp: Stamp) -> Self {
        Self {
            stamp,
            readings: vec![],
            unavailable: vec![],
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Point {
    pub stamp: Stamp,
    pub value: f64,
    pub joined: bool,
}

#[derive(Default)]
pub struct Series {
    points: VecDeque<Point>,
    error: Option<Missing>,
}

impl Series {
    fn last_at(&self, stamp: Stamp) -> Option<f64> {
        self.points
            .back()
            .filter(|p| p.stamp.at == stamp.at)
            .map(|p| p.value)
    }

    fn prune(&mut self, now: Instant) {
        while self
            .points
            .front()
            .is_some_and(|p| now.saturating_duration_since(p.stamp.at) > HISTORY)
        {
            self.points.pop_front();
        }
    }

    fn record(&mut self, metric: Metric, stamp: Stamp, value: Value, continuous: bool) {
        let value = match value {
            Ok(v) if v.is_finite() && v >= 0. && (metric.unit() != Unit::Percent || v <= 100.) => v,
            Ok(_) => {
                self.error = Some(Missing::Interrupted);
                return;
            }
            Err(e) => {
                self.error = Some(e);
                return;
            }
        };
        let joined = continuous && self.error.is_none() && !self.points.is_empty();
        self.error = None;
        if self.points.len() == MAX_POINTS {
            self.points.pop_front();
        }
        self.points.push_back(Point {
            stamp,
            value,
            joined,
        });
    }

    pub fn current(&self, now: Instant) -> Result<Point, Missing> {
        if let Some(reason) = self.error {
            return Err(reason);
        }
        let point = self.points.back().ok_or(Missing::Warming)?;
        if now.saturating_duration_since(point.stamp.at) > GAP {
            return Err(Missing::Stale);
        }
        Ok(*point)
    }

    pub fn visible(&self, now: Instant, span: Span) -> impl DoubleEndedIterator<Item = &Point> {
        self.points
            .iter()
            .filter(move |p| now.saturating_duration_since(p.stamp.at) <= span.duration())
    }

    pub fn peak(&self, now: Instant, span: Span) -> Option<&Point> {
        self.visible(now, span)
            .max_by(|a, b| a.value.total_cmp(&b.value))
    }

    // Snap to a real measurement, never to an interpolated point inside a
    // pause, device reset or gap. Allow half a pixel on the longer views.
    pub fn nearest(&self, now: Instant, span: Span, fraction: f32, width: f32) -> Option<&Point> {
        let period = span.duration().as_secs_f32();
        let age = (1. - fraction.clamp(0., 1.)) * period;
        let offset =
            |p: &Point| (now.saturating_duration_since(p.stamp.at).as_secs_f32() - age).abs();
        self.visible(now, span)
            .min_by(|a, b| offset(a).total_cmp(&offset(b)))
            .filter(|p| offset(p) <= (period / width.max(1.) * 0.5).clamp(0.75, 2.5))
    }
}

#[derive(Default)]
pub struct Chart {
    pub name: String,
    pub capacity: Option<u64>,
    pub tracks: BTreeMap<Metric, Series>,
}
