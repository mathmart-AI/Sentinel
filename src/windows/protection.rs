use super::{
    err,
    inventory::{field, query},
    known_folder,
};
use crate::{
    cleanup::{is_link, safe_directory},
    model::{AdminTask, Advice, Level, Progress, Protection, ResultSet, Scan, scan_outcome},
};
use ::windows::Win32::{
    NetworkManagement::WindowsFirewall::*,
    System::{
        Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
        Threading::CREATE_NO_WINDOW,
    },
    UI::Shell::{FOLDERID_ProgramData, FOLDERID_ProgramFiles},
};
use std::{
    fs,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use wmi::WMIConnection;

const NAMESPACE: &str = r"ROOT\Microsoft\Windows\Defender";

fn status(conn: &WMIConnection) -> Result<Protection, String> {
    let rows = query(conn, "SELECT * FROM MSFT_MpComputerStatus")?;
    let row = rows.first().ok_or("Defender n’a pas renvoyé d’état.")?;
    let completed = |field: &str| crate::dates::wmi(row[field].as_str()?);
    Ok(Protection {
        mode: row["AMRunningMode"].as_str().map(str::to_owned),
        enabled: row["AntivirusEnabled"].as_bool(),
        realtime: row["RealTimeProtectionEnabled"].as_bool(),
        age: row["AntivirusSignatureAge"]
            .as_u64()
            .and_then(|n| n.try_into().ok()),
        quick_end: completed("QuickScanEndTime"),
        full_end: completed("FullScanEndTime"),
    })
}

// Compare only unambiguous active file resources in memory. Never log
// raw resource strings, which can include URLs or personal paths.
pub(super) fn active_files() -> Result<std::collections::HashSet<String>, String> {
    let conn = WMIConnection::with_namespace_path(NAMESPACE).map_err(err)?;
    let rows = query(&conn, "SELECT IsActive,Resources FROM MSFT_MpThreat")?;
    let mut files = std::collections::HashSet::new();
    for row in rows {
        if row["IsActive"].as_bool().ok_or("État non vérifié.")? {
            for value in row["Resources"].as_array().into_iter().flatten() {
                if let Some(path) = value.as_str().and_then(crate::startup::threat_file) {
                    files.insert(path);
                }
            }
        }
    }
    Ok(files)
}

fn threats(conn: &WMIConnection, out: &mut ResultSet) -> Result<usize, String> {
    let rows = query(conn, "SELECT ThreatName,IsActive FROM MSFT_MpThreat")?;
    let mut count = 0;
    let mut unknown = false;
    for item in &rows {
        match item["IsActive"].as_bool() {
            Some(true) => {
                count += 1;
                out.advise(Advice::Threat);
                if count <= 20 {
                    out.push(
                        Level::Critical,
                        "Menace active",
                        format!(
                            "{} · Ouvrez Sécurité Windows pour intervenir.",
                            field(item, "ThreatName")
                        ),
                    );
                }
            }
            Some(false) => (),
            None => unknown = true,
        }
    }
    if unknown {
        return Err("État de certaines détections indéterminé.".into());
    }
    out.push(
        if count > 0 {
            Level::Critical
        } else {
            Level::Info
        },
        "Historique Defender",
        format!(
            "Menaces actives · {count}     Anciennes détections inactives · {}",
            rows.len() - count
        ),
    );
    Ok(count)
}

fn firewall(out: &mut ResultSet) -> Result<(), String> {
    let policy: INetFwPolicy2 =
        unsafe { CoCreateInstance(&NetFwPolicy2, None, CLSCTX_INPROC_SERVER) }.map_err(err)?;
    for (profile, name) in [
        (NET_FW_PROFILE2_DOMAIN, "Domaine"),
        (NET_FW_PROFILE2_PRIVATE, "Privé"),
        (NET_FW_PROFILE2_PUBLIC, "Public"),
    ] {
        let title = format!("Pare-feu · {name}");
        match unsafe { policy.get_FirewallEnabled(profile) } {
            Ok(enabled) if enabled.as_bool() => out.push(Level::Ok, title, "Activé"),
            Ok(_) => out.push(
                Level::Warning,
                title,
                "Désactivé. Vérifiez la protection réseau dans Sécurité Windows.",
            ),
            Err(e) => out.error(title, e),
        }
    }
    Ok(())
}

pub(super) fn audit(out: &mut ResultSet) {
    let first = out.findings.len();
    match WMIConnection::with_namespace_path(NAMESPACE) {
        Ok(conn) => {
            match status(&conn) {
                Ok(info) => info.report(out),
                Err(e) => out.error("État Defender non vérifiable", e),
            }
            if let Err(e) = threats(&conn, out) {
                out.error("Menaces non vérifiables", e);
            }
        }
        Err(e) => out.error("Microsoft Defender indisponible", e),
    }
    if let Err(e) = firewall(out) {
        out.error("Pare-feu non vérifiable", e);
    }
    for (name, path, value) in [
        (
            "Contrôle de compte utilisateur (UAC)",
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System",
            "EnableLUA",
        ),
        (
            "Démarrage sécurisé (UEFI)",
            r"SYSTEM\CurrentControlSet\Control\SecureBoot\State",
            "UEFISecureBootEnabled",
        ),
    ] {
        let state = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE)
            .open_subkey(path)
            .and_then(|key| key.get_value::<u32, _>(value));
        match state {
            Ok(1) => out.push(Level::Ok, name, "Activé selon Windows."),
            Ok(0) => out.push(
                Level::Warning,
                name,
                "Désactivé selon Windows. Vérifiez la configuration du PC.",
            ),
            _ => out.push(
                Level::Warning,
                name,
                "État non disponible ou non pris en charge par ce PC.",
            ),
        }
    }
    if out.findings[first..]
        .iter()
        .any(|f| f.level >= Level::Warning)
    {
        out.advise(Advice::Security);
    }
}

