//! Single-use UAC worker. No shell, localhost listener or writable request file.
//! A local first-instance pipe carries a one-byte handshake, progress and results.
//! Both ends check the PID and executable before any operation runs.
use super::{elevated, err, system_dir};
use crate::model::{AdminTask, Progress, ResultSet};
use ::windows::{
    Win32::{
        Foundation::{
            ERROR_CANCELLED, ERROR_PIPE_CONNECTED, ERROR_PIPE_LISTENING, HANDLE, WAIT_TIMEOUT,
        },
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
    io::{BufRead, BufReader, Read, Write},
    os::windows::{
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::PathBuf,
    time::{Duration, Instant},
};

#[derive(Serialize, Deserialize)]
enum Reply {
    Step(String),
    Done(Box<ResultSet>),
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

pub(super) fn run(task: &AdminTask, progress: &Progress) -> Result<ResultSet, String> {
    task.validate()?;
    if unsafe { IsUserAnAdmin().as_bool() } {
        let _guard = super::lock(w!("Global\\SentinelMaintenance5-Operation"))?;
        return Ok(elevated(task, progress));
    }
    let nonce = format!("{:?}", GUID::new().map_err(err)?);
    let pipe = server(&nonce)?;
    let args = format!(
        "--worker {} {} {}",
        std::process::id(),
        nonce,
        super::super::protocol::encode(task)?
    );
    progress("Autorisation Windows en attente".into());
    let child = launch(&args)?;
    authenticate(&pipe, &child)?;
    let mut stream = BufReader::new(pipe.take(2 * 1024 * 1024));
    let mut buf = String::new();
    while stream.read_line(&mut buf).map_err(err)? != 0 {
        match serde_json::from_str::<Reply>(&buf).map_err(err)? {
            Reply::Step(s) => progress(s),
            Reply::Done(result) => return Ok(*result),
        }
        buf.clear();
    }
    Err("Résultat non reçu. Vérifiez l’état de Windows avant de recommencer.".into())
}

fn verify_server(file: &File, parent: u32) -> Result<OwnedHandle, String> {
    unsafe {
        let mut pid = 0;
        GetNamedPipeServerProcessId(HANDLE(file.as_raw_handle()), &mut pid).map_err(err)?;
        if pid != parent || pid == 0 {
            return Err("Session Sentinel non reconnue.".into());
        }
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).map_err(err)?;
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

pub(super) fn worker(args: &[String]) -> Result<(), String> {
    if !unsafe { IsUserAnAdmin().as_bool() } {
        return Err("Élévation requise.".into());
    }
    let [flag, pid, nonce, request] = args else {
        return Err("Requête incomplète.".into());
    };
    if flag != "--worker" || GUID::try_from(nonce.as_str()).is_err() {
        return Err("Session invalide.".into());
    }
    let task = crate::protocol::decode(request)?;
    let (pipe, _parent) = client(nonce, pid.parse().map_err(err)?)?;
    let send = |reply: Reply| -> Result<(), String> {
        let mut bytes = serde_json::to_vec(&reply).map_err(err)?;
        bytes.push(b'\n');
        (&pipe).write_all(&bytes).map_err(err)
    };
    send(Reply::Step("Autorisation administrateur accordée".into()))?;
    let result = elevated(&task, &|step| {
        let _ = send(Reply::Step(step));
    });
    send(Reply::Done(Box::new(result)))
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
