use super::{err, updates};
use crate::{
    catalog::Device,
    model::{Advice, Finding, FollowUp, Level, Progress, ResultSet, bytes},
};
use serde_json::Value;
use std::collections::HashMap;
use wmi::{Variant, WMIConnection};

// Use dynamic rows for providers with optional fields across Windows builds.
pub(super) fn query(conn: &WMIConnection, statement: &str) -> Result<Vec<Value>, String> {
    conn.raw_query::<HashMap<String, Variant>>(statement)
        .map_err(err)?
        .into_iter()
        .map(|row| serde_json::to_value(row).map_err(err))
        .collect()
}

pub(super) fn field(row: &Value, key: &str) -> String {
    row[key].as_str().unwrap_or_default().trim().to_owned()
}

fn hardware(row: &Value) -> Vec<String> {
    ["HardwareID", "CompatibleID"]
        .iter()
        .filter_map(|k| row[k].as_array())
        .flatten()
        .filter_map(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

pub(super) fn devices(out: &mut ResultSet, progress: &Progress) -> Result<(), String> {
    progress("Lecture des pilotes installés".into());
    let cim = WMIConnection::new().map_err(err)?;
    let records = query(
        &cim,
        "SELECT DeviceID,DeviceName,DeviceClass,DriverProviderName,DriverVersion,DriverDate,InfName,IsSigned FROM Win32_PnPSignedDriver",
    );
    let mut device_map = HashMap::<String, Device>::new();
    match records {
        Err(e) => out.error("Versions des pilotes indisponibles", e),
        Ok(rows) => {
            for row in rows {
                let id = field(&row, "DeviceID").to_uppercase();
                if id.is_empty() {
                    continue;
                }
                let date = crate::catalog::driver_date(&field(&row, "DriverDate"));
                device_map.insert(
                    id,
                    Device {
                        name: field(&row, "DeviceName"),
                        class: field(&row, "DeviceClass"),
                        provider: field(&row, "DriverProviderName"),
                        version: field(&row, "DriverVersion"),
                        date,
                        inf: field(&row, "InfName"),
                        signed: row["IsSigned"].as_bool(),
                        ..Device::default()
                    },
                );
            }
        }
    }
    progress("Contrôle des périphériques Plug-and-Play".into());
    match query(
        &cim,
        "SELECT DeviceID,Name,PNPClass,Manufacturer,ConfigManagerErrorCode,HardwareID,CompatibleID FROM Win32_PnPEntity",
    ) {
        Err(e) => out.error("État des périphériques non vérifiable", e),
        Ok(rows) => {
            for row in rows {
                let id = field(&row, "DeviceID").to_uppercase();
                if id.is_empty() {
                    continue;
                }
                let device = device_map.entry(id).or_default();
                let name = field(&row, "Name");
                if !name.is_empty() {
                    device.name = name;
                }
                if device.provider.is_empty() {
                    device.provider = field(&row, "Manufacturer");
                }
                if device.class.is_empty() {
                    device.class = field(&row, "PNPClass");
                }
                device.problem = row["ConfigManagerErrorCode"].as_u64().map(|v| v as u32);
                device.hardware = hardware(&row);
            }
        }
    }
    if device_map.is_empty() {
        return Err("Aucun périphérique lisible via Windows.".into());
    }
    let mut devices: Vec<_> = device_map.into_values().collect();
    for d in &mut devices {
        if d.name.is_empty() {
            d.name = "Périphérique sans nom".into();
        }
        if d.class.is_empty() {
            d.class = "Autre".into();
        }
    }
    devices.sort_by_cached_key(|d| {
        (
            !d.needs_attention(),
            d.class.to_lowercase(),
            d.name.to_lowercase(),
        )
    });
    let issues = devices.iter().filter(|d| d.needs_attention()).count();
    if issues > 0 {
        out.advise(Advice::Drivers);
    }
    let versions = devices.iter().filter(|d| !d.version.is_empty()).count();
    out.push(
        if issues > 0 {
            Level::Warning
        } else {
            Level::Info
        },
        "Périphériques",
        format!(
            "{} périphériques · {versions} versions lues · {issues} à vérifier.",
            devices.len()
        ),
    );
    for d in devices.iter().filter(|d| d.needs_attention()).take(32) {
        let name: String = d.name.chars().take(160).collect();
        let version = if d.version.is_empty() {
            "non lue"
        } else {
            &d.version
        };
        out.push(
            Level::Info,
            format!("À vérifier · {name}"),
            format!(
                "{} · Version {version}. {}",
                d.status(),
                d.guidance().unwrap_or_default()
            ),
        );
    }
    if issues > 32 {
        out.push(
            Level::Info,
            "Périphériques",
            "Détail limité à 32 appareils. Consultez la liste complète dans Matériel.",
        );
    }
    out.devices = Some(devices);
    Ok(())
}

pub(super) fn overview(out: &mut ResultSet) {
    use crate::health::Area;
    #[cfg(not(feature = "store"))]
    super::connectivity::support(out);
    match WMIConnection::new() {
        Ok(cim) => {
            for (name, stmt, fields) in [
                (
                    "Ordinateur",
                    "SELECT Manufacturer,Model FROM Win32_ComputerSystem",
                    &["Manufacturer", "Model"][..],
                ),
                (
                    "Windows",
                    "SELECT Caption,Version,OSArchitecture,BuildNumber,ProductType FROM Win32_OperatingSystem",
                    &["Caption", "Version", "OSArchitecture"],
                ),
                ("Processeur", "SELECT Name FROM Win32_Processor", &["Name"]),
                (
                    "Graphiques",
                    "SELECT Name,DriverVersion FROM Win32_VideoController",
                    &["Name", "DriverVersion"],
                ),
                (
                    "Carte mère",
                    "SELECT Manufacturer,Product FROM Win32_BaseBoard",
                    &["Manufacturer", "Product"],
                ),
                (
                    "BIOS",
                    "SELECT Manufacturer,SMBIOSBIOSVersion FROM Win32_BIOS",
                    &["Manufacturer", "SMBIOSBIOSVersion"],
                ),
                (
                    "Réseau",
                    "SELECT Name FROM Win32_NetworkAdapter WHERE PhysicalAdapter=True",
                    &["Name"],
                ),
            ] {
                match query(&cim, stmt) {
                    Ok(rows) => {
                        for row in rows {
                            let description = fields
                                .iter()
                                .map(|f| field(&row, f))
                                .filter(|s| !s.is_empty())
                                .collect::<Vec<_>>()
                                .join(" · ");
                            if !description.is_empty() {
                                out.push(Level::Info, name, description);
                            }
                            #[cfg(feature = "store")]
                            if name == "Windows"
                                && row["ProductType"].as_u64() == Some(1)
                                && field(&row, "BuildNumber") == "19045"
                            {
                                out.push(Level::Warning,"Windows 10 · version 22H2",
                                    "Fin du support standard le 14 octobre 2025. Vérifiez la couverture des mises à jour de sécurité étendues (ESU) ou la migration vers une version prise en charge. Inscription ESU non vérifiée.");
                            }
                        }
                    }
                    Err(e) => out.error(name, e),
                }
            }
            let first = out.findings.len();
            storage(&cim, out);
            out.assess(Area::Storage, first);
            let first = out.findings.len();
            battery(&cim, out);
            performance(&cim, out);
            out.assess(Area::Reliability, first);
            let first = out.findings.len();
            startup(&cim, out);
            out.assess(Area::Performance, first);
        }
        Err(e) => {
            out.error("Inventaire du PC", e);
            for area in [Area::Reliability, Area::Storage, Area::Performance] {
                out.assess(area, 0);
            }
        }
    }
    let first = out.findings.len();
    ram(out);
    out.assess(Area::Performance, first);
    let first = out.findings.len();
    restart(out);
    out.assess(Area::Reliability, first);
}

fn startup(cim: &WMIConnection, out: &mut ResultSet) {
    match query(cim, "SELECT Name FROM Win32_StartupCommand") {
        Ok(items) => {
            let count = items.len();
            if count >= 15 {
                out.advise(Advice::Startup);
            }
            let names = items
                .iter()
                .map(|r| field(r, "Name"))
                .take(10)
                .collect::<Vec<_>>()
                .join(", ");
            out.findings.push(
                Finding::new(
                    if count >= 15 {
                        Level::Warning
                    } else {
                        Level::Info
                    },
                    format!("Démarrage · {count} entrées"),
                    if count == 0 {
                        "Aucune entrée trouvée.".into()
                    } else {
                        names
                    },
                )
                .suggest(FollowUp::Startup),
            );
        }
        Err(e) => out.error("Démarrage", e),
    }
}

fn ram(out: &mut ResultSet) {
    use ::windows::Win32::System::SystemInformation::*;
    let mut memory = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    match unsafe { GlobalMemoryStatusEx(&mut memory) } {
        Ok(()) => {
            if memory.dwMemoryLoad >= 90 {
                out.advise(Advice::Memory);
            }
            out.push(
                if memory.dwMemoryLoad >= 90 {
                    Level::Warning
                } else {
                    Level::Info
                },
                "Mémoire vive",
                format!(
                    "{} au total · {} % utilisés · {} disponibles",
                    bytes(memory.ullTotalPhys),
                    memory.dwMemoryLoad,
                    bytes(memory.ullAvailPhys)
                ),
            )
        }
        Err(e) => out.error("Mémoire vive", e),
    }
}

fn restart(out: &mut ResultSet) {
    match updates::pending() {
        Ok(true) => {
            out.restart = true;
            out.advise(Advice::Restart);
            out.push(
                Level::Warning,
                "Redémarrage demandé",
                "Terminez les opérations Windows en cours avant une nouvelle installation.",
            );
        }
        Ok(false) => out.push(
            Level::Ok,
            "Windows Update",
            "Aucun redémarrage demandé par Windows Update.",
        ),
        Err(e) => out.error("État du redémarrage", e),
    }
}

fn storage(cim: &WMIConnection, out: &mut ResultSet) {
    match query(
        cim,
        "SELECT DeviceID,Size,FreeSpace FROM Win32_LogicalDisk WHERE DriveType=3",
    ) {
        Err(e) => out.error("Volumes locaux", e),
        Ok(rows) if rows.is_empty() => out.error("Volumes locaux", "Aucun volume fixe vérifiable."),
        Ok(rows) => {
            for row in rows {
                let title = format!("Volume {}", field(&row, "DeviceID"));
                if let (Some(size), Some(free)) = (row["Size"].as_u64(), row["FreeSpace"].as_u64())
                    && size != 0
                {
                    let ratio = free as f64 / size as f64;
                    let warning = ratio < 0.1 || free < 10 * 1024 * 1024 * 1024;
                    if warning {
                        out.advise(Advice::Storage);
                    }
                    out.push(
                        if warning { Level::Warning } else { Level::Ok },
                        title,
                        format!(
                            "{} libres sur {} · {:.0} % libres{}",
                            bytes(free),
                            bytes(size),
                            ratio * 100.,
                            if warning {
                                " · Pensez au nettoyage."
                            } else {
                                ""
                            }
                        ),
                    );
                } else {
                    out.error(title, "Espace libre non disponible.");
                }
            }
        }
    }
    let disk_info = WMIConnection::with_namespace_path(r"ROOT\Microsoft\Windows\Storage")
        .map_err(err)
        .and_then(|conn| {
            query(
                &conn,
                "SELECT FriendlyName,MediaType,HealthStatus FROM MSFT_PhysicalDisk",
            )
        });
    match disk_info {
        Err(e) => out.error("État des disques", e),
        Ok(rows) if rows.is_empty() => {
            out.error("État des disques", "Aucun disque physique lisible.")
        }
        Ok(rows) => {
            for row in rows {
                let kind = match row["MediaType"].as_u64() {
                    Some(4) => "SSD",
                    Some(3) => "HDD",
                    _ => "Disque",
                };
                let (level, state) = disk_health(&row);
                if matches!(row["HealthStatus"].as_u64(), Some(1 | 2)) {
                    out.advise(Advice::Backup);
                }
                out.push(
                    level,
                    format!("{kind} · {}", field(&row, "FriendlyName")),
                    state,
                );
            }
        }
    }
}

pub(super) fn disk_health(row: &Value) -> (Level, &'static str) {
    match row["HealthStatus"].as_u64() {
        Some(0) => (Level::Ok, "État normal"),
        Some(1) => (Level::Warning, "Avertissement · vérifiez les sauvegardes"),
        Some(2) => (
            Level::Critical,
            "Défaillance signalée · sauvegardez vos fichiers",
        ),
        _ => (Level::Error, "Santé non vérifiable"),
    }
}

pub(super) fn cpu_time() -> Result<[u64; 3], String> {
    use ::windows::Win32::{Foundation::FILETIME, System::Threading::GetSystemTimes};
    let mut idle = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    unsafe {
        GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).map_err(err)?;
    }
    Ok([idle, kernel, user]
        .map(|v| (u64::from(v.dwHighDateTime) << 32) | u64::from(v.dwLowDateTime)))
}

pub(super) fn tuning(out: &mut ResultSet) {
    use crate::profiles::Backend;
    let first = cpu_time();
    let start = std::time::Instant::now();
    ram(out);
    match WMIConnection::new() {
        Ok(cim) => {
            performance(&cim, out);
            startup(&cim, out);
            battery(&cim, out);
            match query(&cim,"SELECT AllocatedBaseSize,CurrentUsage,PeakUsage FROM Win32_PageFileUsage"){
                Ok(rows) if rows.is_empty()=>out.push(Level::Warning,"Fichier d’échange","Aucun fichier actif signalé. Vérifiez la gestion de la mémoire virtuelle dans Windows."),
                Ok(rows)=>{
                    for (i,row) in rows.iter().enumerate(){
                        let title=format!("Fichier d’échange · {}",i+1);
                        let (Some(size),Some(current),Some(peak))=(row["AllocatedBaseSize"].as_u64(),row["CurrentUsage"].as_u64(),row["PeakUsage"].as_u64()) else {
                            out.error(title,"Données incomplètes.");
                            continue;
                        };
                        if size==0 || current>size {
                            out.error(title,"Taille non vérifiable.");
                        } else {
                            let load=(current as f64/size as f64)*100.;
                            out.push(if load>=90. {Level::Warning}else{Level::Info},title,
                                format!("{current} Mo utilisés sur {size} Mo · pic {peak} Mo. Ne désactivez pas la mémoire virtuelle pour jouer."));
                        }
                    }
                }
                Err(e)=>out.error("Fichier d’échange",e),
            }
            match query(
                &cim,
                "SELECT AutomaticManagedPagefile FROM Win32_ComputerSystem",
            )
            .and_then(|rows| {
                rows.first()
                    .and_then(|r| r["AutomaticManagedPagefile"].as_bool())
                    .ok_or("État non disponible.".to_string())
            }) {
                Ok(true) => out.push(
                    Level::Info,
                    "Gestion de la mémoire virtuelle",
                    "Taille gérée automatiquement.",
                ),
                Ok(false) => out.push(
                    Level::Info,
                    "Gestion de la mémoire virtuelle",
                    "Taille personnalisée. Vérifiez l’usage avant de la modifier.",
                ),
                Err(e) => out.error("Mémoire virtuelle", e),
            }
            match query(&cim, "SELECT LastBootUpTime FROM Win32_OperatingSystem")
                .ok()
                .and_then(|rows| crate::dates::wmi(rows.first()?["LastBootUpTime"].as_str()?))
            {
                Some(last) if last <= time::OffsetDateTime::now_utc() => {
                    let hours = (time::OffsetDateTime::now_utc() - last).whole_hours();
                    out.push(Level::Info,"Dernier démarrage du système",format!("{} · {} j {} h. Le démarrage rapide peut conserver la session du noyau.",crate::dates::timestamp(last),hours/24,hours%24));
                }
                _ => out.error("Dernier démarrage", "Date inconnue."),
            }
        }
        Err(e) => out.error("Performances WMI", e),
    }
    match super::optimization::WindowsProfile.inspect() {
        Ok(env) => out.findings.push(
            Finding::new(
                Level::Info,
                "Alimentation",
                format!(
                    "Plan actif · {}. Haute performance pour le jeu : {}.",
                    env.current.describe(crate::profiles::LABELS.len()),
                    if env.desktop_ac
                        && env
                            .schemes
                            .iter()
                            .any(|s| s == crate::profiles::PERFORMANCE)
                    {
                        "disponible"
                    } else {
                        "non proposée sur ce PC"
                    }
                ),
            )
            .suggest(FollowUp::Profiles),
        ),
        Err(e) => out.error("Alimentation", e),
    }
    // A one-second minimum avoids converting a single idle tick into a recommendation.
    std::thread::sleep(std::time::Duration::from_secs(1).saturating_sub(start.elapsed()));
    match first.and_then(|a|crate::diagnostics::cpu(a,cpu_time()?).ok_or("Échantillon non exploitable.".to_string())) {
        Ok(load)=>out.push(if load>=90{Level::Warning}else{Level::Info},"Charge processeur",
            format!("{load} % sur {:.1} s · mesure ponctuelle. Refaire la mesure au repos avant de conclure.",start.elapsed().as_secs_f32())),
        Err(e)=>out.error("Charge processeur",e),
    }
    out.findings
        .sort_by_key(|item| std::cmp::Reverse(item.level));
}

fn capacity() -> Option<Vec<u32>> {
    let source = WMIConnection::with_namespace_path(r"ROOT\WMI").ok()?;
    let collect = |query_text: &str, key: &str| {
        query(&source, query_text)
            .ok()?
            .iter()
            .map(|r| Some((field(r, "InstanceName"), r[key].as_u64()?)))
            .collect::<Option<Vec<_>>>()
    };
    let design = collect(
        "SELECT InstanceName,DesignedCapacity FROM BatteryStaticData WHERE Active=True",
        "DesignedCapacity",
    )?;
    let full = collect(
        "SELECT InstanceName,FullChargedCapacity FROM BatteryFullChargedCapacity WHERE Active=True",
        "FullChargedCapacity",
    )?;
    crate::battery::health(&design, &full)
}

fn battery(cim: &WMIConnection, out: &mut ResultSet) {
    use ::windows::Win32::System::Power::*;
    let mut power = SYSTEM_POWER_STATUS::default();
    let known = unsafe { GetSystemPowerStatus(&mut power) }.is_ok();
    if known && power.BatteryFlag == 128 {
        return;
    }
    let charge = if known && power.BatteryLifePercent <= 100 {
        format!("Charge · {} %", power.BatteryLifePercent)
    } else {
        "Charge inconnue".into()
    };
    let supply = match (known, power.ACLineStatus) {
        (true, 0) => "Sur batterie",
        (true, 1) => "Sur secteur",
        _ => "Alimentation inconnue",
    };
    let packs = capacity().or_else(|| {
        let rows = query(
            cim,
            "SELECT DeviceID,DesignCapacity,FullChargeCapacity FROM Win32_Battery",
        )
        .ok()?;
        let read = |field_name: &str| {
            rows.iter()
                .map(|r| Some((field(r, "DeviceID"), r[field_name].as_u64()?)))
                .collect::<Option<Vec<_>>>()
        };
        crate::battery::health(&read("DesignCapacity")?, &read("FullChargeCapacity")?)
    });
    let worn = packs
        .as_ref()
        .is_some_and(|items| items.iter().any(|n| *n < 70));
    let health = match packs {
        Some(items) => format!(
            "Capacité estimée par rapport à l’origine · {}",
            items
                .iter()
                .map(|n| format!("{n} %"))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        None => "Capacité d’origine ou de pleine charge non disponible.".into(),
    };
    out.push(
        if worn { Level::Warning } else { Level::Info },
        "Batterie",
        format!("{supply} · {charge}. {health}"),
    );
}

fn performance(cim: &WMIConnection, out: &mut ResultSet) {
    let services = [
        "wuauserv",
        "BITS",
        "Dnscache",
        "EventLog",
        "Schedule",
        "WinDefend",
        "MpsSvc",
        "CryptSvc",
        "TrustedInstaller",
    ];
    let criteria = services
        .iter()
        .map(|name| format!("Name='{name}'"))
        .collect::<Vec<_>>()
        .join(" OR ");
    match query(
        cim,
        &format!("SELECT Name,State,StartMode FROM Win32_Service WHERE {criteria}"),
    ) {
        Err(e) => out.error("Services essentiels", e),
        Ok(rows) => {
            let mut issues = vec![];
            for service in services {
                let Some(row) = rows
                    .iter()
                    .find(|r| field(r, "Name").eq_ignore_ascii_case(service))
                else {
                    issues.push(format!("{service} introuvable"));
                    continue;
                };
                let mode = field(row, "StartMode");
                let state = field(row, "State");
                if mode == "Disabled" {
                    issues.push(format!("{service} désactivé"));
                } else if mode == "Auto" && state != "Running" {
                    issues.push(format!("{service} en démarrage automatique · {state}"));
                } else if mode.is_empty() || state.is_empty() {
                    issues.push(format!("{service} non vérifiable"));
                }
            }
            if issues.is_empty() {
                out.push(Level::Ok,"Services essentiels","Aucun des neuf services contrôlés n’est désactivé ni arrêté en mode automatique.");
            } else {
                out.push(
                    Level::Warning,
                    "Services à examiner",
                    format!(
                        "{}. Un antivirus tiers ou une stratégie du PC peut expliquer cet état.",
                        issues.join(", ")
                    ),
                );
            }
        }
    }
    memory_consumers(cim, out);
}

pub(super) fn profile_overview(out: &mut ResultSet) {
    let first = out.findings.len();
    ram(out);
    match WMIConnection::new() {
        Ok(cim) => {
            memory_consumers(&cim, out);
            startup(&cim, out);
        }
        Err(e) => out.push(Level::Warning, "Charge du PC non vérifiée", err(e)),
    }
    // Load and startup counts are context, not verification failures of
    // the profile just applied. The health report still flags them.
    for item in &mut out.findings[first..] {
        if item.level == Level::Warning
            && (item.title.starts_with("Démarrage ·") || item.title == "Mémoire vive")
        {
            item.level = Level::Info;
        }
    }
}

fn memory_consumers(cim: &WMIConnection, out: &mut ResultSet) {
    match query(cim, "SELECT Name,WorkingSetSize FROM Win32_Process") {
        Err(e) => out.push(Level::Warning, "Processus en mémoire", e),
        Ok(rows) => {
            let top = crate::profiles::memory_usage(rows.iter().filter_map(|row| {
                let raw = &row["WorkingSetSize"];
                let size = raw.as_u64().or_else(|| raw.as_str()?.parse().ok())?;
                Some((field(row, "Name"), size))
            }));
            if !top.is_empty() {
                let details = top
                    .into_iter()
                    .map(|(name, size, count)| {
                        if count > 1 {
                            format!("{name} (×{count}) · {}", bytes(size))
                        } else {
                            format!("{name} · {}", bytes(size))
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                out.push(Level::Info, "Processus les plus présents en mémoire",
                    format!("{details}\nEstimation par nom de processus ; la mémoire partagée peut être comptée plusieurs fois."));
            }
        }
    }
}
