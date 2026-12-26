//! One authenticated, local-only worker for the lifetime of the desktop.
//! No service, scheduled task, password, shell or writable request file.
use super::{elevated, err, system_dir};
use crate::model::{AdminTask, Progress, ResultSet};
use ::windows::{
    Win32::{
        Foundation::{
            ERROR_CANCELLED, ERROR_PIPE_CONNECTED, ERROR_PIPE_LISTENING, HANDLE, WAIT_TIMEOUT,
        },
        Security::{EqualSid, GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser},
        Storage::FileSystem::{
            FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX, SECURITY_ANONYMOUS,
            SECURITY_SQOS_PRESENT,
        },
        System::{Pipes::*, Threading::*},
        UI::{
            Shell::{
                IsUserAnAdmin, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS,
                SHELLEXECUTEINFOW, ShellExecuteExW,
            },
            WindowsAndMessaging::SW_SHOWNORMAL,
        },
    },
    core::{GUID, HSTRING, PCWSTR, PWSTR, w},
};
use serde::{Deserialize, Serialize};
use std::{
    env,
    fs::{File, OpenOptions},
    io::{BufReader, Read, Write},
    os::windows::{
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::PathBuf,
    sync::Mutex,
    time::{Duration, Instant},
};

#[derive(Serialize, Deserialize)]
enum Reply {
    Connected { same_account: bool },
    Step(String),
    Done(Box<ResultSet>),
    Rejected(String),
}

static SESSION: Mutex<Option<Session>> = Mutex::new(None);

struct Session {
    pipe: BufReader<File>,
    process: OwnedHandle,
    same_account: bool,
}

fn pipe_name(nonce: &str) -> String {
    format!(r"\\.\pipe\SentinelMaintenance5-{nonce}")
}

fn server(nonce: &str) -> Result<File, String> {
    let name = HSTRING::from(pipe_name(nonce));
    unsafe {
        let handle = CreateNamedPipeW(
            &name,
            PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_REJECT_REMOTE_CLIENTS | PIPE_NOWAIT,
            1,
            64,
            65536,
            0,
            None,
        );
        if handle.is_invalid() {
            return Err(err(std::io::Error::last_os_error()));
        }
        Ok(File::from_raw_handle(handle.0))
    }
}

fn launch(args: &str) -> Result<OwnedHandle, String> {
    let exe = HSTRING::from(env::current_exe().map_err(err)?.as_os_str());
    let params = HSTRING::from(args);
    let system = HSTRING::from(system_dir()?.as_os_str());
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(exe.as_ptr()),
        lpParameters: PCWSTR(params.as_ptr()),
        lpDirectory: PCWSTR(system.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe {
        ShellExecuteExW(&mut info).map_err(|e| {
            if e.code() == ERROR_CANCELLED.to_hresult() {
                "Demande administrateur annulée. Aucune opération lancée.".into()
            } else {
                format!("Élévation impossible · {e}")
            }
        })?;
        if info.hProcess.is_invalid() {
            return Err("Processus administrateur introuvable.".into());
        }
        Ok(OwnedHandle::from_raw_handle(info.hProcess.0))
    }
}

const READY: u8 = 1;

fn authenticate(mut file: &File, process: &OwnedHandle) -> Result<(), String> {
    let pipe = HANDLE(file.as_raw_handle());
    let child = HANDLE(process.as_raw_handle());
    let start = Instant::now();
    loop {
        match unsafe { ConnectNamedPipe(pipe, None) } {
            // In non-blocking mode success can mean "ready to listen".
            // Only ERROR_PIPE_CONNECTED confirms the client has connected.
            Ok(()) => (),
            Err(e) if e.code() == ERROR_PIPE_CONNECTED.to_hresult() => break,
            Err(e) if e.code() == ERROR_PIPE_LISTENING.to_hresult() => (),
            Err(e) => return Err(err(e)),
        }
        if unsafe { WaitForSingleObject(child, 50) } != WAIT_TIMEOUT
            || start.elapsed() > Duration::from_secs(30)
        {
            return Err("Processus administrateur indisponible. Vérifiez qu’aucune autre maintenance n’est active.".into());
        }
    }
    unsafe {
        let mut pid = 0;
        GetNamedPipeClientProcessId(pipe, &mut pid).map_err(err)?;
        if pid == 0 || GetProcessId(child) != pid {
            return Err("Réponse administrateur refusée.".into());
        }
        SetNamedPipeHandleState(pipe, Some(&PIPE_WAIT), None, None).map_err(err)?;
    }
    file.write_all(&[READY]).map_err(err)
}

const DISCONNECTED: &str = "Session administrateur inactive. Activez-la dans la barre latérale. Aucune opération n’est relancée automatiquement.";
const MAX_REPLY: usize = 2 * 1024 * 1024;

fn receive(pipe: &mut BufReader<File>, remaining: &mut usize) -> Result<Reply, String> {
    let line = crate::protocol::frame(pipe, *remaining)?
        .ok_or("Session interrompue. Vérifiez le dernier résultat avant de recommencer.")?;
    *remaining = remaining.saturating_sub(line.len() + 1);
    serde_json::from_str(&line).map_err(err)
}

impl Session {
    fn alive(&self) -> bool {
        unsafe { WaitForSingleObject(HANDLE(self.process.as_raw_handle()), 0) == WAIT_TIMEOUT }
    }

    fn request(&mut self, task: &AdminTask, progress: &Progress) -> Result<ResultSet, String> {
        let mut wire = crate::protocol::encode(task)?;
        wire.push('\n');
        self.pipe
            .get_mut()
            .write_all(wire.as_bytes())
            .map_err(err)?;
        let mut remaining = MAX_REPLY;
        loop {
            match receive(&mut self.pipe, &mut remaining)? {
                Reply::Step(s) => progress(s),
                Reply::Done(result) => return Ok(*result),
                Reply::Rejected(e) => return Ok(ResultSet::failure(task.title(), e)),
                Reply::Connected { .. } => return Err(DISCONNECTED.into()),
            }
        }
    }
}

pub(super) fn status() -> Option<bool> {
    if unsafe { IsUserAnAdmin().as_bool() } {
        return Some(true);
    }
    let guard = SESSION.lock().ok()?;
    guard.as_ref().filter(|s| s.alive()).map(|s| s.same_account)
}

// On an accepted upgrade, close the pipe before the GUI mutex is released.
// The worker runs from the very same executable that Setup must replace.
pub(super) fn disconnect_for_update() {
    if let Ok(mut guard) = SESSION.lock()
        && let Some(Session { pipe, process, .. }) = guard.take()
    {
        drop(pipe);
        unsafe {
            let _ = WaitForSingleObject(HANDLE(process.as_raw_handle()), 3000);
        }
    }
}

pub(super) fn connect(progress: &Progress) -> Result<(), String> {
    if crate::store::ENABLED {
        return Err(crate::store::READ_ONLY.into());
    }
    if status().is_some() {
        return Ok(());
    }
    let mut guard = SESSION.lock().map_err(|_| DISCONNECTED)?;
    if guard.as_ref().is_some_and(Session::alive) {
        return Ok(());
    }
    let nonce = format!("{:?}", GUID::new().map_err(err)?);
    let pipe = server(&nonce)?;
    let args = format!("--worker {} {}", std::process::id(), nonce);
    progress("Autorisation Windows pour cette session".into());
    let process = launch(&args)?;
    authenticate(&pipe, &process)?;
    let mut pipe = BufReader::new(pipe);
    let Reply::Connected { same_account } = receive(&mut pipe, &mut 1024)? else {
        return Err(DISCONNECTED.into());
    };
    *guard = Some(Session {
        pipe,
        process,
        same_account,
    });
    Ok(())
}

fn guarded(task: &AdminTask, progress: &Progress) -> Result<ResultSet, String> {
    task.validate()?;
    let _guard = super::lock(w!("Global\\SentinelMaintenance5-Operation"))?;
    Ok(elevated(task, progress))
}

pub(super) fn run(task: &AdminTask, progress: &Progress) -> Result<ResultSet, String> {
    if crate::store::ENABLED {
        return Err(crate::store::READ_ONLY.into());
    }
    task.validate()?;
    if unsafe { IsUserAnAdmin().as_bool() } {
        return guarded(task, progress);
    }
    let mut guard = SESSION.lock().map_err(|_| DISCONNECTED)?;
    let session = guard.as_mut().filter(|s| s.alive()).ok_or(DISCONNECTED)?;
    progress("Session administrateur · autorisation déjà accordée".into());
    let result = session.request(task, progress);
    if result.is_err() {
        // Never replay a command after losing its acknowledgement.
        *guard = None;
    }
    result
}
fn verify_server(file: &File, parent: u32) -> Result<OwnedHandle, String> {
    unsafe {
        let mut pid = 0;
        GetNamedPipeServerProcessId(HANDLE(file.as_raw_handle()), &mut pid).map_err(err)?;
        if pid != parent || pid == 0 {
            return Err("Session Sentinel non reconnue.".into());
        }
        let process = OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            false,
            pid,
        )
        .map_err(err)?;
        let owner = OwnedHandle::from_raw_handle(process.0);
        let mut path = vec![0u16; 32768];
        let mut len = path.len() as u32;
        QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut len,
        )
        .map_err(err)?;
        let parent_exe = PathBuf::from(String::from_utf16(&path[..len as usize]).map_err(err)?);
        if parent_exe != env::current_exe().map_err(err)? {
            return Err("Exécutable parent différent.".into());
        }
        Ok(owner)
    }
}

