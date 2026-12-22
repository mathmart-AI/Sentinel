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

pub(super) fn audit(out: &mut ResultSet) {
    checks::registry(out, read);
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
    audit(out);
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
