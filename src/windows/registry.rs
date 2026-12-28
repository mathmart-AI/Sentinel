//! User-scoped repairs and read-only 64-bit probes. Never call this
//! from the UAC worker, which can run under a different Windows account.
use super::err;
use crate::{
    checks::{self, Hive, Reading, Rule},
    model::{Level, ResultSet},
    preferences::{Backend, Backup, Change, Setting, State},
};
use std::io::ErrorKind;
use winreg::{RegKey, enums::*};

const JOURNAL: &str = r"Software\SentinelMaintenance\PreferencesV1";

fn value(hive: Hive, path: &str, name: &str) -> Reading {
    let base = match hive {
        Hive::Machine => HKEY_LOCAL_MACHINE,
        Hive::User => HKEY_CURRENT_USER,
    };
    at(&RegKey::predef(base), path, name)
}

fn at(base: &RegKey, path: &str, name: &str) -> Reading {
    let raw = base
        .open_subkey_with_flags(path, KEY_QUERY_VALUE | KEY_WOW64_64KEY)
        .and_then(|k| k.get_raw_value(name));
    match raw {
        Ok(v) if v.vtype == REG_DWORD && v.bytes.len() == 4 => Reading::Value(u32::from_le_bytes(
            v.bytes.as_ref().try_into().expect("4 bytes"),
        )),
        Ok(_) => Reading::Invalid,
        Err(e) if e.kind() == ErrorKind::NotFound => Reading::Missing,
        Err(_) => Reading::Inaccessible,
    }
}
pub(super) fn read(r: &Rule) -> Reading {
    value(r.hive, r.path, r.name)
}
fn user(root: &RegKey, path: &str, name: &str) -> Result<Option<u32>, String> {
    match at(root, path, name) {
        Reading::Missing => Ok(None),
        Reading::Value(v) => Ok(Some(v)),
        Reading::Invalid => Err("Valeur de registre incompatible.".into()),
        Reading::Inaccessible => Err("Accès au registre refusé.".into()),
    }
}

struct Account {
    root: RegKey,
}

impl Account {
    fn current() -> Self {
        Self {
            root: RegKey::predef(HKEY_CURRENT_USER),
        }
    }
}

impl Backend for Account {
    fn read(&self, setting: Setting) -> Result<State, String> {
        let (path, name) = setting.key();
        let current = user(&self.root, path, name)?;
        let backup = match user(&self.root, JOURNAL, name)? {
            Some(2) => Some(Backup(None)),
            Some(v @ 0..=1) => Some(Backup(Some(v))),
            None => None,
            _ => return Err("Sauvegarde de préférence invalide.".into()),
        };
        Ok(State { current, backup })
    }
    fn save(
        &mut self,
        setting: Setting,
        expected: Option<Backup>,
        data: Option<Backup>,
    ) -> Result<(), String> {
        let (_, name) = setting.key();
        if self.read(setting)?.backup != expected {
            return Err("Sauvegarde modifiée entre-temps.".into());
        }
        let (key, _) = self
            .root
            .create_subkey_with_flags(JOURNAL, KEY_SET_VALUE)
            .map_err(err)?;
        match data {
            Some(Backup(original)) => key.set_value(name, &original.unwrap_or(2)).map_err(err),
            None => key.delete_value(name).map_err(err),
        }
    }
    fn write(
        &mut self,
        setting: Setting,
        previous: Option<u32>,
        next: Option<u32>,
    ) -> Result<(), String> {
        let (path, name) = setting.key();
        if user(&self.root, path, name)? != previous {
            return Err("Préférence modifiée entre-temps.".into());
        }
        match next {
            Some(v @ 0..=1) => self
                .root
                .create_subkey_with_flags(path, KEY_SET_VALUE)
                .and_then(|(key, _)| key.set_value(name, &v))
                .map_err(err),
            None => self
                .root
                .open_subkey_with_flags(path, KEY_SET_VALUE)
                .and_then(|key| key.delete_value(name))
                .map_err(err),
            _ => Err("Valeur refusée.".into()),
        }
    }
}

