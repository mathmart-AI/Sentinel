//! PDH wildcard counters keep up with device and process churn. Use English
//! object names even on a localized OS; retrieve arrays, not one static list.
use super::{BTreeMap, Device, Frame, Instant, Metric, Missing, Reading, Value, label, monitor};
use ::windows::{
    Win32::{Graphics::Dxgi::*, System::Performance::*},
    core::{PCWSTR, w},
};

fn error(code: u32) -> Missing {
    match code {
        5 | PDH_ACCESS_DENIED => Missing::Denied,
        PDH_CSTATUS_NO_COUNTER | PDH_CSTATUS_NO_OBJECT | PDH_CSTATUS_NO_INSTANCE | PDH_NO_DATA => {
            Missing::Unsupported
        }
        _ => Missing::Interrupted,
    }
}

fn valid(code: u32) -> Result<(), Missing> {
    match code {
        PDH_CSTATUS_VALID_DATA | PDH_CSTATUS_NEW_DATA => Ok(()),
        _ => Err(error(code)),
    }
}

type Raw = BTreeMap<String, PDH_RAW_COUNTER>;

/// One small query per activity worker. Unlike the dashboard, this does not
/// subscribe to disks or video memory during a background session.
#[cfg(not(feature = "store"))]
pub(super) struct AppEngines(PDH_HQUERY, Counter);

#[cfg(not(feature = "store"))]
impl Drop for AppEngines {
    fn drop(&mut self) {
        // SAFETY: this worker owns the only open query and its counter.
        unsafe {
            PdhCloseQuery(self.0);
        }
    }
}

#[cfg(not(feature = "store"))]
impl AppEngines {
    pub(super) fn open() -> Option<Self> {
        let mut handle = PDH_HQUERY::default();
        if unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut handle) } != 0 {
            return None;
        }
        let query = Self(
            handle,
            Counter::new(handle, w!(r"\GPU Engine(*)\Utilization Percentage")),
        );
        query.1.handle.ok()?;
        Some(query)
    }

    pub(super) fn read(&mut self, data: &mut monitor::activity::Snapshot) -> Result<(), Missing> {
        let status = unsafe { PdhCollectQueryData(self.0) };
        if status != 0 {
            return Err(error(status));
        }
        let allowed: std::collections::BTreeSet<_> = data.processes.keys().map(|k| k.pid).collect();
        for (name, value) in self.1.values(true, true)? {
            let Some(pid) = name
                .strip_prefix("pid_")
                .and_then(|s| s.split_once('_'))
                .and_then(|(p, _)| p.parse::<u32>().ok())
            else {
                continue;
            };
            if allowed.contains(&pid)
                && let (Some(((luid, physical), Some(engine))), Ok(load)) =
                    (monitor::adapter(&name), value)
            {
                let entry = data
                    .engines
                    .entry(pid)
                    .or_default()
                    .entry((luid, physical, engine))
                    .or_default();
                *entry = (*entry + load).min(100.);
            }
        }
        Ok(())
    }
}
type Values = BTreeMap<String, Value>;

fn raw(counter: PDH_HCOUNTER) -> Result<Raw, Missing> {
    // Laptop GPU providers in particular can grow between calls. Re-query
    // the required byte count rather than trusting a failed nonzero call.
    for _ in 0..3 {
        let mut bytes = 0;
        let mut count = 0;
        let status = unsafe { PdhGetRawCounterArrayW(counter, &mut bytes, &mut count, None) };
        if status != PDH_MORE_DATA {
            return Err(error(status));
        }
        if !(1..=8 * 1024 * 1024).contains(&bytes) {
            return Err(Missing::Interrupted);
        }
        let size = size_of::<PDH_RAW_COUNTER_ITEM_W>();
        let mut buffer = vec![PDH_RAW_COUNTER_ITEM_W::default(); (bytes as usize).div_ceil(size)];
        // SAFETY: the aligned allocation covers at least the byte count requested
        // by PDH, including its trailing UTF-16 instance strings.
        let status = unsafe {
            PdhGetRawCounterArrayW(counter, &mut bytes, &mut count, Some(buffer.as_mut_ptr()))
        };
        if status == PDH_MORE_DATA {
            continue;
        }
        if status != 0 {
            return Err(error(status));
        }
        let items = buffer.get(..count as usize).ok_or(Missing::Interrupted)?;
        let mut result = BTreeMap::new();
        for item in items {
            // SAFETY: on success PDH returns null-terminated names inside
            // this buffer. Copy before the allocation is released.
            if !item.szName.is_null()
                && let Ok(name) = unsafe { item.szName.to_string() }
            {
                result.insert(name, item.RawValue);
            }
        }
        return if result.is_empty() {
            Err(Missing::Unsupported)
        } else {
            Ok(result)
        };
    }
    Err(Missing::Interrupted)
}