fn client(nonce: &str, pid: u32) -> Result<(File, OwnedHandle), String> {
    let mut pipe = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags((SECURITY_SQOS_PRESENT | SECURITY_ANONYMOUS).0)
        .open(pipe_name(nonce))
        .map_err(err)?;
    let parent = verify_server(&pipe, pid)?;
    let mut response = [0];
    pipe.read_exact(&mut response).map_err(err)?;
    if response != [READY] {
        return Err("Autorisation de session invalide.".into());
    }
    Ok((pipe, parent))
}

// Compare the user SIDs inside the worker. A credential prompt may select
// another administrator; never manage that account's applications by mistake.
pub(super) fn same_user(parent: &OwnedHandle) -> bool {
    fn token_user(process: HANDLE) -> Result<Box<[usize; 128]>, String> {
        // SAFETY: the aligned buffer holds TOKEN_USER and its inline SID;
        // it remains at a stable address until EqualSid returns.
        unsafe {
            let mut handle = HANDLE::default();
            OpenProcessToken(process, TOKEN_QUERY, &mut handle).map_err(err)?;
            let _token = OwnedHandle::from_raw_handle(handle.0);
            let mut data = Box::new([0usize; 128]);
            let mut len = 0;
            GetTokenInformation(
                handle,
                TokenUser,
                Some(data.as_mut_ptr().cast()),
                size_of_val(&*data) as u32,
                &mut len,
            )
            .map_err(err)?;
            if len < size_of::<TOKEN_USER>() as u32 {
                return Err("Compte non vérifiable.".into());
            }
            Ok(data)
        }
    }
    let (Ok(parent), Ok(user)) = (
        token_user(HANDLE(parent.as_raw_handle())),
        token_user(unsafe { GetCurrentProcess() }),
    ) else {
        return false;
    };
    unsafe {
        let a = &*parent.as_ptr().cast::<TOKEN_USER>();
        let b = &*user.as_ptr().cast::<TOKEN_USER>();
        EqualSid(a.User.Sid, b.User.Sid).is_ok()
    }
}