pub(super) fn software(out: &mut ResultSet) {
    let mut skipped = 0usize;
    let mut entries = std::collections::BTreeSet::new();
    for (hive, view) in [
        (HKEY_LOCAL_MACHINE, KEY_WOW64_64KEY),
        (HKEY_LOCAL_MACHINE, KEY_WOW64_32KEY),
        (HKEY_CURRENT_USER, KEY_WOW64_64KEY),
        (HKEY_CURRENT_USER, KEY_WOW64_32KEY),
    ] {
        let parent = RegKey::predef(hive).open_subkey_with_flags(
            r"Software\Microsoft\Windows\CurrentVersion\Uninstall",
            KEY_ENUMERATE_SUB_KEYS | view,
        );
        let parent = match parent {
            Ok(k) => k,
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            Err(_) => {
                skipped += 1;
                continue;
            }
        };
        for key in parent.enum_keys().take(8192) {
            let Ok(key) =
                key.and_then(|k| parent.open_subkey_with_flags(k, KEY_QUERY_VALUE | view))
            else {
                skipped += 1;
                continue;
            };
            if key
                .get_value::<u32, _>("SystemComponent")
                .is_ok_and(|v| v == 1)
                || key.get_value::<String, _>("ParentKeyName").is_ok()
            {
                continue;
            }
            let read = |s: &str| key.get_value::<String, _>(s).unwrap_or_default();
            if let Some(app) = crate::winget::Software::new(
                &read("DisplayName"),
                &read("DisplayVersion"),
                &read("Publisher"),
            ) {
                entries.insert(app);
            }
        }
    }
    out.software = entries.into_iter().collect();
    out.software.sort_by_cached_key(|s| s.name.to_lowercase());
    out.push(Level::Info, "Logiciels déclarés à Windows", format!("{} entrée(s) de bureau distincte(s), {skipped} accès incomplet(s). Inventaire local, pas un nombre de mises à jour.",out.software.len()));
}

const OPTIONS: &str = r"Software\SentinelMaintenance";

pub(crate) fn options() -> crate::preferences::Options {
    let default = crate::preferences::Options::default();
    let root = RegKey::predef(HKEY_CURRENT_USER);
    let Ok(key) = root.open_subkey_with_flags(OPTIONS, KEY_QUERY_VALUE) else {
        return default;
    };
    let Ok(bits @ 0..=15) = key.get_value::<u32, _>("BatchOptionsV1") else {
        return default;
    };
    crate::preferences::Options {
        apps: crate::winget::Options {
            unknown: bits & 1 != 0,
            pinned: bits & 2 != 0,
        },
        optional: bits & 4 != 0,
        quick_scan: bits & 8 != 0,
    }
}

#[cfg(not(test))]
pub(crate) fn save_options(next: crate::preferences::Options) -> Result<(), String> {
    let bits = u32::from(next.apps.unknown)
        | (u32::from(next.apps.pinned) << 1)
        | (u32::from(next.optional) << 2)
        | (u32::from(next.quick_scan) << 3);
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey_with_flags(OPTIONS, KEY_SET_VALUE)
        .map_err(err)?;
    key.set_value("BatchOptionsV1", &bits).map_err(err)?;
    if next != options() {
        return Err("Enregistrement des options non confirmé.".into());
    }
    Ok(())
}

#[cfg(all(not(test), not(feature = "store")))]
pub(crate) fn watch_settings() -> (crate::watch::Settings, Option<crate::watch::Later>) {
    use crate::watch::{Later, Settings};
    let Ok(key) =
        RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(OPTIONS, KEY_QUERY_VALUE)
    else {
        return Default::default();
    };
    let settings = key
        .get_value::<u32, _>("WatchOptionsV1")
        .ok()
        .and_then(Settings::decode)
        .unwrap_or_default();
    let later = key
        .get_value::<String, _>("ReleaseLaterV1")
        .ok()
        .and_then(|v| Later::decode(&v, time::OffsetDateTime::now_utc().unix_timestamp()));
    (settings, later)
}