fn executable() -> Result<PathBuf, String> {
    let mut folders = vec![];
    if let Ok(data) = known_folder(&FOLDERID_ProgramData) {
        let platform = data.join(r"Microsoft\Windows Defender\Platform");
        if safe_directory(&platform).is_ok()
            && let Ok(entries) = fs::read_dir(&platform)
        {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let Some(version) = name.to_str() else {
                    continue;
                };
                if !version.starts_with("4.")
                    || !version
                        .bytes()
                        .all(|c| c.is_ascii_digit() || matches!(c, b'.' | b'-'))
                {
                    continue;
                }
                let number = version
                    .split(['.', '-'])
                    .map(str::parse::<u32>)
                    .collect::<Result<Vec<_>, _>>();
                if let Ok(number) = number
                    && number.len() >= 4
                {
                    folders.push((number, entry.path()));
                }
            }
        }
    }
    folders.sort_by(|x, y| y.0.cmp(&x.0));
    folders.push((
        vec![],
        known_folder(&FOLDERID_ProgramFiles)?.join("Windows Defender"),
    ));
    for (_, dir) in folders {
        let executable = dir.join("MpCmdRun.exe");
        if safe_directory(&dir).is_ok()
            && fs::symlink_metadata(&executable).is_ok_and(|m| m.is_file() && !is_link(&m))
        {
            return Ok(executable);
        }
    }
    Err("Outil Microsoft Defender introuvable. Vérifiez l’antivirus installé.".into())
}

fn invoke(exe: &Path, args: &[&str]) -> Result<Option<i32>, String> {
    let guard = super::trust::defender(exe)?;
    let mut child = Command::new(exe)
        .current_dir(exe.parent().ok_or("Dossier Defender absent.")?)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW.0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(err)?;
    drop(guard);
    child.wait().map(|s| s.code()).map_err(err)
}

