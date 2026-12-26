//! Single local file only. No shell command, elevation, overwrite, cross-volume
//! copy or permanent-delete path. Pin directory handles for the whole operation.
use super::*;
use crate::{storage::Plan, windows::known_folder};
use ::windows::Win32::{
    Foundation::E_ABORT,
    UI::Shell::{
        FOF_ALLOWUNDO, FOF_NO_CONNECTED_ELEMENTS, FOF_NO_UI, FOF_NORECURSION, FOFX_EARLYFAILURE,
        FOFX_RECYCLEONDELETE, FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads,
        FOLDERID_Music, FOLDERID_Pictures, FOLDERID_Videos, FileOperation, IFileOperation,
        IFileOperationProgressSink, IFileOperationProgressSink_Impl, IShellItem,
        SHCreateItemFromParsingName, SHQUERYRBINFO, SHQueryRecycleBinW,
        TSF_DELETE_RECYCLE_IF_POSSIBLE,
    },
};
use std::{
    ffi::OsString,
    fs,
    mem::offset_of,
    os::windows::ffi::{OsStrExt, OsStringExt},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use windows_core::{HRESULT, PCWSTR, Ref, implement};

pub(crate) fn personal() -> Vec<PathBuf> {
    [
        FOLDERID_Desktop,
        FOLDERID_Documents,
        FOLDERID_Downloads,
        FOLDERID_Pictures,
        FOLDERID_Music,
        FOLDERID_Videos,
    ]
    .iter()
    .filter_map(|id| known_folder(id).ok())
    .filter(|path| {
        local(path)
            && !path.components().any(|c| {
                let Component::Normal(name) = c else {
                    return false;
                };
                let name = name.to_string_lossy().to_lowercase();
                name.starts_with("onedrive")
                    || name.starts_with('$')
                    || matches!(
                        name.as_str(),
                        "appdata"
                            | "windows"
                            | "programdata"
                            | "program files"
                            | "program files (x86)"
                            | "windowsapps"
                            | "dropbox"
                            | "google drive"
                            | "icloud drive"
                            | "iclouddrive"
                            | "saved games"
                            | "my games"
                            | "steamapps"
                    )
            })
    })
    .collect()
}

pub(crate) fn writable(path: &Path, meta: &Metadata) -> bool {
    if !local(path)
        || meta.file_attributes()
            & (FILE_ATTRIBUTE_HIDDEN
                | FILE_ATTRIBUTE_SYSTEM
                | FILE_ATTRIBUTE_READONLY
                | FILE_ATTRIBUTE_REPARSE_POINT
                | FILE_ATTRIBUTE_ENCRYPTED)
                .0
            != 0
    {
        return false;
    }
    let Some(root) = path.ancestors().last() else {
        return false;
    };
    (unsafe { GetDriveTypeW(&HSTRING::from(root.as_os_str())) }) == 3
}

fn verify_name(file: &File, expected: &Path) -> Result<(), String> {
    let mut buffer = vec![0u16; 32768];
    let len = unsafe {
        GetFinalPathNameByHandleW(
            HANDLE(file.as_raw_handle()),
            &mut buffer,
            FILE_NAME_NORMALIZED,
        )
    } as usize;
    let actual = buffer
        .get(..len)
        .and_then(|b| b.strip_prefix(&[92, 92, 63, 92]))
        .map(OsString::from_wide);
    if !actual.is_some_and(|s| Path::new(&s) == expected) {
        return Err("Le chemin physique a changé ou utilise un alias.".into());
    }
    Ok(())
}

fn pin_dirs(path: &Path, expected: Identity, pins: &mut Vec<File>) -> Result<(), String> {
    let parent = path.parent().ok_or("Dossier parent absent.")?;
    pin_directory(parent, expected, pins)
}

pub(crate) fn pin_directory(
    parent: &Path,
    expected: Identity,
    pins: &mut Vec<File>,
) -> Result<(), String> {
    for dir in parent.ancestors().collect::<Vec<_>>().into_iter().rev() {
        let file = OpenOptions::new()
            .access_mode(FILE_READ_ATTRIBUTES.0)
            .share_mode((FILE_SHARE_READ | FILE_SHARE_WRITE).0)
            .custom_flags(
                (FILE_FLAG_OPEN_REPARSE_POINT
                    | FILE_FLAG_OPEN_NO_RECALL
                    | FILE_FLAG_BACKUP_SEMANTICS)
                    .0,
            )
            .open(dir)
            .map_err(err)?;
        let info = inspect(&file).map_err(err)?;
        if !info.directory || (dir == parent && info.id != expected) {
            return Err("Dossier redirigé ou remplacé.".into());
        }
        if dir == parent {
            verify_name(&file, dir)?;
        }
        pins.push(file);
    }
    Ok(())
}

pub(crate) fn change(plan: &Plan) -> Result<(), String> {
    if crate::store::ENABLED {
        return Err(crate::store::READ_ONLY.into());
    }
    let mut pins = Vec::new();
    pin_dirs(&plan.source, plan.parent_id, &mut pins)?;
    if let Some(target) = &plan.target {
        pin_dirs(
            target,
            plan.target_dir_id.ok_or("Destination non vérifiée.")?,
            &mut pins,
        )?;
    }
    plan.validate(&personal())?;
    if let Some(target) = &plan.target {
        let file = OpenOptions::new()
            .access_mode(FILE_READ_ATTRIBUTES.0 | DELETE.0)
            .share_mode(0)
            .custom_flags((FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OPEN_NO_RECALL).0)
            .open(&plan.source)
            .map_err(err)?;
        check_handle(plan, &file)?;
        rename(&file, target).map_err(err)?;
        verify_name(&file, target)?;
        if !plan.matches(&inspect(&file).map_err(err)?) {
            return Err("Déplacement à vérifier dans l’Explorateur.".into());
        }
    } else {
        recycle(plan)?;
    }
    if !matches!(fs::symlink_metadata(&plan.source),Err(e) if e.kind()==io::ErrorKind::NotFound) {
        return Err("Vérifiez le résultat dans l’Explorateur avant toute nouvelle action.".into());
    }
    Ok(())
}

fn check_handle(plan: &Plan, file: &File) -> Result<(), String> {
    verify_name(file, &plan.source)?;
    if !plan.matches(&inspect(file).map_err(err)?)
        || !writable(&plan.source, &file.metadata().map_err(err)?)
    {
        return Err("La cible est protégée ou a changé.".into());
    }
    Ok(())
}

fn rename(file: &File, target: &Path) -> io::Result<()> {
    let name: Vec<u16> = target.as_os_str().encode_wide().collect();
    let bytes = size_of_val(name.as_slice());
    let len = size_of::<FILE_RENAME_INFO>() + bytes;
    let mut buffer = vec![0usize; len.div_ceil(size_of::<usize>())];
    let data = buffer.as_mut_ptr().cast::<FILE_RENAME_INFO>();
    // SAFETY: aligned, zeroed storage includes FileName and its terminator.
    // ReplaceIfExists and RootDirectory deliberately stay zero.
    unsafe {
        (*data).FileNameLength = bytes as u32;
        let dest = data
            .cast::<u8>()
            .add(offset_of!(FILE_RENAME_INFO, FileName))
            .cast::<u16>();
        std::ptr::copy_nonoverlapping(name.as_ptr(), dest, name.len());
        SetFileInformationByHandle(
            HANDLE(file.as_raw_handle()),
            FileRenameInfo,
            data.cast(),
            len as u32,
        )?;
    }
    Ok(())
}

fn recycle(plan: &Plan) -> Result<(), String> {
    let _com = Apartment::new(COINIT_APARTMENTTHREADED)?;
    let root = plan.source.ancestors().last().ok_or("Volume absent.")?;
    let mut bin = SHQUERYRBINFO {
        cbSize: size_of::<SHQUERYRBINFO>() as u32,
        ..Default::default()
    };
    let confirmed = Arc::new(AtomicBool::new(false));
    let sink: IFileOperationProgressSink = RecycleOnly {
        plan: plan.clone(),
        confirmed: confirmed.clone(),
    }
    .into();
    let file = OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES.0)
        .share_mode((FILE_SHARE_READ | FILE_SHARE_DELETE).0)
        .custom_flags((FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OPEN_NO_RECALL).0)
        .open(&plan.source)
        .map_err(err)?;
    check_handle(plan, &file)?;
    // SAFETY: single STA operation, all COM objects and the sink outlive PerformOperations.
    unsafe {
        SHQueryRecycleBinW(&HSTRING::from(root.as_os_str()), &mut bin)
            .map_err(|_| "Corbeille inaccessible. Opération refusée.")?;
        let source: IShellItem =
            SHCreateItemFromParsingName(&HSTRING::from(plan.source.as_os_str()), None)
                .map_err(err)?;
        let op: IFileOperation =
            CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER).map_err(err)?;
        op.SetOperationFlags(
            FOFX_RECYCLEONDELETE
                | FOF_ALLOWUNDO
                | FOF_NO_UI
                | FOFX_EARLYFAILURE
                | FOF_NO_CONNECTED_ELEMENTS
                | FOF_NORECURSION,
        )
        .map_err(err)?;
        op.DeleteItem(&source, &sink).map_err(err)?;
        op.PerformOperations()
            .map_err(|e| format!("Mise à la corbeille refusée : {e}"))?;
        if op.GetAnyOperationsAborted().map_err(err)?.as_bool()
            || !confirmed.load(Ordering::Acquire)
        {
            return Err(
                "Corbeille non confirmée. Vérifiez le dossier et la corbeille Windows.".into(),
            );
        }
    }
    Ok(())
}

