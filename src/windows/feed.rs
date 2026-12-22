//! Per-account cache, refreshed independently from application updates.
//! Privileged operations never trust this cache, nor any URL from the UI.
use super::{http, local};
use crate::distribution::{self, Index, PERIOD};
use std::sync::{Arc, Mutex};
use time::OffsetDateTime;

#[derive(Default)]
struct State {
    current: Option<Arc<Index>>,
    accessed: i64,
    floor: i64,
    problem: Option<String>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn now() -> i64 {
    OffsetDateTime::now_utc().unix_timestamp()
}

fn fetch() -> Result<Vec<u8>, String> {
    let mut buffer = Vec::new();
    http::get(
        distribution::HOST,
        distribution::PATH,
        distribution::LIMIT,
        &mut buffer,
        |_| {},
    )?;
    Ok(buffer)
}

fn cached_path() -> Option<std::path::PathBuf> {
    if unsafe { windows::Win32::UI::Shell::IsUserAnAdmin().as_bool() } {
        return None;
    }
    let dir = local().ok()?.join("SentinelMaintenance");
    crate::cleanup::safe_directory(&dir).ok()?;
    Some(dir.join("catalogue-v1.signed"))
}

fn current(state: &State, time: i64) -> Option<Arc<Index>> {
    state
        .current
        .as_ref()
        .filter(|v| v.expires > time && v.issued <= time + 300)
        .cloned()
}

fn refresh(force: bool) -> Result<(Option<Arc<Index>>, String), String> {
    // Called only on background threads. One request covers concurrent scans.
    let mut cell = STATE.lock().map_err(|_| "Cache occupé.")?;
    let time = now();
    let path = cached_path();
    let state = cell.get_or_insert_with(|| {
        let cached = path
            .as_deref()
            .and_then(|p| distribution::read(p).ok())
            .and_then(|bytes| Index::parse(&bytes, time).ok())
            .map(Arc::new);
        let floor = cached.as_ref().map_or(0, |v| v.issued);
        State {
            current: cached,
            floor,
            ..Default::default()
        }
    });
    let interval = if state.problem.is_some() { 900 } else { PERIOD };
    let due = state.accessed == 0 || state.accessed > time || time - state.accessed >= interval;
    if due || (force && time - state.accessed >= 30) {
        state.accessed = time;
        state.problem = fetch()
            .and_then(|bytes| {
                let next = Index::parse(&bytes, now())?;
                if next.issued < state.floor {
                    return Err("Révision antérieure refusée.".into());
                }
                state.floor = next.issued;
                state.current = Some(Arc::new(next));
                if let Some(path) = &path {
                    distribution::store(path, &bytes).map_err(|_| "Cache non enregistré.")?;
                }
                Ok(())
            })
            .err();
    }
    let value = current(state, now());
    let mut label = match &value {
        Some(i) => {
            let date = OffsetDateTime::from_unix_timestamp(i.issued).map_err(super::err)?;
            format!(
                "Catalogue signé · {} UTC · {} fiches d’applications · {} pilotes",
                crate::dates::timestamp(date),
                i.apps.len(),
                i.drivers.len()
            )
        }
        None => {
            "Catalogue de secours · index local de pilotes, WinGet et Windows Update".to_owned()
        }
    };
    if let Some(error) = &state.problem {
        label.push_str(&format!(" · {error}"));
    }
    Ok((value, label))
}

pub(super) fn status(force: bool) -> String {
    refresh(force).map(|(_, label)| label).unwrap_or_else(|e| e)
}

pub(super) fn snapshot() -> Option<Arc<Index>> {
    refresh(false).ok()?.0
}

// In a separate elevated process fetch the public data independently. In
// particular never read an account's writable LocalAppData as administrator.
pub(super) fn authoritative() -> Result<Index, String> {
    let verified = Index::parse(&fetch()?, now())?;
    let mut state = STATE.lock().map_err(|_| "Cache occupé.")?;
    let item = state.get_or_insert_with(Default::default);
    if verified.issued < item.floor {
        return Err("Ancienne révision refusée.".into());
    }
    item.floor = verified.issued;
    item.current = Some(Arc::new(verified.clone()));
    item.accessed = now();
    Ok(verified)
}