pub(super) fn scan(
    task: &AdminTask,
    out: &mut ResultSet,
    progress: &Progress,
) -> Result<(), String> {
    let conn = WMIConnection::with_namespace_path(NAMESPACE).map_err(err)?;
    let before = status(&conn)?;
    if !before.active() {
        before.report(out);
        return Err("Microsoft Defender n’est pas confirmé en mode actif. Utilisez l’antivirus qui protège ce PC.".into());
    }
    progress("Actualisation des signatures Defender".into());
    let exe = executable()?;
    match invoke(&exe, &["-SignatureUpdate"]) {
        Ok(Some(0)) => out.push(
            Level::Ok,
            "Signatures",
            "Recherche de définitions terminée.",
        ),
        Ok(code) => out.push(
            Level::Warning,
            "Définitions non actualisées",
            format!("Code {code:?}. Seules les signatures locales sont disponibles."),
        ),
        Err(e) => out.error("Définitions non actualisées", e),
    }
    if let AdminTask::Antivirus(kind) = task {
        let start = status(&conn)?;
        if !start.active() {
            return Err("Defender est passé en mode inactif.".into());
        }
        progress(format!("{} en cours · Microsoft Defender", task.title()));
        let scan_type = match kind {
            Scan::Quick => "1",
            Scan::Full => "2",
        };
        let started = time::OffsetDateTime::now_utc();
        let code = invoke(&executable()?, &["-Scan", "-ScanType", scan_type])?;
        progress("Vérification de la fin de l’analyse et des menaces actives".into());
        let after = status(&conn);
        let confirmed = after.as_ref().is_ok_and(|state| {
            state.confirms(&start, *kind, started, time::OffsetDateTime::now_utc())
        });
        let active = threats(&conn, out)
            .map_err(|e| out.error("Menaces non vérifiables", e))
            .ok();
        out.findings.push(scan_outcome(code, confirmed, active));
        after?.report(out);
    } else {
        status(&conn)?.report(out);
    }
    Ok(())
}

#[test]
#[ignore = "Requires an active Microsoft Defender installation. Does not launch MpCmdRun."]
fn live_defender() {
    let _com = super::Apartment::new(::windows::Win32::System::Com::COINIT_MULTITHREADED).unwrap();
    let conn = WMIConnection::with_namespace_path(NAMESPACE).expect("namespace Defender");
    assert!(
        status(&conn).expect("état Defender").active(),
        "mode Defender différent de Normal"
    );
    let mut result = ResultSet::default();
    threats(&conn, &mut result).expect("détections illisibles");
    active_files().expect("ressources de démarrage");
    let path = executable().expect("MpCmdRun absent");
    super::trust::defender(&path).expect("signature non confirmée");
}

fn private_query(namespace: &str, statement: &str) -> Result<Vec<serde_json::Value>, String> {
    let source = WMIConnection::with_namespace_path(namespace).map_err(err)?;
    source
        .set_proxy_blanket(wmi::AuthLevel::PktPrivacy)
        .map_err(err)?;
    query(&source, statement)
}

fn encryption() -> Result<Option<bool>, String> {
    let dir = super::system_dir()?;
    let Some(std::path::Component::Prefix(prefix)) = dir.components().next() else {
        return Err("Volume inconnu.".into());
    };
    let letter = prefix.as_os_str().to_string_lossy();
    let volumes = private_query(
        r"ROOT\CIMV2\Security\MicrosoftVolumeEncryption",
        "SELECT DriveLetter,ProtectionStatus FROM Win32_EncryptableVolume",
    )?;
    let volume = volumes
        .iter()
        .find(|row| field(row, "DriveLetter").eq_ignore_ascii_case(&letter));
    Ok(
        match volume.and_then(|row| row["ProtectionStatus"].as_u64()) {
            Some(1) => Some(true),
            Some(0) => Some(false),
            _ => None,
        },
    )
}

