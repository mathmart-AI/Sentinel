//! Per-account resource use. A process key only survives between two in-memory
//! samples. The on-disk aggregates contain neither PIDs nor process start times.
mod archive;
mod panel;
#[cfg(test)]
mod tests;
pub use panel::{Action, Tracker};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const WEEK: i64 = 7 * 86400;
pub const SLOT: i64 = 900;
const MAX_APPS: usize = 256;
const MAX_SUMMARY: usize = 2048;
const MAX_GAP_MS: u64 = 90_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Period {
    #[default]
    Now,
    Hour,
    Day,
    Week,
}
impl Period {
    pub const ALL: [Self; 4] = [Self::Now, Self::Hour, Self::Day, Self::Week];

    pub fn seconds(self) -> i64 {
        match self {
            Self::Now => 0,
            Self::Hour => 3600,
            Self::Day => 86400,
            Self::Week => WEEK,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Now => "Direct",
            Self::Hour => "1 h",
            Self::Day => "24 h",
            Self::Week => "7 jours",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    #[default]
    Cpu,
    Gpu,
    Ram,
    Io,
}

/// Keep the total impact and the intensity while running distinct. Samples
/// missing a particular metric are never counted as observations of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Basis {
    #[default]
    Period,
    Present,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct ProcessId {
    pub pid: u32,
    pub created: u64,
}

#[derive(Debug, Clone)]
pub struct Process {
    pub name: String,
    pub cpu_ticks: u64,
    pub bytes: Option<u64>,
    pub ram: Option<u64>,
}

#[derive(Debug, Default)]
pub struct Snapshot {
    pub processes: BTreeMap<ProcessId, Process>,
    pub cores: u32,
    pub limited: bool,
    // Utilization over the preceding interval, keyed by process and physical
    // GPU engine. Only values for the same process lifetime can be attributed.
    pub engines: BTreeMap<u32, BTreeMap<(u64, u32, u32), f64>>,
}

pub fn valid_name(name: &str) -> bool {
    name.len() <= 128
        && crate::apps::safe_text(name)
        && !name.contains(['\\', '/', ':', '?', '*', '"', '<', '>', '|'])
        && name
            .rsplit_once('.')
            .is_some_and(|(stem, ext)| !stem.trim().is_empty() && ext.eq_ignore_ascii_case("exe"))
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reading {
    pub name: String,
    pub instances: usize,
    pub cpu: Option<f64>,
    pub gpu: Option<f64>,
    pub ram: Option<u64>,
    pub io: Option<u64>,
}

#[derive(Default, Debug)]
pub struct Sample {
    pub apps: BTreeMap<String, Reading>,
    pub limited: bool,
    pub elapsed_ms: u64,
}

fn add(total: &mut Option<u64>, next: u64) {
    *total = Some(total.unwrap_or_default().saturating_add(next));
}

impl Snapshot {
    pub fn compare(&self, before: Option<&Self>, elapsed_ms: u64) -> Sample {
        let baseline = before.filter(|old| {
            (500..=MAX_GAP_MS).contains(&elapsed_ms) && old.cores == self.cores && self.cores > 0
        });
        let mut sample = Sample {
            elapsed_ms: if baseline.is_some() { elapsed_ms } else { 0 },
            limited: self.limited,
            ..Default::default()
        };
        let mut engines = BTreeMap::new();
        for (id, current) in &self.processes {
            if !valid_name(&current.name) {
                sample.limited = true;
                continue;
            }
            let key = current.name.to_lowercase();
            let entry = sample.apps.entry(key.clone()).or_insert_with(|| Reading {
                name: current.name.clone(),
                ..Default::default()
            });
            entry.instances += 1;
            if let Some(ram) = current.ram {
                add(&mut entry.ram, ram);
            } else {
                sample.limited = true;
            }

            let Some(old) = baseline
                .and_then(|s| s.processes.get(id))
                .filter(|p| p.name == current.name)
            else {
                continue;
            };
            if let Some(loads) = self.engines.get(&id.pid) {
                for (&engine, &value) in loads {
                    if value.is_finite() && value >= 0. {
                        let sum = engines.entry((key.clone(), engine)).or_insert(0.0_f64);
                        *sum = (*sum + value).min(100.);
                        entry.gpu = Some(entry.gpu.unwrap_or_default().max(*sum));
                    }
                }
            }
            if let Some(ticks) = current.cpu_ticks.checked_sub(old.cpu_ticks) {
                let capacity = elapsed_ms as f64 * 10_000.0 * self.cores as f64;
                let busy = ticks as f64 * 100.0 / capacity;
                entry.cpu = Some((entry.cpu.unwrap_or_default() + busy).min(100.0));
            } else {
                sample.limited = true;
            }
            if let Some(delta) = current
                .bytes
                .zip(old.bytes)
                .and_then(|(new, prev)| new.checked_sub(prev))
            {
                add(&mut entry.io, delta);
            } else {
                sample.limited = true;
            }
        }
        sample
    }
}

// One reading per class: highest valid temperature across devices of that class.
// Never infer CPU temperature from an ACPI zone, storage or GPU temperature.
#[derive(Clone, Copy, Debug, Default)]
pub struct Temperatures {
    pub cpu: Option<f64>,
    pub gpu: Option<f64>,
    pub disk: Option<f64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Heat {
    pub count: u32,
    total: f64,
    pub peak: f64,
    pub peak_at: i64,
}

impl Heat {
    pub fn mean(self) -> Option<f64> {
        (self.count > 0).then(|| self.total / f64::from(self.count))
    }
    fn observe(&mut self, temp: Option<f64>, utc: i64) {
        if let Some(t) = temp.filter(|t| (1.0..=150.0).contains(t)) {
            self.merge(Self {
                count: 1,
                total: t,
                peak: t,
                peak_at: utc,
            });
        }
    }
    fn merge(&mut self, other: Self) {
        self.total += other.total;
        self.count += other.count;
        if other.peak > self.peak {
            self.peak = other.peak;
            self.peak_at = other.peak_at;
        }
    }
}

// CPU is integrated as % of whole machine × milliseconds. This weights a
// 30-second background interval like six 5-second foreground intervals.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Totals {
    pub name: String,
    pub cpu_ms: u64,
    pub cpu_area: f64,
    pub cpu_peak: f64,
    #[serde(default)]
    pub gpu_ms: u64,
    #[serde(default)]
    pub gpu_area: f64,
    #[serde(default)]
    pub gpu_peak: f64,
    pub ram_ms: u64,
    pub ram_area: f64,
    pub ram_peak: u64,
    pub io: Option<u64>,
}

impl Totals {
    fn by(&self, sort: Sort, ms: u64, basis: Basis) -> Option<f64> {
        if ms == 0 {
            return None;
        }
        let average = |area: f64, seen: u64| {
            let divisor = if basis == Basis::Present { seen } else { ms };
            if seen == 0 {
                None
            } else {
                Some(area / divisor as f64)
            }
        };
        match sort {
            Sort::Cpu => average(self.cpu_area, self.cpu_ms),
            Sort::Gpu => average(self.gpu_area, self.gpu_ms),
            Sort::Ram => average(self.ram_area, self.ram_ms),
            Sort::Io => self.io.map(|n| n as f64),
        }
    }

    fn observe(&mut self, r: &Reading, ms: u64) {
        if let Some(cpu) = r.cpu {
            self.cpu_ms += ms;
            self.cpu_area += cpu * ms as f64;
            self.cpu_peak = self.cpu_peak.max(cpu);
        }
        if let Some(gpu) = r.gpu {
            self.gpu_ms += ms;
            self.gpu_area += gpu * ms as f64;
            self.gpu_peak = self.gpu_peak.max(gpu);
        }
        if let Some(ram) = r.ram {
            self.ram_ms += ms;
            self.ram_area += ram as f64 * ms as f64;
            self.ram_peak = self.ram_peak.max(ram);
        }
        if let Some(bytes) = r.io {
            add(&mut self.io, bytes);
        }
    }

    fn merge(&mut self, other: &Self) {
        self.cpu_ms += other.cpu_ms;
        self.cpu_area += other.cpu_area;
        self.cpu_peak = self.cpu_peak.max(other.cpu_peak);
        self.gpu_ms += other.gpu_ms;
        self.gpu_area += other.gpu_area;
        self.gpu_peak = self.gpu_peak.max(other.gpu_peak);
        self.ram_ms += other.ram_ms;
        self.ram_area += other.ram_area;
        self.ram_peak = self.ram_peak.max(other.ram_peak);
        if let Some(bytes) = other.io {
            add(&mut self.io, bytes);
        }
    }
}

#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bucket {
    pub start: i64,
    pub last: i64,
    pub elapsed_ms: u64,
    pub limited: bool,
    pub heat: [Heat; 3],
    #[serde(with = "archive::apps")]
    pub apps: BTreeMap<String, Totals>,
}

impl Bucket {
    pub fn new(utc: i64) -> Self {
        Self {
            start: slot(utc),
            last: utc,
            ..Default::default()
        }
    }

    pub fn observe(&mut self, data: &Sample, utc: i64) {
        if data.elapsed_ms == 0 {
            return;
        }
        self.last = self.last.max(utc);
        self.elapsed_ms += data.elapsed_ms;
        self.limited |= data.limited;
        for (key, r) in &data.apps {
            self.apps
                .entry(key.clone())
                .or_insert_with(|| Totals {
                    name: r.name.clone(),
                    ..Default::default()
                })
                .observe(r, data.elapsed_ms);
        }
        self.limit(MAX_APPS);
    }

    // Keep the leaders of every metric instead of silently favouring names
    // near the beginning of the alphabet. Only sort when a bound is exceeded.
    fn limit(&mut self, max: usize) {
        if self.apps.len() <= max {
            return;
        }
        self.limited = true;
        let mut ranks = vec![usize::MAX; self.apps.len()];
        let mut order: Vec<_> = self.apps.values().enumerate().collect();
        let metrics: [fn(&Totals) -> f64; 4] = [
            |t| t.cpu_area,
            |t| t.gpu_area,
            |t| t.ram_area,
            |t| t.io.unwrap_or(0) as f64,
        ];
        for value in metrics {
            order.sort_unstable_by(|(ai, a), (bi, b)| {
                value(b).total_cmp(&value(a)).then(ai.cmp(bi))
            });
            for (rank, (i, t)) in order.iter().enumerate() {
                if value(t) > 0. {
                    ranks[*i] = ranks[*i].min(rank);
                }
            }
        }
        order.sort_unstable_by_key(|(i, _)| (ranks[*i], *i));
        let mut keep = vec![false; ranks.len()];
        for (i, _) in order.into_iter().take(max) {
            keep[i] = true;
        }
        let mut keep = keep.into_iter();
        self.apps.retain(|_, _| keep.next().unwrap_or(false));
    }

    pub fn temperatures(&mut self, sensors: Temperatures, utc: i64) {
        self.last = self.last.max(utc);
        for (h, temp) in self
            .heat
            .iter_mut()
            .zip([sensors.cpu, sensors.gpu, sensors.disk])
        {
            h.observe(temp, utc);
        }
    }

    pub fn merge(&mut self, other: &Self) {
        self.start = self.start.min(other.start);
        self.last = self.last.max(other.last);
        self.elapsed_ms += other.elapsed_ms;
        self.limited |= other.limited;
        for (target, sample) in self.heat.iter_mut().zip(other.heat) {
            target.merge(sample);
        }
        for (key, app) in &other.apps {
            self.apps
                .entry(key.clone())
                .or_insert_with(|| Totals {
                    name: app.name.clone(),
                    ..Default::default()
                })
                .merge(app);
        }
        if self.apps.len() > MAX_SUMMARY * 2 {
            self.limit(MAX_SUMMARY);
        }
    }
}

fn slot(utc: i64) -> i64 {
    utc - utc.rem_euclid(SLOT)
}

#[derive(Default, Debug, Clone)]
pub struct Journal {
    buckets: BTreeMap<i64, Bucket>,
}

#[derive(Debug)]
pub struct Leader {
    pub start: i64,
    pub app: String,
    pub value: f64,
}

impl Journal {
    fn leaders(
        &self,
        now: i64,
        period: Period,
        sort: Sort,
        basis: Basis,
        filter: &str,
        exact: bool,
    ) -> Vec<Option<Leader>> {
        let query = filter.trim().to_lowercase();
        (0..period.seconds() / SLOT)
            .rev()
            .map(|n| {
                let start = slot(now) - n * SLOT;
                let b = self.buckets.get(&start).filter(|b| b.last <= now)?;
                if exact {
                    let app = b.apps.get(&query)?;
                    return Some(Leader {
                        start,
                        app: app.name.clone(),
                        value: app.by(sort, b.elapsed_ms, basis)?,
                    });
                }
                let (app, value) = b
                    .apps
                    .iter()
                    .filter(|(k, _)| query.is_empty() || k.contains(&query))
                    .filter_map(|(_, a)| Some((a, a.by(sort, b.elapsed_ms, basis)?)))
                    .max_by(|a, b| a.1.total_cmp(&b.1).then_with(|| b.0.name.cmp(&a.0.name)))?;
                Some(Leader {
                    start,
                    app: app.name.clone(),
                    value,
                })
            })
            .collect()
    }
    fn prune(&mut self, now: i64) {
        self.buckets
            .retain(|start, b| *start > now - WEEK && b.last <= now);
    }
    // Providers complete out of order. Prune at receipt, not at sample time:
    // an older WMI reading must not evict newer application counters.
    fn current_at(&mut self, captured: i64, now: i64) -> &mut Bucket {
        self.prune(now);
        self.buckets
            .entry(slot(captured))
            .or_insert_with(|| Bucket::new(captured))
    }
    pub fn summary(&self, now: i64, period: Period) -> Bucket {
        let mut result = Bucket {
            start: now,
            ..Default::default()
        };
        if period == Period::Now {
            return result;
        }
        for b in self
            .buckets
            .values()
            .rev()
            .filter(|b| b.start > now - period.seconds() && b.last <= now)
        {
            result.merge(b);
        }
        result.limit(MAX_SUMMARY);
        result
    }

    fn trend(&self, now: i64, period: Period) -> Vec<[Option<f64>; 3]> {
        let slots = period.seconds() / SLOT;
        (0..slots)
            .rev()
            .map(|offset| {
                let Some(b) = self
                    .buckets
                    .get(&(slot(now) - offset * SLOT))
                    .filter(|b| b.last <= now)
                else {
                    return [None; 3];
                };
                b.heat.map(Heat::mean)
            })
            .collect()
    }
}

#[derive(Debug)]
pub struct Row<'a> {
    pub name: &'a str,
    pub instances: usize,
    pub cpu: Option<f64>,
    pub gpu: Option<f64>,
    pub gpu_peak: Option<f64>,
    pub ram: Option<u64>,
    pub io: Option<u64>,
    pub cpu_peak: Option<f64>,
    pub ram_peak: Option<u64>,
    pub seen_ms: u64,
}

impl Row<'_> {
    fn value(&self, sort: Sort) -> f64 {
        match sort {
            Sort::Cpu => self.cpu.unwrap_or(-1.),
            Sort::Gpu => self.gpu.unwrap_or(-1.),
            Sort::Ram => self.ram.map_or(-1., |v| v as f64),
            Sort::Io => self.io.map_or(-1., |v| v as f64),
        }
    }
}