struct Counter {
    handle: Result<PDH_HCOUNTER, Missing>,
    previous: Raw,
}

impl Counter {
    fn new(query: PDH_HQUERY, path: PCWSTR) -> Self {
        let mut counter = PDH_HCOUNTER::default();
        let status = unsafe { PdhAddEnglishCounterW(query, path, 0, &mut counter) };
        let handle = if status == 0 {
            Ok(counter)
        } else {
            Err(error(status))
        };
        Self {
            handle,
            previous: Raw::new(),
        }
    }

    fn values(&mut self, rate: bool, continuous: bool) -> Result<Values, Missing> {
        let handle = self.handle?;
        let previous = std::mem::take(&mut self.previous);
        let current = raw(handle)?;
        let mut values = Values::new();
        for (name, sample) in &current {
            let value = valid(sample.CStatus).and_then(|_| {
                if !rate {
                    return u64::try_from(sample.FirstValue)
                        .map(|n| n as f64)
                        .map_err(|_| Missing::Interrupted);
                }
                let old = previous
                    .get(name)
                    .filter(|v| continuous && valid(v.CStatus).is_ok())
                    .ok_or(Missing::Warming)?;
                if sample.FirstValue < old.FirstValue || sample.FirstValue < 0 || old.FirstValue < 0
                {
                    return Err(Missing::Reset);
                }
                let mut out = PDH_FMT_COUNTERVALUE::default();
                // PDH knows each provider's timer frequency and counter type.
                // New sample first, old second. Never include a sleep interval.
                let status = unsafe {
                    PdhCalculateCounterFromRawValue(handle, PDH_FMT_DOUBLE, sample, old, &mut out)
                };
                if status != 0 {
                    return Err(error(status));
                }
                valid(out.CStatus)?;
                // SAFETY: requested PDH_FMT_DOUBLE and checked both statuses.
                let v = unsafe { out.Anonymous.doubleValue };
                (v.is_finite() && v >= 0.)
                    .then_some(v)
                    .ok_or(Missing::Interrupted)
            });
            values.insert(name.clone(), value);
        }
        if rate {
            self.previous = current;
        }
        Ok(values)
    }
}

struct Query {
    handle: PDH_HQUERY,
    read: Counter,
    write: Counter,
    engines: Counter,
    dedicated: Counter,
    shared: Counter,
}

impl Drop for Query {
    fn drop(&mut self) {
        // This releases the counter handles too. None leave the worker.
        unsafe {
            PdhCloseQuery(self.handle);
        }
    }
}

impl Query {
    fn open() -> Result<Self, Missing> {
        let mut handle = PDH_HQUERY::default();
        let status = unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut handle) };
        if status != 0 {
            return Err(error(status));
        }
        Ok(Self {
            handle,
            read: Counter::new(handle, w!(r"\PhysicalDisk(*)\Disk Read Bytes/sec")),
            write: Counter::new(handle, w!(r"\PhysicalDisk(*)\Disk Write Bytes/sec")),
            engines: Counter::new(handle, w!(r"\GPU Engine(*)\Utilization Percentage")),
            dedicated: Counter::new(handle, w!(r"\GPU Adapter Memory(*)\Dedicated Usage")),
            shared: Counter::new(handle, w!(r"\GPU Adapter Memory(*)\Shared Usage")),
        })
    }

    fn disks(&mut self, frame: &mut Frame, continuous: bool) {
        let read = self.read.values(true, continuous);
        let write = self.write.values(true, continuous);
        let reasons = [reason(&read), reason(&write)];
        let mut disks = BTreeMap::new();
        for (i, values) in [read, write].into_iter().enumerate() {
            for (name, value) in values.into_iter().flatten() {
                // Real instances start with the disk number, unlike _Total.
                if name
                    .split_whitespace()
                    .next()
                    .is_some_and(|s| s.parse::<u32>().is_ok())
                {
                    disks.entry(name).or_insert(reasons.map(Err))[i] = value;
                }
            }
        }
        if disks.is_empty() {
            frame.unavailable.push(("Disques", reasons[0]));
        }
        for (name, [r, w]) in disks {
            let title = format!("Disque {name}");
            frame.readings.push(Reading::new(
                Device::Disk(name),
                title,
                [(Metric::Read, r), (Metric::Write, w)],
            ));
        }
    }
}

