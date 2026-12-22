//! Hand the installed application back to the interactive desktop. The
//! installer may be running under entirely different UAC credentials.
use super::{Apartment, err, known_folder};
use ::windows::{
    Win32::{
        System::{
            Com::{
                CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, IDispatch,
                IServiceProvider,
            },
            Variant::VARIANT,
        },
        UI::Shell::{
            CSIDL_DESKTOP, FOLDERID_ProgramFiles, IShellBrowser, IShellDispatch2,
            IShellFolderViewDual, IShellWindows, SID_STopLevelBrowser, SVGIO_BACKGROUND,
            SWC_DESKTOP, SWFO_NEEDDISPATCH, ShellWindows,
        },
    },
    core::{BSTR, Interface},
};
use std::path::Path;

fn installed(app: &Path, programs: &Path) -> bool {
    let expected = programs.join("Sentinel Maintenance").join("Sentinel.exe");
    app.as_os_str().eq_ignore_ascii_case(expected.as_os_str())
}

pub(crate) fn relaunch() -> Result<(), String> {
    let _com = Apartment::new(COINIT_APARTMENTTHREADED)?;
    let exe = std::env::current_exe().map_err(err)?;
    if !installed(&exe, &known_folder(&FOLDERID_ProgramFiles)?) {
        return Err("Sentinel n’est pas dans son dossier d’installation.".into());
    }
    crate::cleanup::safe_directory(exe.parent().ok_or("Dossier d’installation absent.")?)
        .map_err(err)?;
    if crate::cleanup::is_link(&std::fs::symlink_metadata(&exe).map_err(err)?) {
        return Err("Exécutable redirigé.".into());
    }
    let file = exe.to_str().ok_or("Chemin de Sentinel invalide.")?;
    let dir = exe
        .parent()
        .and_then(Path::to_str)
        .ok_or("Dossier de Sentinel invalide.")?;
    desktop_launch(file, dir).map_err(err)
}

fn desktop_launch(file: &str, dir: &str) -> ::windows::core::Result<()> {
    // SAFETY: STA initialized above. Query the actual desktop view, not a
    // newly created Shell.Application object running as the installer.
    unsafe {
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)?;
        let mut hwnd = 0;
        let desktop = windows.FindWindowSW(
            &VARIANT::from(CSIDL_DESKTOP as i32),
            &VARIANT::default(),
            SWC_DESKTOP,
            &mut hwnd,
            SWFO_NEEDDISPATCH,
        )?;
        let browser: IShellBrowser = desktop
            .cast::<IServiceProvider>()?
            .QueryService(&SID_STopLevelBrowser)?;
        let background: IDispatch = browser
            .QueryActiveShellView()?
            .GetItemObject(SVGIO_BACKGROUND)?;
        let explorer: IShellDispatch2 = background
            .cast::<IShellFolderViewDual>()?
            .Application()?
            .cast()?;
        explorer.ShellExecute(
            &BSTR::from(file),
            &VARIANT::from(""),
            &VARIANT::from(dir),
            &VARIANT::from("open"),
            &VARIANT::from(1i32),
        )
    }
}

#[test]
fn setup_only_opens_the_installed_desktop() {
    let base = Path::new(r"C:\Program Files");
    assert!(installed(
        Path::new(r"C:\Program Files\Sentinel Maintenance\Sentinel.exe"),
        base
    ));
    assert!(installed(
        Path::new(r"C:\PROGRAM FILES\Sentinel Maintenance\Sentinel.exe"),
        base
    ));
    for path in [
        r"C:\Temp\Sentinel.exe",
        r"C:\Program Files\Sentinel Maintenance\Other.exe",
        r"C:\Program Files\Sentinel Maintenance\..\Sentinel.exe",
        r"\\server\Sentinel Maintenance\Sentinel.exe",
    ] {
        assert!(!installed(Path::new(path), base));
    }
}