#[implement(IFileOperationProgressSink)]
struct RecycleOnly {
    plan: Plan,
    confirmed: Arc<AtomicBool>,
}

fn recycle_requested(flags: u32) -> bool {
    flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 != 0
}

#[allow(non_snake_case)]
impl IFileOperationProgressSink_Impl for RecycleOnly_Impl {
    fn PreDeleteItem(&self, flags: u32, item: Ref<IShellItem>) -> windows_core::Result<()> {
        if !recycle_requested(flags) {
            return Err(E_ABORT.into());
        }
        let path = unsafe {
            let raw = item.ok()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let name = raw.to_string();
            CoTaskMemFree(Some(raw.0.cast()));
            PathBuf::from(name.map_err(|_| windows_core::Error::from(E_ABORT))?)
        };
        if path != self.plan.source || self.plan.validate(&personal()).is_err() {
            return Err(E_ABORT.into());
        }
        Ok(())
    }
    fn PostDeleteItem(
        &self,
        flags: u32,
        _: Ref<IShellItem>,
        status: HRESULT,
        new: Ref<IShellItem>,
    ) -> windows_core::Result<()> {
        if status.is_ok() && recycle_requested(flags) && new.as_ref().is_some() {
            self.confirmed.store(true, Ordering::Release);
        }
        Ok(())
    }
    fn StartOperations(&self) -> windows_core::Result<()> {
        Ok(())
    }
    fn FinishOperations(&self, _: HRESULT) -> windows_core::Result<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> windows_core::Result<()> {
        Err(E_ABORT.into())
    }
    fn PostRenameItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> windows_core::Result<()> {
        Ok(())
    }
    fn PreMoveItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
    ) -> windows_core::Result<()> {
        Err(E_ABORT.into())
    }
    fn PostMoveItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> windows_core::Result<()> {
        Ok(())
    }
    fn PreCopyItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
    ) -> windows_core::Result<()> {
        Err(E_ABORT.into())
    }
    fn PostCopyItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> windows_core::Result<()> {
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> windows_core::Result<()> {
        Err(E_ABORT.into())
    }
    fn PostNewItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: &PCWSTR,
        _: u32,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> windows_core::Result<()> {
        Ok(())
    }
    fn UpdateProgress(&self, _: u32, _: u32) -> windows_core::Result<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> windows_core::Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> windows_core::Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> windows_core::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::{Control, scan};

    #[test]
    fn refuses_any_delete_without_a_recycle_request() {
        assert!(!recycle_requested(0));
        assert!(!recycle_requested(!0x80));
        assert!(recycle_requested(0x80));
    }

    #[test]
    #[ignore = "Uses only a newly created file on a disposable Windows runner."]
    fn live_file_actions() {
        assert_eq!(std::env::var("RUNNER_OS").as_deref(), Ok("Windows"));
        assert_eq!(std::env::var("GITHUB_ACTIONS").as_deref(), Ok("true"));
        let desktop = known_folder(&FOLDERID_Desktop).unwrap();
        let dir = tempfile::Builder::new()
            .prefix("SentinelFixture-")
            .tempdir_in(&desktop)
            .unwrap();
        let root = dir.path();
        let destination = root.join("destination");
        fs::create_dir(&destination).unwrap();
        let name = "Sentinel-échantillon.txt";
        let source = root.join(name);
        let target = destination.join(name);
        fs::write(&source, b"sentinel-disposable-fixture").unwrap();
        let measure = || scan(root.to_path_buf(), &Control::default(), |_| {}).unwrap();
        let tree = measure();
        let i = tree.nodes.iter().position(|n| n.name == name).unwrap();
        let plan = tree.prepare(i, Some(destination.clone())).unwrap();
        fs::write(&target, b"existing").unwrap();
        assert!(plan.apply().is_err());
        assert_eq!(fs::read(&target).unwrap(), b"existing");
        fs::rename(&target, destination.join("preserve.txt")).unwrap();
        plan.apply().expect("move by handle");
        assert!(!source.exists());
        assert_eq!(fs::read(&target).unwrap(), b"sentinel-disposable-fixture");
        let tree = measure();
        let i = tree.nodes.iter().position(|n| n.name == name).unwrap();
        let recycle = tree.prepare(i, None).unwrap();
        let bin_count = || {
            let mut bin = SHQUERYRBINFO {
                cbSize: size_of::<SHQUERYRBINFO>() as u32,
                ..Default::default()
            };
            let drive = HSTRING::from(root.ancestors().last().unwrap().as_os_str());
            unsafe { SHQueryRecycleBinW(&drive, &mut bin) }.unwrap();
            bin.i64NumItems
        };
        let before = bin_count();
        recycle.apply().expect("recycle only");
        assert!(!target.exists());
        assert!(bin_count() > before);
        assert!(recycle.apply().is_err());
        assert_eq!(
            fs::read(destination.join("preserve.txt")).unwrap(),
            b"existing"
        );
        println!("Verified: no overwrite, same-volume move, recycle confirmed and replay refused");
    }
}
