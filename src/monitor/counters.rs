//! Counter arithmetic independent of the Windows bindings.
use super::{GAP, Metric, Missing, Value};
use std::{collections::BTreeMap, time::Duration};

pub fn utilization(previous: Option<[u64; 3]>, current: [u64; 3]) -> Value {
    let [old_idle, old_kernel, old_user] = previous.ok_or(Missing::Warming)?;
    let [idle, kernel, user] = current;
    // GetSystemTimes includes idle ticks in kernel time.
    let idle = idle.checked_sub(old_idle).ok_or(Missing::Reset)?;
    let total = kernel
        .checked_sub(old_kernel)
        .and_then(|k| k.checked_add(user.checked_sub(old_user)?))
        .filter(|&t| t != 0)
        .ok_or(Missing::Reset)?;
    let busy = total.checked_sub(idle).ok_or(Missing::Reset)?;
    Ok(100. * busy as f64 / total as f64)
}

pub fn elapsed(d: Duration) -> Option<Duration> {
    (Duration::from_millis(250)..=GAP).contains(&d).then_some(d)
}

pub fn rate(previous: Option<u64>, current: u64, interval: Option<Duration>) -> Value {
    let seconds = interval
        .and_then(elapsed)
        .ok_or(Missing::Warming)?
        .as_secs_f64();
    let delta = current
        .checked_sub(previous.ok_or(Missing::Warming)?)
        .ok_or(Missing::Reset)?;
    Ok(delta as f64 / seconds)
}

pub type Adapter = (u64, u32);

// GPU Adapter Memory: luid_0x00000000_0x0000abcd_phys_0
// GPU Engine: pid_42_luid_..._phys_0_eng_1_engtype_3D
// The same LUID may expose multiple linked physical GPUs.
pub fn adapter(name: &str) -> Option<(Adapter, Option<u32>)> {
    let mut parts = name.split('_');
    let mut first = parts.next()?;
    if first == "pid" {
        parts.next()?.parse::<u32>().ok()?;
        first = parts.next()?;
    }
    if first != "luid" {
        return None;
    }
    let hex = |s: &str| u32::from_str_radix(s.strip_prefix("0x")?, 16).ok();
    let high = hex(parts.next()?)?;
    let low = hex(parts.next()?)?;
    if parts.next()? != "phys" {
        return None;
    }
    let physical = parts.next()?.parse::<u32>().ok()?;
    let engine = match parts.next() {
        Some("eng") => Some(parts.next()?.parse::<u32>().ok()?),
        None => None,
        _ => return None,
    };
    Some((((high as u64) << 32 | low as u64, physical), engine))
}

#[derive(Default)]
pub struct Gpu {
    engines: BTreeMap<u32, f64>,
    pub dedicated: Option<Value>,
    pub shared: Option<Value>,
}

impl Gpu {
    pub fn engine(&mut self, engine: u32, load: Value) {
        // Add process contributions only within one hardware engine. Never
        // sum concurrent 3D / copy / video engines, nor memory across processes.
        if let Ok(v) = load
            && v.is_finite()
            && v >= 0.
        {
            *self.engines.entry(engine).or_default() += v;
        }
    }

    pub fn readings(&self, fallback: [Missing; 3]) -> [(Metric, Value); 3] {
        let busiest = self
            .engines
            .values()
            .copied()
            .reduce(f64::max)
            .map(|v| v.min(100.));
        [
            (Metric::Engine, busiest.ok_or(fallback[0])),
            (
                Metric::Dedicated,
                self.dedicated.unwrap_or(Err(fallback[1])),
            ),
            (Metric::Shared, self.shared.unwrap_or(Err(fallback[2]))),
        ]
    }
}