fn defender_features(out: &mut ResultSet) -> Result<(), String> {
    let conn = WMIConnection::with_namespace_path(NAMESPACE).map_err(err)?;
    if !status(&conn)?.active() {
        out.push(
            Level::Info,
            "Options Defender",
            "Mode actif non confirmé. Consultez l’antivirus qui protège ce PC.",
        );
        return Ok(());
    }
    let data = query(&conn, "SELECT * FROM MSFT_MpComputerStatus")?;
    let row = data.first().ok_or("État Defender non disponible.")?;
    crate::security::features(out, row);
    // A projection prevents collection of exclusions, paths and other policy contents.
    let projection = crate::security::PREFS.join(",");
    let data = query(
        &conn,
        &format!("SELECT {projection} FROM MSFT_MpPreference"),
    )?;
    crate::security::preferences(
        out,
        data.first()
            .ok_or("Options non communiquées par Defender.")?,
    );
    Ok(())
}

pub(super) fn advanced(out: &mut ResultSet, progress: &Progress) {
    progress("État Defender et pare-feu".into());
    audit(out);
    if let Err(e) = defender_features(out) {
        out.error("Contrôles avancés Defender non vérifiables", e);
    }
    if let Err(e) = firewall_rules(out) {
        out.error("Stratégies de pare-feu non vérifiables", e);
    }
    progress("Puce de sécurité et chiffrement du volume Windows".into());
    match encryption() {
        Ok(Some(true)) => out.push(
            Level::Ok,
            "BitLocker · volume Windows",
            "Protection active.",
        ),
        Ok(Some(false)) => out.push(
            Level::Warning,
            "BitLocker · volume Windows",
            "Protection désactivée ou suspendue. Vérifiez le chiffrement dans Windows.",
        ),
        Ok(None) => out.push(
            Level::Warning,
            "BitLocker",
            "État inconnu ou volume non pris en charge.",
        ),
        Err(e) => out.error("BitLocker non vérifiable", e),
    }
    match private_query(
        r"ROOT\CIMV2\Security\MicrosoftTpm",
        "SELECT IsEnabled_InitialValue,SpecVersion FROM Win32_Tpm",
    ) {
        Ok(rows) => match rows.first() {
            Some(tpm) if tpm["IsEnabled_InitialValue"].as_bool() == Some(true) => out.push(
                Level::Ok,
                "Puce TPM",
                format!(
                    "Détectée et activée · spécification {}",
                    field(tpm, "SpecVersion")
                ),
            ),
            Some(_) => out.push(
                Level::Warning,
                "Puce TPM",
                "Détectée, activation non confirmée.",
            ),
            None => out.push(
                Level::Warning,
                "Puce TPM",
                "Aucune puce signalée par le fournisseur Windows.",
            ),
        },
        Err(e) => out.error("Puce TPM non vérifiable", e),
    }
    progress("Intégrité de la mémoire et accès au Bureau à distance".into());
    match private_query(
        r"ROOT\Microsoft\Windows\DeviceGuard",
        "SELECT SecurityServicesRunning FROM Win32_DeviceGuard",
    ) {
        Ok(rows) => {
            if let Some(active) = rows
                .first()
                .and_then(|row| row["SecurityServicesRunning"].as_array())
            {
                for (id, name) in [(1, "Credential Guard"), (2, "Intégrité de la mémoire")] {
                    if active.iter().any(|entry| entry.as_u64() == Some(id)) {
                        out.push(Level::Ok, name, "En cours d’exécution.");
                    } else {
                        out.push(
                            Level::Info,
                            name,
                            "Non signalé comme actif. Vérifiez la compatibilité dans Windows.",
                        );
                    }
                }
            } else {
                out.push(
                    Level::Warning,
                    "Sécurité basée sur la virtualisation",
                    "État non disponible.",
                );
            }
        }
        Err(e) => out.error("Device Guard non vérifiable", e),
    }
    remote_desktop(out);
}

