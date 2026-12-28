//! The optional notification icon lives on its own Win32 message thread.
//! Its only outputs are UI navigation, normal close requests, and status.
//! No commands, paths or pointers are accepted from window messages.
use crate::watch::{Event, Shortcut};
use ::windows::{
    Win32::{
        Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::{PCWSTR, w},
};
use iced::futures::channel::mpsc::{self, UnboundedReceiver, UnboundedSender};
use std::{
    cell::{Cell, OnceCell},
    sync::{
        Arc,
        atomic::{AtomicIsize, Ordering},
        mpsc::{Receiver, SyncSender, sync_channel},
    },
};

const CALLBACK: u32 = WM_APP + 21;
const WAKE: u32 = WM_APP + 22;
const KEY_SELECT: u32 = NIN_SELECT | 1;
const ID: u32 = 1;
type Tip = (String, Shortcut);

pub(crate) struct Icon {
    address: Arc<AtomicIsize>,
    sender: Option<SyncSender<Tip>>,
}

impl Icon {
    fn wake(&self) {
        let address = self.address.load(Ordering::Acquire);
        if address != 0 {
            // SAFETY: PostMessage validates the handle; no references or data
            // pointers are passed. The receiving thread owns the command queue.
            unsafe {
                let _ = PostMessageW(Some(HWND(address as _)), WAKE, WPARAM(0), LPARAM(0));
            }
        }
    }

    pub(crate) fn notify(&self, body: String, action: Shortcut) {
        if let Some(tx) = &self.sender
            && tx.try_send((body, action)).is_ok()
        {
            self.wake();
        }
    }
}

impl Drop for Icon {
    fn drop(&mut self) {
        self.sender.take();
        self.wake();
    }
}

struct Context {
    generation: u64,
    events: UnboundedSender<Event>,
    tips: Receiver<Tip>,
    click: Cell<Shortcut>,
    restart: u32,
    icon: HICON,
}

thread_local! {
    static CONTEXT: OnceCell<Context> = const { OnceCell::new() };
}

fn data(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: ID,
        ..Default::default()
    }
}

fn write_text(out: &mut [u16], value: &str) {
    for (dest, ch) in out.iter_mut().zip(value.encode_utf16()) {
        *dest = ch;
    }
    if let Some(last) = out.last_mut() {
        *last = 0;
    }
}

impl Context {
    fn install(&self, hwnd: HWND) {
        let mut item = data(hwnd);
        item.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
        item.uCallbackMessage = CALLBACK;
        item.hIcon = self.icon;
        write_text(&mut item.szTip, "Sentinel · Clic droit pour les raccourcis");
        item.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        // SAFETY: this window and its shared icon both live for the loop.
        let ready = unsafe {
            (Shell_NotifyIconW(NIM_ADD, &item).as_bool()
                || Shell_NotifyIconW(NIM_MODIFY, &item).as_bool())
                && Shell_NotifyIconW(NIM_SETVERSION, &item).as_bool()
        };
        if !ready {
            unsafe {
                let _ = Shell_NotifyIconW(NIM_DELETE, &item);
            }
        }
        let _ = self
            .events
            .unbounded_send(Event::TrayStatus(self.generation, ready));
    }

    fn drain(&self, hwnd: HWND) {
        loop {
            match self.tips.try_recv() {
                Ok((body, target)) => {
                    let mut item = data(hwnd);
                    item.uFlags = NIF_INFO;
                    item.dwInfoFlags = NIIF_INFO | NIIF_NOSOUND | NIIF_RESPECT_QUIET_TIME;
                    write_text(&mut item.szInfoTitle, "Sentinel");
                    write_text(&mut item.szInfo, &body);
                    self.click.set(target);
                    unsafe {
                        let _ = Shell_NotifyIconW(NIM_MODIFY, &item);
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    unsafe {
                        PostQuitMessage(0);
                    }
                    break;
                }
            }
        }
    }

    fn selected(&self, hwnd: HWND, packed: u32) {
        if packed >> 16 != ID {
            return;
        }
        let action = match packed & 0xffff {
            NIN_SELECT | KEY_SELECT => Shortcut::Open,
            NIN_BALLOONUSERCLICK => self.click.get(),
            WM_CONTEXTMENU => match menu(hwnd) {
                Some(action) => action,
                None => return,
            },
            _ => return,
        };
        let _ = self
            .events
            .unbounded_send(Event::Shortcut(self.generation, action));
    }
}

fn menu(hwnd: HWND) -> Option<Shortcut> {
    let choices = [
        (w!("Ouvrir Sentinel"), Shortcut::Open),
        (w!("Moniteur"), Shortcut::Monitor),
        (w!("Stockage"), Shortcut::Storage),
        (w!("Mises à jour"), Shortcut::Updates),
        (w!("Quitter Sentinel"), Shortcut::Quit),
    ];
    // SAFETY: strings are static. A menu is local to this invocation and
    // destroyed even if it is dismissed without choosing a command.
    unsafe {
        let mut point = POINT::default();
        GetCursorPos(&mut point).ok()?;
        let menu = CreatePopupMenu().ok()?;
        for (i, (name, action)) in choices.iter().enumerate() {
            if *action == Shortcut::Quit {
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            }
            let _ = AppendMenuW(menu, MF_STRING, i + 1, *name);
        }
        let _ = SetForegroundWindow(hwnd);
        let id = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
            point.x,
            point.y,
            None,
            hwnd,
            None,
        )
        .0;
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        choices.get((id as usize).checked_sub(1)?).map(|p| p.1)
    }
}

