use super::{Apartment, err};
use crate::storage::{Identity, Info, Volume};
use ::windows::{
    Win32::{
        Foundation::{ERROR_CANCELLED, HANDLE},
        Storage::FileSystem::*,
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoTaskMemFree,
        },
        UI::Shell::{
            FOS_DONTADDTORECENT, FOS_FORCEFILESYSTEM, FOS_NOCHANGEDIR, FOS_NODEREFERENCELINKS,
            FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog,
            SHOpenFolderAndSelectItems, SHParseDisplayName, SIGDN_FILESYSPATH,
        },
    },
    core::{HSTRING, w},
};
use std::{
    fs::{File, Metadata, OpenOptions},
    io,
    os::windows::{
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::{Component, Path, PathBuf, Prefix},
};

fn drive(letter: u8) -> HSTRING {
    HSTRING::from(format!("{}:\\", letter as char))
}

pub fn local(path: &Path) -> bool {
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return false;
    };
    let Prefix::Disk(letter) = prefix.kind() else {
        return false;
    };
    if path
        .components()
        .any(|c| matches!(c, Component::Normal(name) if name.as_encoded_bytes().contains(&b':')))
    {
        return false;
    }
    // DRIVE_REMOVABLE / DRIVE_FIXED. No UNC, optical or mapped network paths.
    matches!(unsafe { GetDriveTypeW(&drive(letter)) }, 2 | 3)
}

pub fn volumes() -> Vec<Volume> {
    let mask = unsafe { GetLogicalDrives() };
    (b'A'..=b'Z')
        .filter(|letter| mask & (1 << (*letter - b'A')) != 0)
        .filter_map(|letter| {
            let root = PathBuf::from(format!("{}:\\", letter as char));
            if !local(&root) {
                return None;
            }
            let (mut free, mut total) = (0, 0);
            unsafe { GetDiskFreeSpaceExW(&drive(letter), Some(&mut free), Some(&mut total), None) }
                .ok()?;
            Some(Volume { root, total, free })
        })
        .collect()
}

pub fn offline(meta: &Metadata) -> bool {
    meta.file_attributes()
        & (FILE_ATTRIBUTE_OFFLINE
            | FILE_ATTRIBUTE_RECALL_ON_OPEN
            | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS)
            .0
        != 0
}

/// Metadata handles do not need permission to read the contents. A duplicate
/// comparison separately requests read access and denies concurrent writes.
pub fn info(path: &Path, read: bool) -> io::Result<(Info, Option<File>)> {
    let file = OpenOptions::new()
        .access_mode(if read {
            FILE_GENERIC_READ.0
        } else {
            FILE_READ_ATTRIBUTES.0
        })
        .share_mode(if read {
            FILE_SHARE_READ.0
        } else {
            (FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE).0
        })
        .custom_flags(
            (FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OPEN_NO_RECALL | FILE_FLAG_BACKUP_SEMANTICS)
                .0,
        )
        .open(path)?;
    let handle = HANDLE(file.as_raw_handle());
    let mut basic = BY_HANDLE_FILE_INFORMATION::default();
    let mut standard = FILE_STANDARD_INFO::default();
    // SAFETY: File owns the live handle and each buffer has the indicated type.
    unsafe {
        GetFileInformationByHandle(handle, &mut basic)?;
        GetFileInformationByHandleEx(
            handle,
            FileStandardInfo,
            (&raw mut standard).cast(),
            size_of::<FILE_STANDARD_INFO>() as u32,
        )?;
    }
    let meta = file.metadata()?;
    if crate::cleanup::is_link(&meta)
        || offline(&meta)
        || standard.DeletePending
        || standard.AllocationSize < 0
        || standard.EndOfFile < 0
    {
        return Err(io::Error::other(
            "Entrée liée, indisponible ou en cours de modification.",
        ));
    }
    // For sparse/compressed streams Windows reports their physical data
    // through FileCompressionInfo, not the normal allocation size.
    let allocated = if !standard.Directory
        && basic.dwFileAttributes & (FILE_ATTRIBUTE_SPARSE_FILE | FILE_ATTRIBUTE_COMPRESSED).0 != 0
    {
        let mut compressed = FILE_COMPRESSION_INFO::default();
        unsafe {
            GetFileInformationByHandleEx(
                handle,
                FileCompressionInfo,
                (&raw mut compressed).cast(),
                size_of::<FILE_COMPRESSION_INFO>() as u32,
            )?;
        }
        u64::try_from(compressed.CompressedFileSize)
            .map_err(|_| io::Error::other("Taille compressée invalide."))?
    } else {
        standard.AllocationSize as u64
    };
    let id = (u64::from(basic.nFileIndexHigh) << 32) | u64::from(basic.nFileIndexLow);
    let info = Info {
        id: Identity(u64::from(basic.dwVolumeSerialNumber), id),
        directory: standard.Directory,
        links: standard.NumberOfLinks,
        allocated,
        len: standard.EndOfFile as u64,
        modified: meta.modified()?,
    };
    Ok((info, read.then_some(file)))
}

pub fn pick() -> Result<Option<PathBuf>, String> {
    let _com = Apartment::new(COINIT_APARTMENTTHREADED)?;
    // SAFETY: this worker owns an STA; objects drop before the apartment.
    unsafe {
        let picker: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).map_err(err)?;
        picker
            .SetOptions(
                picker.GetOptions().map_err(err)?
                    | FOS_PICKFOLDERS
                    | FOS_FORCEFILESYSTEM
                    | FOS_PATHMUSTEXIST
                    | FOS_DONTADDTORECENT
                    | FOS_NODEREFERENCELINKS
                    | FOS_NOCHANGEDIR,
            )
            .map_err(err)?;
        picker
            .SetTitle(w!("Choisir un dossier local à analyser"))
            .map_err(err)?;
        if let Err(e) = picker.Show(None) {
            if e.code() == ERROR_CANCELLED.to_hresult() {
                return Ok(None);
            }
            return Err(err(e));
        }
        let raw = picker
            .GetResult()
            .map_err(err)?
            .GetDisplayName(SIGDN_FILESYSPATH)
            .map_err(err)?;
        let result = raw.to_string().map(PathBuf::from).map_err(err);
        CoTaskMemFree(Some(raw.0.cast()));
        result.map(Some)
    }
}

/// Pass a PIDL, not a command line or file association. Never run the file.
pub fn reveal(path: &Path) -> Result<(), String> {
    let _com = Apartment::new(COINIT_APARTMENTTHREADED)?;
    let mut pidl = std::ptr::null_mut();
    // SAFETY: the parsed absolute PIDL remains live until the shell call ends.
    unsafe {
        SHParseDisplayName(&HSTRING::from(path.as_os_str()), None, &mut pidl, 0, None)
            .map_err(err)?;
        let result = SHOpenFolderAndSelectItems(pidl, None, 0).map_err(err);
        CoTaskMemFree(Some(pidl.cast()));
        result
    }
}
