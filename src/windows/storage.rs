use super::{Apartment, err};
mod change;
use crate::storage::{Identity, Info, Volume};
use ::windows::{
    Win32::{
        Foundation::{ERROR_CANCELLED, HANDLE},
        Storage::FileSystem::*,
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoTaskMemFree,
        },
        UI::Shell::{
            FOS_DONTADDTORECENT, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_NOCHANGEDIR,
            FOS_NODEREFERENCELINKS, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, FileOpenDialog,
            IFileOpenDialog, SHOpenFolderAndSelectItems, SHParseDisplayName, SIGDN_FILESYSPATH,
        },
    },
    core::{HSTRING, w},
};
pub(crate) use change::{change, personal, pin_directory, writable};

use std::{
    fs::{File, Metadata, OpenOptions},
    io,
    os::windows::{
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::{Component, Path, PathBuf, Prefix},
};

pub(crate) fn game_roots() -> Result<crate::storage::saves::Roots, String> {
    use ::windows::Win32::UI::Shell::{FOLDERID_Documents, FOLDERID_SavedGames};
    Ok(crate::storage::saves::Roots {
        local: super::local()?,
        saved: super::known_folder(&FOLDERID_SavedGames).ok(),
        games: super::known_folder(&FOLDERID_Documents)
            .ok()
            .map(|d| d.join("My Games")),
    })
}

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
    if !path.is_absolute()
        || path.components().any(|c| {
            matches!(c, Component::ParentDir)
                || matches!(c, Component::Normal(name) if !normal_name(name))
        })
    {
        return false;
    }
    // DRIVE_REMOVABLE / DRIVE_FIXED. No UNC, optical or mapped network paths.
    matches!(unsafe { GetDriveTypeW(&drive(letter)) }, 2 | 3)
}

// Exclude names that Win32 could interpret differently when passed back
// to Explorer (devices, alternate streams and trailing punctuation).
fn normal_name(name: &std::ffi::OsStr) -> bool {
    let name = name.to_string_lossy();
    if name.ends_with([' ', '.']) || name.contains([':', '\0']) {
        return false;
    }
    let base = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    !matches!(
        base.as_str(),
        "CON" | "NUL" | "AUX" | "PRN" | "CONIN$" | "CONOUT$"
    ) && !["COM", "LPT"].iter().any(|prefix| {
        base.strip_prefix(prefix).is_some_and(|suffix| {
            suffix.chars().count() == 1
                && suffix.contains([
                    '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', '¹', '²', '³',
                ])
        })
    })
}

pub fn available_space(path: &Path) -> Option<u64> {
    if !local(path) {
        return None;
    }
    let mut free = 0;
    let folder = HSTRING::from(path.as_os_str());
    // SAFETY: local directory and writable output live through the call.
    unsafe { GetDiskFreeSpaceExW(&folder, Some(&mut free), None, None) }.ok()?;
    Some(free)
}

/// No directory enumeration or file handles. Free and total reflect the
/// caller's Windows quota; removable, optical and mapped drives are excluded.
#[cfg(not(feature = "store"))]
pub(crate) fn watch_space() -> crate::watch::Snapshot {
    use crate::watch::{Reading, Snapshot};
    let mut scan = Snapshot::default();
    let mask = unsafe { GetLogicalDrives() };
    if mask == 0 {
        scan.unavailable += 1;
    }
    for letter in b'A'..=b'Z' {
        if mask & (1 << (letter - b'A')) == 0 {
            continue;
        }
        let root = drive(letter);
        // SAFETY: drive() owns a NUL-terminated drive root, the capacity
        // outputs are distinct and live through these synchronous calls.
        if unsafe { GetDriveTypeW(&root) } != 3 {
            continue;
        }
        let (mut free, mut total) = (0, 0);
        if unsafe { GetDiskFreeSpaceExW(&root, Some(&mut free), Some(&mut total), None) }.is_ok() {
            scan.readings.push(Reading {
                letter: char::from(letter),
                free,
                total,
            });
        } else {
            scan.unavailable += 1;
        }
    }
    scan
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
    if path.file_name().is_some_and(|name| !normal_name(name)) {
        return Err(io::Error::other("Nom de fichier ambigu."));
    }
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
    let data = inspect(&file)?;
    Ok((data, read.then_some(file)))
}

pub(crate) fn inspect(file: &File) -> io::Result<Info> {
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
    Ok(info)
}

pub fn pick() -> Result<Option<PathBuf>, String> {
    picker(Choice::Folder)
}

pub(super) enum Choice {
    Folder,
    Program,
    Capture,
}

pub fn pick_capture() -> Result<Option<PathBuf>, String> {
    picker(Choice::Capture)
}

pub(super) fn picker(choice: Choice) -> Result<Option<PathBuf>, String> {
    let _com = Apartment::new(COINIT_APARTMENTTHREADED)?;
    // SAFETY: this worker owns an STA; objects drop before the apartment.
    unsafe {
        let picker: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).map_err(err)?;
        picker
            .SetOptions(
                picker.GetOptions().map_err(err)?
                    | if matches!(choice, Choice::Folder) {
                        FOS_PICKFOLDERS
                    } else {
                        FOS_FILEMUSTEXIST
                    }
                    | FOS_FORCEFILESYSTEM
                    | FOS_PATHMUSTEXIST
                    | FOS_DONTADDTORECENT
                    | FOS_NODEREFERENCELINKS
                    | FOS_NOCHANGEDIR,
            )
            .map_err(err)?;
        picker
            .SetTitle(match choice {
                Choice::Folder => w!("Choisir un dossier local à analyser"),
                Choice::Program => w!("Choisir une application portable (.exe) · aucun lancement"),
                Choice::Capture => w!("Choisir un CSV brut PresentMon · lecture locale uniquement"),
            })
            .map_err(err)?;
        if matches!(choice, Choice::Capture) {
            picker
                .SetFileTypes(&[::windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC {
                    pszName: w!("Captures PresentMon (*.csv)"),
                    pszSpec: w!("*.csv"),
                }])
                .map_err(err)?;
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_nonlocal_and_ambiguous_names_before_lookup() {
        for path in [
            r"relative",
            r"C:foo",
            r"\\example\share",
            r"\\?\C:\Data",
            r"\\.\pipe\name",
            r"C:\a\..\b",
            r"C:\file:data",
            r"C:\dir.\name",
            r"C:\NUL.txt",
            r"C:\aux ",
            r"C:\CoM1",
            r"C:\LPT².doc",
        ] {
            assert!(!local(Path::new(path)), "{path}");
        }
        for name in [
            "auxiliary",
            "lpt-a",
            "conseils.txt",
            "été 2027.iso",
            "com10",
            ".config",
        ] {
            assert!(normal_name(name.as_ref()), "{name}");
        }
    }
}

#[cfg(all(test, not(feature = "store")))]
#[test]
#[ignore = "read-only probe on a disposable Windows VM"]
fn live_fixed_space() {
    let scan = watch_space();
    assert!(scan.readings.iter().any(|r| r.letter == 'C'));
    for r in scan.readings {
        assert!(r.letter.is_ascii_uppercase() && r.total > 0 && r.free <= r.total);
        assert_eq!(unsafe { GetDriveTypeW(&drive(r.letter as u8)) }, 3);
    }
}