fn serve(
    pipe: File,
    parent: OwnedHandle,
    run: impl Fn(&AdminTask, &Progress) -> Result<ResultSet, String>,
) -> Result<(), String> {
    let same_account = same_user(&parent);
    let send = |reply: Reply| -> Result<(), String> {
        let mut bytes = serde_json::to_vec(&reply).map_err(err)?;
        bytes.push(b'\n');
        (&pipe).write_all(&bytes).map_err(err)
    };
    send(Reply::Connected { same_account })?;
    let mut input = BufReader::new(&pipe);
    while let Some(wire) = crate::protocol::frame(&mut input, crate::protocol::LIMIT)? {
        let task = crate::protocol::decode(&wire)?;
        if unsafe { WaitForSingleObject(HANDLE(parent.as_raw_handle()), 0) } != WAIT_TIMEOUT {
            break;
        }
        if matches!(task, AdminTask::Applications { .. } | AdminTask::Product(_)) && !same_account {
            send(Reply::Rejected(
                "Cette opération nécessite une session administrateur du même compte.".into(),
            ))?;
            continue;
        }
        match run(&task, &|step| {
            let _ = send(Reply::Step(step));
        }) {
            Ok(result) => send(Reply::Done(Box::new(result)))?,
            Err(e) => send(Reply::Rejected(e))?,
        }
    }
    Ok(())
}

