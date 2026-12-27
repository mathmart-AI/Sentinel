//! Current-user Explorer approval only. We never write a command to Run,
//! move an executable, touch a service/task or ask a privileged worker.
//! Unknown binary formats and changes made outside Sentinel are read-only.
use super::super::{err, trust};
use super::{Local, RUN, Source, approved_path, command, local_kind};
use crate::startup::{Change, State, executable, identity, personal_app};
use std::{io::ErrorKind, path::Path};
use winreg::{RegKey, RegValue, enums::*, transaction::Transaction};

const BACKUPS: &str = r"Software\SentinelMaintenance\StartupV1";

#[cfg(not(feature = "store"))]
pub(super) fn backup_count(root: &RegKey) -> Option<usize> {
    match root.open_subkey_with_flags(BACKUPS, KEY_QUERY_VALUE) {
        Ok(key) => Some(key.query_info().ok()?.values as usize),
        Err(e) if e.kind() == ErrorKind::NotFound => Some(0),
        Err(_) => None,
    }
}
const ENABLED: [u8; 12] = [2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
const REFRESH: &str = "L’entrée ou sa sauvegarde a changé. Actualisez le démarrage.";
const INCOMPATIBLE: &str = "État de démarrage incompatible. Aucune modification.";

fn binary(key: &RegKey, name: &str) -> Result<Option<Vec<u8>>, String> {
    match key.get_raw_value(name) {
        Ok(v) if v.vtype == REG_BINARY => Ok(Some(v.bytes.into_owned())),
        Ok(_) => Err(INCOMPATIBLE.into()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(err(e)),
    }
}

fn read(root: &RegKey, path: &str, name: &str) -> Result<Option<Vec<u8>>, String> {
    match root.open_subkey_with_flags(path, KEY_QUERY_VALUE) {
        Ok(key) => binary(&key, name),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(err(e)),
    }
}

fn state_of(value: Option<&[u8]>) -> State {
    match value {
        None => State::Enabled,
        Some(v) if v == ENABLED => State::Enabled,
        Some([3, 0, 0, 0, _, _, _, _, _, _, _, _]) => State::Disabled,
        _ => State::Unknown,
    }
}

pub(super) fn status(root: &RegKey, source: Source, name: &str) -> State {
    let Some(path) = approved_path(source) else {
        return State::Unknown;
    };
    read(root, path, name).map_or(State::Unknown, |v| state_of(v.as_deref()))
}

fn fingerprint(name: &str, raw: &RegValue<'_>, publisher: &str) -> [u8; 32] {
    identity(&[name.as_bytes(), &raw.bytes, publisher.as_bytes()])
}

// V1 stores only the original approval (absent or strict 02), the exact
// 12 bytes Sentinel wrote and the Run fingerprint. It is not executable.
fn plan(
    name: &str,
    run: &[u8; 32],
    current: Option<&[u8]>,
    backup: Option<&[u8]>,
) -> Option<Change> {
    let restore = match (state_of(current), backup) {
        (State::Enabled, None) => false,
        (State::Disabled, Some(saved))
            if saved.len() == 46
                && saved[0] == 1
                && saved[1] <= 1
                && current == Some(&saved[2..14])
                && *run == saved[14..] =>
        {
            true
        }
        _ => return None,
    };
    Some(Change {
        name: name.into(),
        stamp: identity(&[run, current.unwrap_or_default(), backup.unwrap_or_default()]),
        restore,
    })
}

pub(super) fn offer(
    root: &RegKey,
    name: &str,
    raw: &RegValue<'_>,
    target: &str,
    publisher: &str,
) -> Option<Change> {
    if raw.vtype != REG_SZ
        || !personal_app(name, target, publisher)
        || executable(&command(raw)?)? != target
    {
        return None;
    }
    let current = read(root, approved_path(Source::Account)?, name).ok()?;
    let backup = read(root, BACKUPS, name).ok()?;
    plan(
        name,
        &fingerprint(name, raw, publisher),
        current.as_deref(),
        backup.as_deref(),
    )
}

fn write(key: &RegKey, name: &str, data: Option<&[u8]>) -> Result<(), String> {
    match data {
        Some(bytes) => key.set_raw_value(
            name,
            &RegValue {
                bytes: bytes.into(),
                vtype: REG_BINARY,
            },
        ),
        None => key.delete_value(name),
    }
    .map_err(err)?;
    if binary(key, name)?.as_deref() != data {
        return Err("Écriture non vérifiée. Transaction annulée.".into());
    }
    Ok(())
}

fn commit(root: &RegKey, change: &Change, publisher: &str) -> Result<(), String> {
    let tx = Transaction::new().map_err(err)?;
    let name = &change.name;
    let approval = approved_path(Source::Account).ok_or(INCOMPATIBLE)?;
    let raw = root
        .open_subkey_transacted_with_flags(RUN, &tx, KEY_QUERY_VALUE)
        .and_then(|k| k.get_raw_value(name))
        .map_err(err)?;
    let line = command(&raw).ok_or(REFRESH)?;
    let path = executable(&line).ok_or(REFRESH)?;
    if raw.vtype != REG_SZ || !personal_app(name, path, publisher) {
        return Err(INCOMPATIBLE.into());
    }
    let stamp = fingerprint(name, &raw, publisher);
    let access = KEY_QUERY_VALUE | KEY_SET_VALUE;
    let (meta, _) = root
        .create_subkey_transacted_with_flags(BACKUPS, &tx, access)
        .map_err(err)?;
    let (key, _) = root
        .create_subkey_transacted_with_flags(approval, &tx, access)
        .map_err(err)?;
    let current = binary(&key, name)?;
    let backup = binary(&meta, name)?;
    if plan(name, &stamp, current.as_deref(), backup.as_deref()).as_ref() != Some(change) {
        return Err(REFRESH.into());
    }
    let expected = if change.restore {
        let saved = backup.as_deref().ok_or(REFRESH)?;
        let original = (saved[1] == 1).then_some(ENABLED);
        write(&key, name, original.as_ref().map(|v| v.as_slice()))?;
        write(&meta, name, None)?;
        original
    } else {
        let now =
            time::OffsetDateTime::now_utc().unix_timestamp_nanos() / 100 + 116_444_736_000_000_000;
        let mut disabled = [0u8; 12];
        disabled[0] = 3;
        disabled[4..].copy_from_slice(&u64::try_from(now).map_err(err)?.to_le_bytes());
        let mut saved = vec![1, u8::from(current.is_some())];
        saved.extend_from_slice(&disabled);
        saved.extend_from_slice(&stamp);
        write(&meta, name, Some(&saved))?;
        write(&key, name, Some(&disabled))?;
        Some(disabled)
    };
    tx.commit().map_err(err)?;
    if read(root, approval, name)?.as_deref() != expected.as_ref().map(|v| v.as_slice())
        || (change.restore && read(root, BACKUPS, name)?.is_some())
    {
        return Err("État modifié par Windows après validation. Actualisez le démarrage.".into());
    }
    Ok(())
}

pub(super) fn apply(change: &Change) -> Result<(), String> {
    let root = RegKey::predef(HKEY_CURRENT_USER);
    let raw = root
        .open_subkey_with_flags(RUN, KEY_QUERY_VALUE)
        .and_then(|k| k.get_raw_value(&change.name))
        .map_err(err)?;
    let line = command(&raw).ok_or(REFRESH)?;
    let target = executable(&line).ok_or(REFRESH)?;
    if super::super::protection::active_files()
        .is_ok_and(|files| files.contains(&target.to_lowercase()))
    {
        return Err("Chemin signalé par Defender. Consultez Sécurité Windows.".into());
    }
    if local_kind(Path::new(target)) != Some(Local::File) {
        return Err(REFRESH.into());
    }
    let (_handle, publisher) = trust::signed_file(Path::new(target))?;
    if offer(&root, &change.name, &raw, target, &publisher).as_ref() != Some(change) {
        return Err(REFRESH.into());
    }
    commit(&root, change, &publisher)
}

#[test]
fn round_trip_is_atomic_and_refuses_foreign_state_in_private_fixture() {
    let user = RegKey::predef(HKEY_CURRENT_USER);
    let name = "Steam";
    let publisher = "Valve Corp.";
    let fixture = format!(
        r"Software\SentinelStartupTest-{:?}",
        ::windows::core::GUID::new().unwrap()
    );
    let (root, disposition) = user.create_subkey(&fixture).unwrap();
    assert_eq!(disposition, REG_CREATED_NEW_KEY);
    {
        let run = root.create_subkey(RUN).unwrap().0;
        let approval = approved_path(Source::Account).unwrap();
        let key = root.create_subkey(approval).unwrap().0;
        let path = r"C:\Sentinel Test\Steam.exe";
        let line = format!("\"{path}\" -silent");
        run.set_value(name, &line).unwrap();
        key.set_value("Unrelated", &42u32).unwrap();
        let raw = run.get_raw_value(name).unwrap();
        let next = || offer(&root, name, &raw, path, publisher);
        assert!(offer(&root, "SecurityHealth", &raw, path, publisher).is_none());
        assert!(offer(&root, name, &raw, path, "Not Valve").is_none());
        let stale = next().unwrap();
        for bad in [&[3u8; 12][..], &[6; 12], &[2, 0], &[0; 12]] {
            write(&key, name, Some(bad)).unwrap();
            assert!(next().is_none());
            assert!(commit(&root, &stale, publisher).is_err());
            assert_eq!(binary(&key, name).unwrap().as_deref(), Some(bad));
            assert_eq!(read(&root, BACKUPS, name).unwrap(), None);
        }
        for start in [None, Some(ENABLED)] {
            write(&key, name, start.as_ref().map(|s| s.as_slice())).unwrap();
            let disable = next().unwrap();
            assert!(!disable.restore);
            commit(&root, &disable, publisher).unwrap();
            let saved = read(&root, BACKUPS, name).unwrap().unwrap();
            assert_eq!(saved.len(), 46);
            assert_eq!(status(&root, Source::Account, name), State::Disabled);
            assert!(commit(&root, &disable, publisher).is_err());
            let restore = next().unwrap();
            assert!(restore.restore);
            run.set_value(name, &format!("{line} -changed")).unwrap();
            assert!(commit(&root, &restore, publisher).is_err());
            run.set_value(name, &line).unwrap();
            let original = binary(&key, name).unwrap().unwrap();
            write(&key, name, Some(&[3, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1])).unwrap();
            assert!(next().is_none());
            assert!(commit(&root, &restore, publisher).is_err());
            write(&key, name, Some(&original)).unwrap();
            let meta = root
                .open_subkey_with_flags(BACKUPS, KEY_QUERY_VALUE | KEY_SET_VALUE)
                .unwrap();
            write(&meta, name, Some(&[1; 46])).unwrap();
            assert!(commit(&root, &restore, publisher).is_err());
            write(&meta, name, Some(&saved)).unwrap();
            commit(&root, &restore, publisher).unwrap();
            assert_eq!(
                binary(&key, name).unwrap().as_deref(),
                start.as_ref().map(|s| s.as_slice())
            );
            assert_eq!(read(&root, BACKUPS, name).unwrap(), None);
            assert_eq!(run.get_value::<String, _>(name).unwrap(), line);
            assert_eq!(key.get_value::<u32, _>("Unrelated").unwrap(), 42);
            assert!(!next().unwrap().restore);
        }
    }
    drop(root);
    user.delete_subkey_all(&fixture).unwrap();
}
