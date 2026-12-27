//! Native measurements, read-only and unprivileged. The caller handles
//! scheduling, suspend gaps, and optional persistence of aggregates.
use super::{inventory, pdh, servicing};
use crate::{
    monitor::activity::{Process, ProcessId, Snapshot, Temperatures, valid_name},
    windows::elevation,
};
use ::windows::{
    Wdk::Graphics::Direct3D::*,
    Win32::{
        Foundation::{FILETIME, HANDLE, LUID},
        System::{ProcessStatus::*, Threading::*},
    },
    core::PWSTR,
};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use wmi::WMIConnection;

fn ticks(t: FILETIME) -> u64 {
    (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)
}

fn process(pid: u32, buffer: &mut [u16]) -> Option<(ProcessId, Process)> {
    // SAFETY: a successful OpenProcess transfers one closeable handle. No
    // memory read rights, adjustment of privileges or process control.
    let handle = unsafe {
        OwnedHandle::from_raw_handle(
            OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)
                .ok()?
                .0,
        )
    };
    if !elevation::same_user(&handle) {
        return None;
    }
    let raw = HANDLE(handle.as_raw_handle());
    let mut len = buffer.len() as u32;
    let [mut start, mut end, mut kernel, mut user] = [FILETIME::default(); 4];
    // SAFETY: these buffers live through their calls; all queries use the
    // same process handle, not a second lookup by reusable PID.
    unsafe {
        GetProcessTimes(raw, &mut start, &mut end, &mut kernel, &mut user).ok()?;
        QueryFullProcessImageNameW(
            raw,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut len,
        )
        .ok()?;
    }
    let leaf = buffer
        .get(..len as usize)?
        .rsplit(|&c| c == 92 || c == 47)
        .next()?;
    let name = String::from_utf16(leaf).ok()?;
    if !valid_name(&name) || ticks(start) == 0 || ticks(end) != 0 {
        return None;
    }

    let mut io = IO_COUNTERS::default();
    let cb = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    let mut memory = PROCESS_MEMORY_COUNTERS {
        cb,
        ..Default::default()
    };
    let bytes = unsafe { GetProcessIoCounters(raw, &mut io) }
        .ok()
        .and_then(|_| io.ReadTransferCount.checked_add(io.WriteTransferCount));
    let ram = unsafe { K32GetProcessMemoryInfo(raw, &mut memory, cb) }
        .as_bool()
        .then_some(memory.WorkingSetSize as u64);
    Some((
        ProcessId {
            pid,
            created: ticks(start),
        },
        Process {
            name,
            cpu_ticks: ticks(kernel).checked_add(ticks(user))?,
            bytes,
            ram,
        },
    ))
}

#[derive(Default)]
pub(crate) struct Sampler {
    gpu: Option<pdh::AppEngines>,
    retry: Option<std::time::Instant>,
}

impl Sampler {
    pub(crate) fn sample(&mut self) -> Option<Snapshot> {
        let Some(mut data) = processes() else {
            self.gpu = None;
            return None;
        };
        if self.gpu.is_none() && self.retry.is_none_or(|t| t.elapsed().as_secs() >= 60) {
            self.gpu = pdh::AppEngines::open();
            self.retry = Some(std::time::Instant::now());
        }
        if self
            .gpu
            .as_mut()
            .is_some_and(|q| q.read(&mut data).is_err())
        {
            self.gpu = None;
        }
        Some(data)
    }
}

fn processes() -> Option<Snapshot> {
    let mut ids = vec![0u32; 8192];
    let capacity = size_of_val(ids.as_slice()) as u32;
    let mut used = 0;
    // SAFETY: K32EnumProcesses reports bytes, bounded to this slice below.
    unsafe { K32EnumProcesses(ids.as_mut_ptr(), capacity, &mut used) }
        .ok()
        .ok()?;
    let mut data = Snapshot {
        cores: unsafe { GetActiveProcessorCount(ALL_PROCESSOR_GROUPS) },
        limited: used >= capacity,
        ..Default::default()
    };
    let mut buffer = vec![0u16; 32768];
    for &pid in ids.get(..used as usize / size_of::<u32>())? {
        if pid != 0
            && let Some((id, p)) = process(pid, &mut buffer)
        {
            data.processes.insert(id, p);
        }
    }
    (!data.processes.is_empty()).then_some(data)
}

fn gpu_temp(luid: u64) -> Option<f64> {
    let mut open = D3DKMT_OPENADAPTERFROMLUID {
        AdapterLuid: LUID {
            LowPart: luid as u32,
            HighPart: (luid >> 32) as i32,
        },
        ..Default::default()
    };
    // SAFETY: the LUID is supplied by DXGI. For every successful open the
    // kernel adapter is closed once, including failed queries.
    unsafe { D3DKMTOpenAdapterFromLuid(&mut open) }.ok().ok()?;

    let mut info = D3DKMT_ADAPTER_PERFDATA::default();
    let mut query = D3DKMT_QUERYADAPTERINFO {
        hAdapter: open.hAdapter,
        Type: KMTQAITYPE_ADAPTERPERFDATA,
        pPrivateDriverData: (&raw mut info).cast(),
        PrivateDriverDataSize: size_of_val(&info) as u32,
    };
    let status = unsafe { D3DKMTQueryAdapterInfo(&mut query) };
    let _ = unsafe {
        D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER {
            hAdapter: open.hAdapter,
        })
    };
    status.ok().ok()?;
    // D3DKMT_ADAPTER_PERFDATA::Temperature is in tenths of a degree Celsius.
    valid(f64::from(info.Temperature) / 10.)
}