unsafe extern "system" fn dispatch(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // The modal menu may reenter this function. Do not retain exclusive
    // references across calls to the shell.
    CONTEXT.with(|cell| {
        if let Some(ctx) = cell.get() {
            match message {
                CALLBACK => ctx.selected(hwnd, l.0 as u32),
                WAKE => ctx.drain(hwnd),
                WM_CLOSE => return LRESULT(0),
                id if id == ctx.restart && id != 0 => ctx.install(hwnd),
                _ => return unsafe { DefWindowProcW(hwnd, message, w, l) },
            }
            return LRESULT(0);
        }
        unsafe { DefWindowProcW(hwnd, message, w, l) }
    })
}

pub(crate) fn start(generation: u64) -> std::io::Result<(Icon, UnboundedReceiver<Event>)> {
    let (events, stream) = mpsc::unbounded();
    let (sender, tips) = sync_channel(4);
    let address = Arc::new(AtomicIsize::new(0));
    let icon = Icon {
        address: address.clone(),
        sender: Some(sender),
    };
    std::thread::Builder::new()
        .name("sentinel-tray".into())
        .spawn(move || {
            if run(generation, &address, &events, tips).is_err() {
                let _ = events.unbounded_send(Event::TrayStatus(generation, false));
            }
        })?;
    Ok((icon, stream))
}

fn run(
    generation: u64,
    address: &AtomicIsize,
    events: &UnboundedSender<Event>,
    tips: Receiver<Tip>,
) -> ::windows::core::Result<()> {
    // SAFETY: the hidden top-level window receives TaskbarCreated broadcasts.
    // Its procedure, resources and all Win32 calls stay on this owning thread.
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let icon = LoadIconW(Some(instance), PCWSTR(1_usize as _))
            .or_else(|_| LoadIconW(None, IDI_APPLICATION))?;
        let restart = RegisterWindowMessageW(w!("TaskbarCreated"));
        let class = ::windows::core::HSTRING::from(format!("Sentinel.Tray.{generation}"));
        let cls = WNDCLASSW {
            hInstance: instance,
            lpfnWndProc: Some(dispatch),
            lpszClassName: PCWSTR(class.as_ptr()),
            ..Default::default()
        };
        if RegisterClassW(&cls) == 0 {
            return Err(::windows::core::Error::from_thread());
        }
        let result = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            &class,
            w!(""),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        );
        if let Ok(hwnd) = &result {
            let hwnd = *hwnd;
            CONTEXT.with(|cell| {
                let ctx = cell.get_or_init(|| Context {
                    generation,
                    events: events.clone(),
                    tips,
                    click: Cell::new(Shortcut::Open),
                    restart,
                    icon,
                });
                address.store(hwnd.0 as isize, Ordering::Release);
                ctx.install(hwnd);
                // Covers a preference toggle before the HWND was available.
                ctx.drain(hwnd);
            });
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            address.store(0, Ordering::Release);
            let _ = Shell_NotifyIconW(NIM_DELETE, &data(hwnd));
            let _ = DestroyWindow(hwnd);
        }
        let _ = UnregisterClassW(&class, Some(instance));
        result.map(|_| ())
    }
}

#[cfg(test)]
#[test]
#[ignore = "temporary icon and hidden window on a disposable Windows VM"]
fn live_icon() {
    use std::time::{Duration, Instant};
    fn wait<T>(mut f: impl FnMut() -> Option<T>) -> T {
        let start = Instant::now();
        loop {
            if let Some(value) = f() {
                return value;
            }
            assert!(
                start.elapsed() < Duration::from_secs(8),
                "tray worker timeout"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    let (guard, mut stream) = start(40).unwrap();
    let Event::TrayStatus(40, registered) = wait(|| stream.try_recv().ok()) else {
        panic!("no status");
    };
    println!("Notification icon accepted by shell: {registered}");
    let address = guard.address.clone();
    let hwnd = HWND(address.load(Ordering::Acquire) as _);
    assert!(!hwnd.0.is_null());
    // Send only to this fixture's own hidden window. No system-wide action.
    unsafe {
        let restart = RegisterWindowMessageW(w!("TaskbarCreated"));
        assert_ne!(restart, 0);
        PostMessageW(Some(hwnd), restart, WPARAM(0), LPARAM(0)).unwrap();
    }
    assert!(matches!(
        wait(|| stream.try_recv().ok()),
        Event::TrayStatus(40, _)
    ));
    for event in [NIN_SELECT, KEY_SELECT] {
        let packed = ((ID << 16) | event) as isize;
        unsafe {
            PostMessageW(Some(hwnd), CALLBACK, WPARAM(0), LPARAM(packed)).unwrap();
        }
        assert!(matches!(
            wait(|| stream.try_recv().ok()),
            Event::Shortcut(40, Shortcut::Open)
        ));
    }
    drop(guard);
    wait(|| (address.load(Ordering::Acquire) == 0).then_some(()));
    wait(|| unsafe { (!IsWindow(Some(hwnd)).as_bool()).then_some(()) });
    // Drop before CreateWindowEx must not leak the worker either.
    let (guard, mut stream) = start(41).unwrap();
    drop(guard);
    wait(|| {
        stream
            .try_recv()
            .is_err_and(|e| e.is_closed())
            .then_some(())
    });
}
