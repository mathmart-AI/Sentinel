//! Session-only checks for the GitHub edition. No service, scheduled task or
//! inventory history. Calendar time is only used to remember "Plus tard".
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

pub const RELEASE_INTERVAL: Duration = Duration::from_secs(6 * 3600);
const SPACE_INTERVAL: Duration = Duration::from_secs(15 * 60);
const DEFER_SECONDS: i64 = 24 * 3600;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Threshold {
    Five,
    #[default]
    Ten,
    Fifteen,
}

impl Threshold {
    pub const ALL: [Self; 3] = [Self::Five, Self::Ten, Self::Fifteen];

    pub fn percent(self) -> u8 {
        match self {
            Self::Five => 5,
            Self::Ten => 10,
            Self::Fifteen => 15,
        }
    }
}

impl std::fmt::Display for Threshold {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} %", self.percent())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub periodic: bool,
    pub space: bool,
    pub tray: bool,
    pub threshold: Threshold,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            periodic: true,
            space: false,
            tray: false,
            threshold: Threshold::default(),
        }
    }
}

impl Settings {
    pub fn encode(self) -> u32 {
        u32::from(self.periodic)
            | (u32::from(self.space) << 1)
            | (u32::from(self.tray) << 2)
            | (u32::from(self.threshold.percent()) << 8)
    }

    pub fn decode(bits: u32) -> Option<Self> {
        let threshold = Threshold::ALL
            .into_iter()
            .find(|t| u32::from(t.percent()) == bits >> 8)?;
        let value = Self {
            periodic: bits & 1 != 0,
            space: bits & 2 != 0,
            tray: bits & 4 != 0,
            threshold,
        };
        (value.encode() == bits).then_some(value)
    }
}

/// A reminder does not authorize anything. Persist only the version and
/// expiration, not a URL, release object, download or installer decision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Later {
    version: String,
    until: i64,
}

impl Later {
    pub fn new(version: &str, now: i64) -> Self {
        Self {
            version: version.to_owned(),
            until: now.saturating_add(DEFER_SECONDS),
        }
    }

    pub fn encode(&self) -> String {
        format!("{}:{}", self.version, self.until)
    }

    pub fn decode(value: &str, now: i64) -> Option<Self> {
        if value.len() > 54 {
            return None;
        }
        let (version, end) = value.split_once(':')?;
        crate::release::numbers(version)?;
        let later = Self {
            version: version.to_owned(),
            until: end.parse().ok()?,
        };
        later.covers(version, now).then_some(later)
    }

    pub fn covers(&self, version: &str, now: i64) -> bool {
        self.version == version && (1..=DEFER_SECONDS).contains(&self.until.saturating_sub(now))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Probe {
    Opening,
    Periodic,
}

#[derive(Debug)]
pub struct Schedule {
    next: Instant,
    failures: u8,
    pub probing: Option<Probe>,
    pub later: Option<Later>,
}

impl Default for Schedule {
    fn default() -> Self {
        Self {
            next: Instant::now() + RELEASE_INTERVAL,
            failures: 0,
            probing: None,
            later: None,
        }
    }
}

impl Schedule {
    pub fn due(&self, now: Instant) -> bool {
        self.probing.is_none() && now >= self.next
    }

    pub fn checked(&mut self, now: Instant, success: bool) {
        self.failures = if success {
            0
        } else {
            (self.failures + 1).min(6)
        };
        let pause = if success {
            RELEASE_INTERVAL
        } else {
            Duration::from_secs(900 << (self.failures - 1)).min(RELEASE_INTERVAL)
        };
        self.next = now + pause;
    }

    pub fn deferred(&self, version: &str) -> bool {
        let now = time::OffsetDateTime::now_utc().unix_timestamp();
        self.later
            .as_ref()
            .is_some_and(|later| later.covers(version, now))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading {
    pub letter: char,
    pub free: u64,
    pub total: u64,
}

impl Reading {
    fn valid(self) -> bool {
        self.letter.is_ascii_uppercase() && self.total > 0 && self.free <= self.total
    }

    fn below(self, percent: u8) -> bool {
        u128::from(self.free) * 100 < u128::from(self.total) * u128::from(percent)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub readings: Vec<Reading>,
    pub unavailable: usize,
}

#[derive(Debug, Default)]
pub struct Space {
    counter: u64,
    pending: Option<u64>,
    next: Option<Instant>,
    pub last: Option<Snapshot>,
    pub last_at: Option<time::OffsetDateTime>,
    // A letter stays latched across transient errors and the two-point
    // hysteresis band. Only current readings may be shown to the user.
    latched: BTreeMap<char, bool>,
}

impl Space {
    pub fn reset(&mut self) {
        self.next = None;
        self.last = None;
        self.last_at = None;
        self.latched.clear();
        // Keep the worker slot until its reply, but invalidate that reading.
        self.counter = self.counter.wrapping_add(1);
    }

    pub fn start(&mut self, now: Instant, force: bool) -> Option<u64> {
        if self.pending.is_some() || (!force && self.next.is_some_and(|next| now < next)) {
            return None;
        }
        self.counter = self.counter.wrapping_add(1);
        self.pending = Some(self.counter);
        Some(self.counter)
    }

    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }

    /// Return only newly crossed thresholds, not a notification every poll.
    pub fn received(
        &mut self,
        id: u64,
        mut scan: Snapshot,
        threshold: Threshold,
        now: Instant,
    ) -> Vec<char> {
        if self.pending != Some(id) {
            return Vec::new();
        }
        self.pending = None;
        if self.counter != id {
            return Vec::new();
        }
        self.next = Some(now + SPACE_INTERVAL);
        let mut new = Vec::new();
        let pct = threshold.percent();
        scan.readings.retain(|r| {
            if !r.valid() {
                scan.unavailable += 1;
                return false;
            }
            if r.below(pct) {
                if let std::collections::btree_map::Entry::Vacant(slot) =
                    self.latched.entry(r.letter)
                {
                    slot.insert(false);
                    new.push(r.letter);
                }
            } else if !r.below(pct + 2) {
                self.latched.remove(&r.letter);
            }
            true
        });
        self.last = Some(scan);
        self.last_at = Some(crate::dates::local_now());
        new
    }

    pub fn alerts(&self, threshold: Threshold) -> impl Iterator<Item = &Reading> {
        self.last.iter().flat_map(|s| &s.readings).filter(move |r| {
            r.below(threshold.percent()) && self.latched.get(&r.letter) == Some(&false)
        })
    }

    pub fn dismiss(&mut self, letter: char) {
        if let Some(flag) = self.latched.get_mut(&letter) {
            *flag = true;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shortcut {
    Open,
    Monitor,
    Storage,
    Updates,
    Quit,
}

#[derive(Clone, Debug)]
pub enum Event {
    TogglePanel,
    Periodic(bool),
    Space(bool),
    Tray(bool),
    Threshold(Threshold),
    Refresh,
    Dismiss(char),
    Measured(u64, Snapshot),
    Shortcut(u64, Shortcut),
    TrayStatus(u64, bool),
}

#[derive(Default)]
pub struct Watch {
    pub expanded: bool,
    pub settings: Settings,
    pub schedule: Schedule,
    pub space: Space,
    pub tray_generation: u64,
    pub tray_ready: Option<bool>,
    pub unsaved: bool,
    pub reminder_unsaved: bool,
    pub notified: Option<String>,
    #[cfg(windows)]
    pub tray: Option<crate::windows::tray::Icon>,
}

#[cfg(test)]
mod tests;