fn reason(values: &Result<Values, Missing>) -> Missing {
    match values {
        Err(e) => *e,
        Ok(v) => v
            .values()
            .find_map(|s| s.err())
            .unwrap_or(Missing::Unsupported),
    }
}

pub(super) fn graphics_names() -> BTreeMap<u64, String> {
    let mut names = BTreeMap::new();
    if let Ok(factory) = unsafe { CreateDXGIFactory1::<IDXGIFactory1>() } {
        for index in 0..32 {
            let Ok(card) = (unsafe { factory.EnumAdapters1(index) }) else {
                break;
            };
            let Ok(desc) = (unsafe { card.GetDesc1() }) else {
                continue;
            };
            if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                continue;
            }
            let luid = desc.AdapterLuid;
            let name = label(&desc.Description);
            if !name.is_empty() {
                names.insert((luid.HighPart as u64) << 32 | luid.LowPart as u64, name);
            }
        }
    }
    names
}

#[derive(Default)]
pub(super) struct Counters {
    query: Option<Query>,
    names: BTreeMap<u64, String>,
    refreshed: Option<Instant>,
}

impl Counters {
    pub fn read(&mut self, frame: &mut Frame, continuous: bool) {
        if self.refreshed.is_none_or(|t| t.elapsed() >= monitor::SLOW) {
            self.names = graphics_names();
            self.refreshed = Some(Instant::now());
        }
        let status = self.collect(frame, continuous);
        if let Err(e) = status {
            self.query = None;
            frame.unavailable.extend([("Disques", e), ("GPU", e)]);
        }
    }

    fn collect(&mut self, frame: &mut Frame, continuous: bool) -> Result<(), Missing> {
        let q = match self.query.as_mut() {
            Some(query) => query,
            None => self.query.insert(Query::open()?),
        };
        let status = unsafe { PdhCollectQueryData(q.handle) };
        if status != 0 {
            return Err(error(status));
        }
        q.disks(frame, continuous);
        let engines = q.engines.values(true, continuous);
        let dedicated = q.dedicated.values(false, continuous);
        let shared = q.shared.values(false, continuous);
        let reasons = [reason(&engines), reason(&dedicated), reason(&shared)];
        let mut gpus = BTreeMap::<monitor::Adapter, monitor::Gpu>::new();
        for (name, value) in engines.into_iter().flatten() {
            if let Some((id, Some(engine))) = monitor::adapter(&name) {
                gpus.entry(id).or_default().engine(engine, value);
            }
        }
        for (i, mem) in [dedicated, shared].into_iter().enumerate() {
            for (name, value) in mem.into_iter().flatten() {
                if let Some((id, None)) = monitor::adapter(&name) {
                    let gpu = gpus.entry(id).or_default();
                    if i == 0 {
                        gpu.dedicated = Some(value);
                    } else {
                        gpu.shared = Some(value);
                    }
                }
            }
        }
        if gpus.is_empty() {
            frame.unavailable.push(("GPU", reasons[0]));
        }
        for (i, ((luid, physical), gpu)) in gpus.into_iter().enumerate() {
            let model = self
                .names
                .get(&luid)
                .map(String::as_str)
                .unwrap_or("Adaptateur graphique");
            let title = format!("GPU {} · {model}", i + 1);
            frame.readings.push(Reading::new(
                Device::Gpu(luid, physical),
                title,
                gpu.readings(reasons),
            ));
        }
        Ok(())
    }
}
