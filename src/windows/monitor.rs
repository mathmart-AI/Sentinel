//! Native, local counters only. No shell, admin worker, disk writes or network requests.
#[cfg(not(feature = "store"))]
pub(crate) mod activity;
mod pdh;
#[cfg(test)]
mod tests;
use super::{inventory, servicing};
use crate::{
    model::{Finding, Level},
    monitor::{self, Device, Frame, Metric, Missing, Reading, Sensors, Stamp, Value},
};
use ::windows::Win32::{
    NetworkManagement::{IpHelper::*, Ndis::IfOperStatusUp},
    System::{Power::*, SystemInformation::*, Threading::GetActiveProcessorGroupCount},
};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

#[derive(Default)]
pub(crate) struct Sampler {
    last: Option<Instant>,
    cpu: Option<[u64; 3]>,
    network: BTreeMap<u128, [u64; 2]>,
    counters: pdh::Counters,
}

impl Sampler {
    pub fn sample(&mut self) -> Frame {
        let stamp = Stamp::now();
        let delta = self
            .last
            .replace(stamp.at)
            .and_then(|last| monitor::elapsed(stamp.at - last));
        if delta.is_none() {
            self.cpu = None;
            self.network.clear();
        }
        let mut frame = Frame::new(stamp);
        frame.readings.push(Reading::new(
            Device::Cpu,
            "Processeur",
            [(Metric::Cpu, self.cpu())],
        ));
        frame.readings.push(memory());
        if let Err(e) = self.network(&mut frame, delta) {
            self.network.clear();
            frame.unavailable.push(("Réseau", e));
        }
        match battery() {
            Ok(battery) => frame.readings.push(battery),
            Err(e) => frame.unavailable.push(("Batterie", e)),
        }
        self.counters.read(&mut frame, delta.is_some());
        frame
    }

    fn cpu(&mut self) -> Value {
        // GetSystemTimes would otherwise report only the caller's primary group.
        if unsafe { GetActiveProcessorGroupCount() } > 1 {
            return Err(Missing::MultipleGroups);
        }
        let previous = self.cpu.take();
        let ticks = inventory::cpu_time().map_err(|e| provider_error(&e))?;
        self.cpu = Some(ticks);
        monitor::utilization(previous, ticks)
    }

    fn network(&mut self, frame: &mut Frame, delta: Option<Duration>) -> Result<(), Missing> {
        with_interfaces(|rows| {
            let old = std::mem::take(&mut self.network);
            for row in rows {
                if row.OperStatus != IfOperStatusUp || row.Type == IF_TYPE_SOFTWARE_LOOPBACK {
                    continue;
                }
                let id = row.InterfaceGuid.to_u128();
                if id == 0 || self.network.contains_key(&id) {
                    continue;
                }
                let name = label(&row.Alias);
                let name = if name.is_empty() {
                    format!("Interface {}", row.InterfaceIndex)
                } else {
                    name
                };
                let totals = [row.InOctets, row.OutOctets];
                self.network.insert(id, totals);
                let speed = |n: usize| monitor::rate(old.get(&id).map(|p| p[n]), totals[n], delta);
                frame.readings.push(Reading::new(
                    Device::Network(id),
                    name,
                    [(Metric::Receive, speed(0)), (Metric::Send, speed(1))],
                ));
            }
            if self.network.is_empty() {
                return Err(Missing::NoLink);
            }
            Ok(())
        })?
    }
}

// Keep the native table alive for the duration of a single, synchronous read.
pub(super) fn with_interfaces<T>(read: impl FnOnce(&[MIB_IF_ROW2]) -> T) -> Result<T, Missing> {
    struct Table(*mut MIB_IF_TABLE2);
    impl Drop for Table {
        fn drop(&mut self) {
            unsafe { FreeMibTable(self.0.cast()) };
        }
    }
    let mut raw = std::ptr::null_mut();
    let status = unsafe { GetIfTable2(&mut raw) };
    if status.is_err() || raw.is_null() {
        return Err(if status.0 == 5 {
            Missing::Denied
        } else {
            Missing::Interrupted
        });
    }
    let table = Table(raw);
    // SAFETY: IP Helper allocates a flexible array with NumEntries rows.
    // Use the ABI offset of Table (there may be padding) and keep its owner alive.
    let rows = unsafe {
        std::slice::from_raw_parts(
            std::ptr::addr_of!((*table.0).Table).cast::<MIB_IF_ROW2>(),
            (*table.0).NumEntries as usize,
        )
    };
    Ok(read(rows))
}