impl Tracker {
    pub fn rows(&self) -> Vec<Row<'_>> {
        let mut rows: Vec<_> = if self.period == Period::Now {
            self.live
                .apps
                .values()
                .map(|r| Row {
                    name: &r.name,
                    instances: r.instances,
                    cpu: r.cpu,
                    gpu: r.gpu,
                    gpu_peak: None,
                    ram: r.ram,
                    io: r
                        .io
                        .filter(|_| self.live.elapsed_ms > 0)
                        .map(|v| (v as f64 * 1000. / self.live.elapsed_ms as f64).round() as u64),
                    cpu_peak: None,
                    ram_peak: None,
                    seen_ms: 0,
                })
                .collect()
        } else {
            let bucket = self.selected_window().unwrap_or(&self.summary);
            let ms = bucket.elapsed_ms;
            bucket
                .apps
                .values()
                .map(|r| Row {
                    name: &r.name,
                    instances: 0,
                    cpu: r.by(Sort::Cpu, ms, self.basis),
                    gpu: r.by(Sort::Gpu, ms, self.basis),
                    gpu_peak: (r.gpu_ms > 0).then_some(r.gpu_peak),
                    ram: r.by(Sort::Ram, ms, self.basis).map(|v| v.round() as u64),
                    io: r.io,
                    cpu_peak: (r.cpu_ms > 0).then_some(r.cpu_peak),
                    ram_peak: (r.ram_ms > 0).then_some(r.ram_peak),
                    seen_ms: r.cpu_ms.max(r.ram_ms).max(r.gpu_ms),
                })
                .collect()
        };
        let query = self.query.trim().to_lowercase();
        if !query.is_empty() {
            rows.retain(|row| {
                if self.exact {
                    row.name.to_lowercase() == query
                } else {
                    row.name.to_lowercase().contains(&query)
                }
            });
        }
        rows.sort_by(|a, b| {
            b.value(self.sort)
                .total_cmp(&a.value(self.sort))
                .then_with(|| a.name.cmp(b.name))
        });
        rows
    }
}