#[cfg(all(not(test), not(feature = "store")))]
pub(crate) fn save_watch(settings: crate::watch::Settings) -> Result<(), String> {
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey_with_flags(OPTIONS, KEY_SET_VALUE | KEY_QUERY_VALUE)
        .map_err(err)?;
    key.set_value("WatchOptionsV1", &settings.encode())
        .map_err(err)?;
    if key.get_value::<u32, _>("WatchOptionsV1").map_err(err)? != settings.encode() {
        return Err("Enregistrement de la veille non confirmé.".into());
    }
    Ok(())
}

#[cfg(all(not(test), not(feature = "store")))]
pub(crate) fn save_reminder(later: &crate::watch::Later) -> Result<(), String> {
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey_with_flags(OPTIONS, KEY_SET_VALUE)
        .map_err(err)?;
    key.set_value("ReleaseLaterV1", &later.encode())
        .map_err(err)
}

pub(super) fn audit(out: &mut ResultSet) {
    checks::registry(out, read);
}

pub(super) fn preferences(out: &mut ResultSet) {
    for setting in Setting::ALL {
        match Account::current()
            .read(setting)
            .and_then(|s| s.plan(setting))
        {
            Ok(Some(change)) => out.preferences.push(change),
            Ok(None) => (),
            Err(e) => out.error(setting.label(), e),
        }
    }
}

pub(super) fn apply(out: &mut ResultSet, change: &Change) {
    apply_preferences(out, std::slice::from_ref(change));
    preferences(out);
}

pub(super) fn apply_preferences(out: &mut ResultSet, changes: &[Change]) {
    for change in changes {
        match change.apply(&mut Account::current()) {
        Ok(()) => out.push(
            Level::Ok,
            change.title(),
            "Valeur relue et vérifiée. Rouvrez l’Explorateur ou votre session pour voir le changement.",
        ),
        Err(e) => out.error(change.title(), e),
    }
    }
}

#[test]
fn round_trip_in_a_private_registry_fixture() {
    use ::windows::core::GUID;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let path = format!(
        r"Software\SentinelPreferenceFixture-{:?}",
        GUID::new().unwrap()
    );
    let (root, disposition) = hkcu.create_subkey(&path).unwrap();
    assert_eq!(disposition, REG_CREATED_NEW_KEY);
    let mut account = Account { root };
    for setting in Setting::ALL {
        let (key, name) = setting.key();
        let (fixture, _) = account.root.create_subkey(key).unwrap();
        fixture.set_value("Unrelated", &42u32).unwrap();
        for original in [None, Some(1 - setting.target())] {
            if let Some(value) = original {
                fixture.set_value(name, &value).unwrap();
            }
            let before = State {
                current: original,
                backup: None,
            };
            assert_eq!(account.read(setting).unwrap(), before);
            let change = before.plan(setting).unwrap().unwrap();
            change.apply(&mut account).unwrap();
            assert!(change.apply(&mut account).is_err());
            let state = account.read(setting).unwrap();
            assert_eq!(state.current, Some(setting.target()));
            assert_eq!(state.backup, Some(Backup(original)));
            state
                .plan(setting)
                .unwrap()
                .unwrap()
                .apply(&mut account)
                .unwrap();
            assert_eq!(account.read(setting).unwrap(), before);
            assert_eq!(fixture.get_value::<u32, _>("Unrelated").unwrap(), 42);
        }
        fixture.set_value(name, &"unexpected").unwrap();
        assert!(account.read(setting).is_err());
    }
    drop(account);
    hkcu.delete_subkey_all(&path).unwrap();
}