fn valid(n: f64) -> Option<f64> {
    (1.0..=150.0).contains(&n).then_some(n)
}
fn hottest(old: &mut Option<f64>, n: f64) {
    if let Some(t) = valid(n) {
        *old = Some(old.map_or(t, |v| v.max(t)))
    }
}

fn provider(rows: &[serde_json::Value]) -> (Option<f64>, Option<f64>) {
    let (mut cpu, mut gpu) = (None, None);
    for r in rows.iter().take(512) {
        let Some(n) = r["Value"].as_f64() else {
            continue;
        };
        let id = inventory::field(r, "Identifier").to_ascii_lowercase();
        let name = inventory::field(r, "Name").to_ascii_lowercase();
        let family = id.split('/').nth(1).unwrap_or_default();
        if !id.contains("/temperature/") {
            continue;
        }
        if family.ends_with("cpu")
            && (name.contains("package")
                || name.contains("tctl")
                || name.contains("tdie")
                || name.starts_with("cpu core")
                || name.starts_with("core #")
                || name == "core max")
        {
            hottest(&mut cpu, n);
        } else if family.starts_with("gpu")
            && matches!(name.as_str(), "gpu core" | "gpu temperature")
        {
            hottest(&mut gpu, n);
        }
    }
    (cpu, gpu)
}

pub fn temperatures() -> Temperatures {
    let mut result = Temperatures::default();
    for &luid in pdh::graphics_names().keys() {
        if let Some(t) = gpu_temp(luid) {
            hottest(&mut result.gpu, t)
        }
    }
    for ns in [r"ROOT\LibreHardwareMonitor", r"ROOT\OpenHardwareMonitor"] {
        let Ok(conn) = WMIConnection::with_namespace_path(ns) else {
            continue;
        };
        if let Ok(rows) = inventory::query(
            &conn,
            "SELECT Name, Identifier, Value FROM Sensor WHERE SensorType='Temperature'",
        ) {
            let (cpu, gpu) = provider(&rows);
            result.cpu = result.cpu.or(cpu);
            result.gpu = result.gpu.or(gpu);
        }
        if result.cpu.is_some() && result.gpu.is_some() {
            break;
        }
    }
    if let Ok(rows) = servicing::storage("SELECT Temperature FROM MSFT_StorageReliabilityCounter") {
        for row in rows.iter().take(32) {
            if let Some(t) = row["Temperature"].as_f64() {
                hottest(&mut result.disk, t)
            }
        }
    }
    result
}

#[cfg(test)]
pub(super) fn live_counters() {
    let own = std::process::id();
    let before = std::time::Instant::now();
    let mut sampler = Sampler::default();
    let snapshot = sampler.sample().expect("Account counters not accessible");
    assert!(snapshot.cores > 0);
    assert!(
        snapshot
            .processes
            .iter()
            .any(|(id, p)| id.pid == own && p.ram.is_some_and(|n| n > 0))
    );
    assert!(snapshot.processes.values().all(|p| valid_name(&p.name)));
    let capture = before.elapsed();
    let name = snapshot
        .processes
        .iter()
        .find(|(k, _)| k.pid == own)
        .unwrap()
        .1
        .name
        .to_lowercase();
    // Two genuinely separate snapshots, read only. No process names in CI.
    std::thread::sleep(std::time::Duration::from_millis(550));
    let elapsed = before.elapsed().as_millis() as u64;
    let second = sampler.sample().expect("Second sample not accessible");
    let changes = second.compare(Some(&snapshot), elapsed);
    let engines = changes
        .apps
        .values()
        .filter_map(|row| row.gpu)
        .collect::<Vec<_>>();
    assert!(engines.iter().all(|n| (0.0..=100.0).contains(n)));
    println!("Applications with GPU measurements: {}", engines.len());
    let row = changes.apps.get(&name).expect("Witness not grouped");
    assert!(row.cpu.is_some_and(|n| (0.0..=100.0).contains(&n)));
    assert!(row.ram.is_some_and(|n| n > 0) && row.io.is_some());
    let t = temperatures();
    for temp in [t.cpu, t.gpu, t.disk].into_iter().flatten() {
        assert_eq!(valid(temp), Some(temp));
    }
    println!(
        "Counters: {:?} for {} processes; available CPU={}, GPU={}, storage={} (no names or IDs)",
        capture,
        snapshot.processes.len(),
        t.cpu.is_some(),
        t.gpu.is_some(),
        t.disk.is_some()
    );
}

#[test]
fn no_acpi_disk_or_fan_substitution_for_cpu_or_gpu() {
    use serde_json::json;
    let r = |n: &str, id: &str, t: f64| json!({"Name":n,"Identifier":id,"Value":t});
    assert_eq!(
        provider(&[
            r("CPU Package", "/intelcpu/0/temperature/1", 60.0),
            r("CPU Core #2", "/amdcpu/0/temperature/5", 65.),
            r("GPU Core", "/gpu-nvidia/0/temperature/0", 56.),
            r("GPU Core", "/gpu-nvidia/0/fan/0", 90.),
            r("GPU Hot Spot", "/gpu-nvidia/0/temperature/1", 102.),
            r("CPU Package", "/nvme/0/temperature/3", 88.),
            r("CPU Package", "/intelcpu/0/temperature/0", 255.),
        ]),
        (Some(65.), Some(56.))
    );
}
