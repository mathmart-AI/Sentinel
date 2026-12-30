//! Capture only the fields needed to explain or suppress a comparison.
//! These queries run under the interactive account, not the elevated helper.
use crate::{
    benchmark::{Conditions, Context, ProfileState},
    profiles::Backend,
    windows::{
        inventory::{cpu_time, field, query},
        optimization::WindowsProfile,
        servicing::system_drive,
    },
};
use ::windows::Win32::System::Threading::GetActiveProcessorGroupCount;
use serde_json::Value;
use sha2::{Digest, Sha256};
use winreg::{RegKey, enums::HKEY_LOCAL_MACHINE};
use wmi::WMIConnection;

fn label(s: String) -> Option<String> {
    (!s.trim().is_empty() && s.len() <= 192 && !s.chars().any(char::is_control)).then_some(s)
}

fn number(v: &Value) -> Option<u64> {
    v.as_u64()
        .or_else(|| v.as_str()?.parse().ok())
        .filter(|&n| n > 0)
}

fn build() -> Option<String> {
    let key = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion")
        .ok()?;
    let n = key
        .get_value::<String, _>("CurrentBuildNumber")
        .ok()?
        .parse::<u32>()
        .ok()?;
    let rev = key.get_value::<u32, _>("UBR").ok()?;
    label(format!("{n}.{rev}"))
}

fn list(rows: &[Value], describe: impl Fn(&Value) -> Option<String>) -> Option<String> {
    let mut labels = rows.iter().map(describe).collect::<Option<Vec<_>>>()?;
    labels.sort();
    label(labels.join(" + "))
}

fn disk(conn: &WMIConnection, context: &mut Context) -> Option<()> {
    // system_drive() accepts a single drive letter followed by a colon.
    let drive = system_drive().ok()?;
    let partitions = format!(
        "ASSOCIATORS OF {{Win32_LogicalDisk.DeviceID='{drive}'}} \
         WHERE AssocClass=Win32_LogicalDiskToPartition"
    );
    let parts = query(conn, &partitions).ok()?;
    let [part] = parts.as_slice() else {
        return None;
    };
    let idx = u32::try_from(part["DiskIndex"].as_u64()?).ok()?;
    let physical = format!(
        "SELECT Model, Size, SerialNumber, FirmwareRevision FROM Win32_DiskDrive WHERE Index={idx}"
    );
    let disks = query(conn, &physical).ok()?;
    let [disk] = disks.as_slice() else {
        return None;
    };
    let name = label(field(disk, "Model"))?;
    let capacity = number(&disk["Size"])?;
    context.disk = label(format!("{name} · {} Go", capacity / 1_000_000_000));
    let serial = label(field(disk, "SerialNumber"))?;
    if serial.chars().all(|c| matches!(c, '0' | '-' | ' '))
        || matches!(
            serial.to_ascii_lowercase().as_str(),
            "none" | "unknown" | "n/a"
        )
    {
        return None;
    }
    let fw = label(field(disk, "FirmwareRevision"))?;
    let mut key = Sha256::new();
    key.update(capacity.to_le_bytes());
    key.update(fw.as_bytes());
    key.update([0]);
    key.update(serial.as_bytes());
    context.disk_key = Some(key.finalize().into());
    Some(())
}

fn snapshot() -> Conditions {
    let current = WindowsProfile.inspect().ok();
    let settings = current.as_ref().map(ProfileState::identify);
    let mut context = Context {
        build: build(),
        scheme: current.map(|env| env.current.scheme),
        ..Default::default()
    };
    if let Ok(conn) = WMIConnection::new() {
        if let Ok(rows) = query(
            &conn,
            "SELECT Name,NumberOfLogicalProcessors FROM Win32_Processor",
        ) {
            context.cpu = list(&rows, |r| {
                Some(format!(
                    "{} · {} threads",
                    label(field(r, "Name"))?,
                    number(&r["NumberOfLogicalProcessors"])?
                ))
            });
        }
        if let Ok(rows) = query(
            &conn,
            "SELECT Capacity,ConfiguredClockSpeed FROM Win32_PhysicalMemory",
        ) {
            context.memory = list(&rows, |r| {
                Some(format!(
                    "{} Mio · {} MHz",
                    number(&r["Capacity"])? / 1_048_576,
                    number(&r["ConfiguredClockSpeed"])?
                ))
            });
        }
        if let Ok(rows) = query(
            &conn,
            "SELECT Name,DriverVersion FROM Win32_VideoController",
        ) {
            context.graphics = list(&rows, |r| label(field(r, "Name")));
            context.drivers = list(&rows, |r| {
                Some(format!(
                    "{} : {}",
                    label(field(r, "Name"))?,
                    label(field(r, "DriverVersion"))?
                ))
            });
        }
        let _ = disk(&conn, &mut context);
    }
    Conditions { context, settings }
}

pub(super) fn collect() -> Conditions {
    let mut data = snapshot();
    if unsafe { GetActiveProcessorGroupCount() } == 1
        && let Ok(start) = cpu_time()
    {
        std::thread::sleep(std::time::Duration::from_millis(900));
        data.context.load = cpu_time()
            .ok()
            .and_then(|end| crate::monitor::utilization(Some(start), end).ok())
            .map(|n| n.round() as u8);
    }
    data
}

pub(super) fn unchanged(before: &Conditions) -> bool {
    let mut after = snapshot();
    after.context.load = before.context.load;
    before.context == after.context && before.settings == after.settings
}