pub(super) fn worker(args: &[String]) -> Result<(), String> {
    if !unsafe { IsUserAnAdmin().as_bool() } {
        return Err("Élévation requise.".into());
    }
    let [flag, pid, nonce] = args else {
        return Err("Requête incomplète.".into());
    };
    if flag != "--worker" || GUID::try_from(nonce.as_str()).is_err() {
        return Err("Session invalide.".into());
    }
    let (pipe, parent) = client(nonce, pid.parse().map_err(err)?)?;
    serve(pipe, parent, guarded)
}
#[test]
fn local_worker_handshake_requires_liveness_and_identity() {
    let nonce = format!("{:?}", GUID::new().unwrap());
    let mut pipe = server(&nonce).unwrap();
    assert!(server(&nonce).is_err());
    let pid = std::process::id();
    let process = unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            false,
            pid,
        )
    }
    .unwrap();
    let process = unsafe { OwnedHandle::from_raw_handle(process.0) };
    let peer = std::thread::spawn(move || {
        let (mut client, _) = client(&nonce, pid).unwrap();
        assert!(verify_server(&client, 0).is_err());
        client.write_all(b"OK").unwrap();
    });
    authenticate(&pipe, &process).unwrap();
    let mut reply = [0; 2];
    pipe.read_exact(&mut reply).unwrap();
    assert_eq!(&reply, b"OK");
    peer.join().unwrap();
}

#[test]
fn one_local_session_runs_several_fake_jobs_and_closes_with_the_desktop() {
    let nonce = format!("{:?}", GUID::new().unwrap());
    let pipe = server(&nonce).unwrap();
    let pid = std::process::id();
    let process = unsafe {
        let handle = OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            false,
            pid,
        )
        .unwrap();
        OwnedHandle::from_raw_handle(handle.0)
    };
    let peer = std::thread::spawn(move || {
        let (client, parent) = client(&nonce, pid).unwrap();
        let calls = std::cell::Cell::new(0);
        let result = serve(client, parent, |task, step| {
            calls.set(calls.get() + 1);
            step(task.title().to_string());
            if calls.get() == 2 {
                return Err("Simulation indisponible".into());
            }
            Ok(ResultSet::default())
        });
        assert_eq!(calls.get(), 5);
        result
    });
    authenticate(&pipe, &process).unwrap();
    let mut pipe = BufReader::new(pipe);
    assert!(matches!(
        receive(&mut pipe, &mut 1024).unwrap(),
        Reply::Connected { same_account: true }
    ));
    let mut session = Session {
        pipe,
        process,
        same_account: true,
    };
    for (i, task) in [
        AdminTask::Diagnostics,
        AdminTask::Signatures,
        AdminTask::Antivirus(crate::model::Scan::Quick),
        AdminTask::Product(crate::apps::Request {
            action: crate::apps::Action::Repair,
            code: "{CBA392DE-9593-4E3A-911F-7C585E5358FC}".into(),
            fingerprint: [1; 32],
        }),
        AdminTask::Product(crate::apps::Request {
            action: crate::apps::Action::Remove,
            code: "{CBA392DE-9593-4E3A-911F-7C585E5358FC}".into(),
            fingerprint: [1; 32],
        }),
    ]
    .iter()
    .enumerate()
    {
        let out = session
            .request(task, &|message| assert_eq!(message, task.title()))
            .unwrap();
        assert_eq!(out.findings.is_empty(), i != 1);
    }
    drop(session);
    peer.join().unwrap().unwrap();
}