fn label(raw: &[u16]) -> String {
    let n = raw.iter().position(|&c| c == 0).unwrap_or(raw.len());
    String::from_utf16_lossy(&raw[..n])
        .trim()
        .replace(char::is_control, " ")
}

fn provider_error(error: &str) -> Missing {
    let code = error.to_ascii_uppercase();
    if code.contains("80070005") || code.contains("80041003") {
        Missing::Denied
    } else if code.contains("80041010") || code.contains("8004100E") {
        Missing::Unsupported
    } else {
        Missing::Interrupted
    }
}

fn memory() -> Reading {
    let mut m = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    let used = unsafe { GlobalMemoryStatusEx(&mut m) }
        .map_err(|e| provider_error(&e.to_string()))
        .and_then(|_| {
            m.ullTotalPhys
                .checked_sub(m.ullAvailPhys)
                .filter(|_| m.ullTotalPhys > 0)
                .ok_or(Missing::Interrupted)
        });
    let mut row = Reading::new(
        Device::Ram,
        "Mémoire vive",
        [(Metric::Memory, used.map(|v| v as f64))],
    );
    row.capacity = used.ok().map(|_| m.ullTotalPhys);
    row
}

fn battery() -> Result<Reading, Missing> {
    let mut power = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut power) }.map_err(|e| provider_error(&e.to_string()))?;
    if power.BatteryFlag == 128 {
        return Err(Missing::NoBattery);
    }
    if power.BatteryLifePercent > 100 {
        return Err(Missing::Unsupported);
    }
    let source = match power.ACLineStatus {
        1 if power.BatteryFlag != 255 && power.BatteryFlag & 8 != 0 => "En charge",
        1 => "Sur secteur",
        0 => "Sur batterie",
        _ => "Batterie",
    };
    Ok(Reading::new(
        Device::Battery,
        source,
        [(Metric::Charge, Ok(power.BatteryLifePercent as f64))],
    ))
}

pub fn sensors() -> Sensors {
    let stamp = Stamp::now();
    let mut findings = Vec::new();
    // Keep health and reliability records separate: not all providers
    // number their devices in the same way (USB, RAID, Storage Spaces).
    match servicing::storage("SELECT FriendlyName,HealthStatus FROM MSFT_PhysicalDisk") {
        Ok(rows) if !rows.is_empty() => {
            for (i, row) in rows.iter().take(32).enumerate() {
                let (level, state) = inventory::disk_health(row);
                let name = inventory::field(row, "FriendlyName");
                let title = if name.is_empty() {
                    format!("Support physique {}", i + 1)
                } else {
                    name
                };
                findings.push(Finding::new(level, title, state));
            }
        }
        other => {
            let why = other
                .err()
                .map_or(Missing::Unsupported, |e| provider_error(&e));
            findings.push(Finding::new(Level::Info, "Santé des disques", why.label()));
        }
    }
    let counters = servicing::storage(servicing::COUNTERS);
    match counters {
        Ok(rows) if !rows.is_empty() => {
            findings.extend(
                rows.iter()
                    .enumerate()
                    .take(32)
                    .map(|(i, r)| crate::disks::reliability(r, i + 1)),
            );
        }
        other => {
            let why = other
                .err()
                .map_or(Missing::Unsupported, |e| provider_error(&e));
            findings.push(Finding::new(
                Level::Info,
                "Température et usure",
                why.label(),
            ));
        }
    }
    Sensors { stamp, findings }
}
