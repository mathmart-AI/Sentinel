use super::err;
use crate::profiles::{Backend, Backup, Environment, Settings};
use ::windows::{
    Win32::{
        Foundation::{ERROR_NO_MORE_ITEMS, HLOCAL, LocalFree},
        System::Power::*,
    },
    core::GUID,
};
use serde::Deserialize;
use std::io::{self, ErrorKind};
use winreg::{RegKey, enums::*};
use wmi::WMIConnection;

const FLAGS: [(&str, &str); crate::profiles::LABELS.len()] = [
    (r"Software\Microsoft\GameBar", "AutoGameModeEnabled"),
    (
        r"Software\Microsoft\Windows\CurrentVersion\GameDVR",
        "AppCaptureEnabled",
    ),
    (r"System\GameConfigStore", "GameDVR_Enabled"),
    (
        r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
        "EnableTransparency",
    ),
    (
        r"Software\Microsoft\Windows\CurrentVersion\GameDVR",
        "HistoricalCaptureEnabled",
    ),
    (
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced",
        "TaskbarAnimations",
    ),
];
const JOURNAL: &str = r"Software\SentinelMaintenance";
const VALUE: &str = "ProfileBackupV1";

/// Read only the optional journal at startup. No enumeration or modification.
pub(crate) fn profile_interrupted() -> bool {
    !crate::store::ENABLED
        && journal(&[None; FLAGS.len()]).is_ok_and(|j| j.is_some_and(|b| b.temporary))
}

pub(super) struct WindowsProfile;

fn optional<T>(value: io::Result<T>) -> Result<Option<T>, String> {
    match value {
        Ok(v) => Ok(Some(v)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(err(e)),
    }
}

fn current_flag(path: &str, name: &str) -> Result<Option<u32>, String> {
    let Some(key) = optional(RegKey::predef(HKEY_CURRENT_USER).open_subkey(path))? else {
        return Ok(None);
    };
    let Some(value) = optional(key.get_raw_value(name))? else {
        return Ok(None);
    };
    if value.vtype != REG_DWORD || value.bytes.len() != 4 {
        return Err(format!(
            "Type inattendu pour {name}. Aucun réglage appliqué."
        ));
    }
    Ok(Some(u32::from_le_bytes(
        value.bytes.as_ref().try_into().map_err(err)?,
    )))
}

fn journal(flags: &[Option<u32>; FLAGS.len()]) -> Result<Option<Backup>, String> {
    let Some(key) = optional(RegKey::predef(HKEY_CURRENT_USER).open_subkey(JOURNAL))? else {
        return Ok(None);
    };
    let Some(data) = optional(key.get_value::<String, _>(VALUE))? else {
        return Ok(None);
    };
    let backup = crate::profiles::decode_backup(&data, flags)?;
    for settings in [
        Some(&backup.original),
        Some(&backup.applied),
        backup.pending.as_ref(),
    ]
    .into_iter()
    .flatten()
    {
        GUID::try_from(settings.scheme.as_str())
            .map_err(|_| "Identifiant de plan sauvegardé invalide.")?;
    }
    Ok(Some(backup))
}

pub(super) fn desktop_ac() -> bool {
    #[derive(Deserialize)]
    struct Kind {
        #[serde(rename = "PCSystemType")]
        kind: Option<u16>,
    }
    let mut power = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut power) }.is_err()
        || power.ACLineStatus != 1
        || power.BatteryFlag != 128
    {
        return false;
    }
    WMIConnection::new()
        .and_then(|c| c.raw_query::<Kind>("SELECT PCSystemType FROM Win32_ComputerSystem"))
        .is_ok_and(|rows| matches!(rows.as_slice(), [Kind { kind: Some(1 | 3) }]))
}

fn current_scheme() -> Result<String, String> {
    let mut address = std::ptr::null_mut();
    unsafe {
        PowerGetActiveScheme(None, &mut address).ok().map_err(err)?;
        if address.is_null() {
            return Err("Aucun plan actif.".into());
        }
        let scheme = *address;
        let _ = LocalFree(Some(HLOCAL(address.cast())));
        Ok(format!("{scheme:?}").to_lowercase())
    }
}

fn installed_schemes() -> Result<Vec<String>, String> {
    let mut schemes = vec![];
    for index in 0..1024 {
        let mut guid = GUID::zeroed();
        let mut length = size_of::<GUID>() as u32;
        // SAFETY: PowerEnumerate writes one GUID to the sized local buffer.
        let result = unsafe {
            PowerEnumerate(
                None,
                None,
                None,
                ACCESS_SCHEME,
                index,
                Some((&mut guid as *mut GUID).cast()),
                &mut length,
            )
        };
        if result == ERROR_NO_MORE_ITEMS {
            break;
        }
        result.ok().map_err(err)?;
        if length != size_of::<GUID>() as u32 {
            return Err("Plan d’alimentation invalide.".into());
        }
        schemes.push(format!("{guid:?}").to_lowercase());
    }
    schemes.sort();
    Ok(schemes)
}

impl Backend for WindowsProfile {
    fn inspect(&self) -> Result<Environment, String> {
        let machine = RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey(r"SOFTWARE\Microsoft\Cryptography")
            .and_then(|key| key.get_value::<String, _>("MachineGuid"))
            .map_err(err)?;
        let mut flags = [None; FLAGS.len()];
        for (i, (path, name)) in FLAGS.iter().enumerate() {
            flags[i] = current_flag(path, name)?;
        }
        Ok(Environment {
            machine,
            current: Settings {
                flags,
                scheme: current_scheme()?,
            },
            schemes: installed_schemes()?,
            desktop_ac: desktop_ac(),
            backup: journal(&flags)?,
        })
    }

    fn store(&mut self, backup: Option<&Backup>) -> Result<(), String> {
        let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
            .create_subkey(JOURNAL)
            .map_err(err)?;
        match backup {
            Some(data) => key
                .set_value(VALUE, &serde_json::to_string(data).map_err(err)?)
                .map_err(err)?,
            None => {
                optional(key.delete_value(VALUE))?;
            }
        }
        if journal(&[None; FLAGS.len()])?.as_ref() != backup {
            return Err("Sauvegarde non confirmée.".into());
        }
        Ok(())
    }

    fn write_flag(
        &mut self,
        index: usize,
        previous: Option<u32>,
        value: Option<u32>,
    ) -> Result<(), String> {
        let (path, name) = FLAGS.get(index).ok_or("Réglage inconnu.")?;
        if current_flag(path, name)? != previous {
            return Err(format!("Réglage {name} modifié entre-temps."));
        }
        let root = RegKey::predef(HKEY_CURRENT_USER);
        if let Some(value) = value {
            let (key, _) = root
                .create_subkey_with_flags(path, KEY_SET_VALUE)
                .map_err(err)?;
            key.set_value(name, &value).map_err(err)?;
        } else if let Some(key) = optional(root.open_subkey_with_flags(path, KEY_SET_VALUE))? {
            optional(key.delete_value(name))?;
        }
        Ok(())
    }

    fn write_scheme(&mut self, previous: &str, scheme: &str) -> Result<(), String> {
        let guid = GUID::try_from(scheme).map_err(err)?;
        if !installed_schemes()?.iter().any(|s| s == scheme) {
            return Err("Plan indisponible.".into());
        }
        if current_scheme()? != previous {
            return Err("Alimentation modifiée entre-temps.".into());
        }
        unsafe { PowerSetActiveScheme(None, Some(&guid)).ok().map_err(err) }
    }
}
