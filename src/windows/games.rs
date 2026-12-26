//! User-invoked selection of visible desktop applications. No window titles,
//! command lines or full paths are retained. Observation uses one process handle.
use super::{elevation, optimization::WindowsProfile};
use crate::{
    model::{Level, Progress, ResultSet},
    profiles::{
        Backend,
        session::{self, Game, Request},
    },
};
use ::windows::{
    Win32::{
        Foundation::{FILETIME, HANDLE, HWND, LPARAM, WAIT_OBJECT_0, WAIT_TIMEOUT},
        System::Threading::{
            GetProcessTimes, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            PROCESS_SYNCHRONIZE, QueryFullProcessImageNameW, WaitForSingleObject,
        },
        UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, IsWindowVisible},
    },
    core::{BOOL, PWSTR},
};
use std::{
    collections::BTreeSet,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::Path,
};

fn visible() -> Result<BTreeSet<u32>, String> {
    unsafe extern "system" fn collect(window: HWND, context: LPARAM) -> BOOL {
        // SAFETY: EnumWindows runs the callback synchronously and the caller owns the set.
        unsafe {
            let ids = &mut *(context.0 as *mut BTreeSet<u32>);
            let mut pid = 0;
            if IsWindowVisible(window).as_bool()
                && GetWindowThreadProcessId(window, Some(&mut pid)) != 0
                && pid != 0
                && pid != std::process::id()
            {
                ids.insert(pid);
            }
        }
        BOOL(1)
    }
    let mut ids = BTreeSet::new();
    unsafe { EnumWindows(Some(collect), LPARAM((&raw mut ids) as isize)) }
        .map_err(|_| "Impossible d’énumérer les fenêtres du bureau.")?;
    Ok(ids)
}

fn alive(handle: &OwnedHandle, wait: u32) -> Result<bool, String> {
    // SAFETY: the owner keeps the synchronized handle valid throughout this call.
    match unsafe { WaitForSingleObject(HANDLE(handle.as_raw_handle()), wait) } {
        WAIT_TIMEOUT => Ok(true),
        WAIT_OBJECT_0 => Ok(false),
        _ => Err("Suivi de la session interrompu.".into()),
    }
}

fn identify(pid: u32) -> Option<(Game, OwnedHandle)> {
    // This handle grants neither process writes, termination nor memory access.
    let handle = unsafe {
        let handle = OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            false,
            pid,
        )
        .ok()?;
        OwnedHandle::from_raw_handle(handle.0)
    };
    if !elevation::same_user(&handle) {
        return None;
    }
    let raw = HANDLE(handle.as_raw_handle());
    let [mut start, mut end, mut kernel, mut user] = [FILETIME::default(); 4];
    let mut buffer = vec![0u16; 32768];
    let mut len = buffer.len() as u32;
    // SAFETY: writable, initialized FILETIMEs and UTF-16 buffer, successful
    // calls provide a character count excluding the terminator.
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
    let path = String::from_utf16(buffer.get(..len as usize)?).ok()?;
    let image = Path::new(&path);
    let name = image.file_name()?.to_str()?;
    let created = (u64::from(start.dwHighDateTime) << 32) | u64::from(start.dwLowDateTime);
    if created == 0
        || !image.extension()?.eq_ignore_ascii_case("exe")
        || !crate::apps::safe_text(name)
        || !alive(&handle, 0).ok()?
    {
        return None;
    }
    Some((
        Game {
            pid,
            name: name.into(),
            created,
        },
        handle,
    ))
}

pub(super) fn list() -> Result<Vec<Game>, String> {
    let mut result = visible()?
        .into_iter()
        .filter_map(|pid| identify(pid).map(|p| p.0))
        .collect::<Vec<_>>();
    result.sort_by_cached_key(|g| g.name.to_lowercase());
    Ok(result)
}

fn watch(game: &Game) -> Result<OwnedHandle, String> {
    if visible()?.contains(&game.pid)
        && let Some(handle) = same_instance(game)
    {
        return Ok(handle);
    }
    Err("La fenêtre choisie n’est plus disponible. Actualisez la liste.".into())
}

fn same_instance(game: &Game) -> Option<OwnedHandle> {
    let (found, handle) = identify(game.pid)?;
    (&found == game).then_some(handle)
}

#[test]
fn bind_only_to_the_chosen_instance_without_touching_its_settings() {
    let pid = std::process::id();
    let (mut me, running) = identify(pid).expect("current test executable");
    assert!(alive(&running, 0).unwrap());
    assert!(same_instance(&me).is_some());
    me.created = me.created.wrapping_add(1);
    assert!(same_instance(&me).is_none());
    assert!(!visible().unwrap().contains(&pid));
}

pub(super) fn play(request: &Request, progress: &Progress, out: &mut ResultSet) {
    let mut backend = WindowsProfile;
    match watch(&request.game)
        .and_then(|handle| session::run(&mut backend, request, |ms| alive(&handle, ms), progress))
    {
        Ok((env, warning)) => {
            out.environment = Some(env);
            if warning {
                out.push(Level::Warning, "Session restaurée avec réserve", "Le suivi a été interrompu ou un réglage externe a été conservé. Vérifiez le résultat.");
            } else {
                out.push(
                    Level::Ok,
                    "Session terminée",
                    "Les réglages du compte ont été restaurés et vérifiés.",
                );
            }
        }
        Err(msg) => {
            out.environment = backend.inspect().ok();
            out.error("Session non terminée normalement", msg);
        }
    }
}