fn remote_desktop(out: &mut ResultSet) {
    let hklm = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE);
    let read = |path: &str, name: &str| {
        hklm.open_subkey(path)
            .and_then(|k| k.get_value::<u32, _>(name))
    };
    let setting = |path: &str, name: &str| {
        read(
            r"SOFTWARE\Policies\Microsoft\Windows NT\Terminal Services",
            name,
        )
        .or_else(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                read(path, name)
            } else {
                Err(e)
            }
        })
    };
    let rdp = setting(
        r"SYSTEM\CurrentControlSet\Control\Terminal Server",
        "fDenyTSConnections",
    );
    let nla = setting(
        r"SYSTEM\CurrentControlSet\Control\Terminal Server\WinStations\RDP-Tcp",
        "UserAuthentication",
    );
    let (level, text) = match (rdp, nla) {
        (Ok(1), _) => (
            Level::Info,
            "Connexions entrantes désactivées dans la configuration.",
        ),
        (Ok(0), Ok(1)) => (
            Level::Info,
            "Autorisé avec authentification au niveau du réseau (NLA).",
        ),
        (Ok(0), Ok(0)) => (
            Level::Warning,
            "Autorisé sans exigence NLA. Vérifiez le besoin de cet accès.",
        ),
        _ => (Level::Warning, "Configuration non vérifiable."),
    };
    out.push(level, "Bureau à distance", text);
}

fn firewall_rules(out: &mut ResultSet) -> Result<(), String> {
    let policy: INetFwPolicy2 =
        unsafe { CoCreateInstance(&NetFwPolicy2, None, CLSCTX_INPROC_SERVER) }.map_err(err)?;
    let active = unsafe { policy.CurrentProfileTypes() }.map_err(err)?;
    for (profile, name) in [
        (NET_FW_PROFILE2_DOMAIN, "Domaine"),
        (NET_FW_PROFILE2_PRIVATE, "Privé"),
        (NET_FW_PROFILE2_PUBLIC, "Public"),
    ] {
        let title = format!("Règles pare-feu · {name}");
        let enabled = unsafe { policy.get_FirewallEnabled(profile) };
        let inbound = unsafe { policy.get_DefaultInboundAction(profile) };
        let outbound = unsafe { policy.get_DefaultOutboundAction(profile) };
        let exceptions = unsafe { policy.get_BlockAllInboundTraffic(profile) };
        let notices = unsafe { policy.get_NotificationsDisabled(profile) };
        let (Ok(on), Ok(inbound), Ok(outbound), Ok(all), Ok(silent)) =
            (enabled, inbound, outbound, exceptions, notices)
        else {
            out.error(title, "Configuration non vérifiable pour ce profil.");
            continue;
        };
        let attached = if active & profile.0 != 0 {
            "Réseau actuel"
        } else {
            "Profil non utilisé actuellement"
        };
        let incoming = if all.as_bool() {
            "entrées bloquées, y compris les exceptions"
        } else if inbound == NET_FW_ACTION_BLOCK {
            "entrées bloquées par défaut"
        } else if inbound == NET_FW_ACTION_ALLOW {
            "entrées autorisées par défaut"
        } else {
            "règle entrante inconnue"
        };
        let outgoing = if outbound == NET_FW_ACTION_BLOCK {
            "sorties bloquées par défaut"
        } else if outbound == NET_FW_ACTION_ALLOW {
            "sorties autorisées par défaut"
        } else {
            "règle sortante inconnue"
        };
        let alerts = if silent.as_bool() {
            "notifications désactivées"
        } else {
            "notifications autorisées"
        };
        let level = if !on.as_bool() || (inbound != NET_FW_ACTION_BLOCK && !all.as_bool()) {
            Level::Warning
        } else {
            Level::Info
        };
        let state = if on.as_bool() {
            "pare-feu activé"
        } else {
            "pare-feu désactivé"
        };
        out.push(
            level,
            title,
            format!("{attached} · {state} · {incoming} · {outgoing} · {alerts}."),
        );
    }
    Ok(())
}
