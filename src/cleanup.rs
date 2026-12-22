//! Fixed, user-local targets only. The preview is kept in memory, never
//! deserialized. Apply can only remove unchanged files from this exact list.
use crate::model::{Level, ResultSet, bytes};
use std::fs::{self, File, Metadata, OpenOptions};
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

const WEEK: Duration = Duration::from_secs(7 * 86400);
const MAX_FILES: usize = 100_000;
pub const TARGETS: [(&str, &str); 3] = [
    ("Temp", "Fichiers temporaires"),
    (
        "Microsoft/Edge/User Data/Default/Cache/Cache_Data",
        "Cache Edge · profil par défaut",
    ),
    (
        "Google/Chrome/User Data/Default/Cache/Cache_Data",
        "Cache Chrome · profil par défaut",
    ),
];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Preview {
    pub counts: [(usize, u64); TARGETS.len()],
    pub skipped: usize,
    pub truncated: bool,
    files: Arc<Vec<Candidate>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Candidate {
    root: usize,
    path: PathBuf,
    bytes: u64,
    modified: SystemTime,
    identity: (u64, u64),
}

impl Preview {
    pub fn count(&self) -> usize {
        self.files.len()
    }
    pub fn size(&self) -> u64 {
        self.counts.iter().map(|(_, n)| n).sum()
    }
    pub fn selected(&self, enabled: [bool; TARGETS.len()]) -> Self {
        let mut subset = self.clone();
        if enabled.into_iter().all(|v| v) {
            return subset;
        }
        for (i, flag) in enabled.iter().enumerate() {
            if !flag {
                subset.counts[i] = (0, 0);
            }
        }
        subset.files = Arc::new(
            self.files
                .iter()
                .filter(|item| enabled[item.root])
                .cloned()
                .collect(),
        );
        subset
    }
}

pub fn is_link(meta: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Includes junctions, mount points and cloud placeholders.
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        meta.file_type().is_symlink()
    }
}

pub fn safe_directory(path: &Path) -> io::Result<()> {
    if !path.is_absolute()
        || path.parent().is_none()
        || path.components().any(|c| matches!(c, Component::ParentDir))
    {
        return Err(io::Error::other("Dossier invalide"));
    }
    #[cfg(windows)]
    if !matches!(path.components().next(), Some(Component::Prefix(p)) if matches!(p.kind(), std::path::Prefix::Disk(_)))
    {
        return Err(io::Error::other("Seuls les chemins locaux sont acceptés"));
    }
    for ancestor in path.ancestors() {
        let meta = fs::symlink_metadata(ancestor)?;
        if is_link(&meta) || !meta.is_dir() {
            return Err(io::Error::other("Dossier redirigé ou invalide"));
        }
    }
    Ok(())
}

#[cfg(windows)]
fn expected_path(path: &Path) -> io::Result<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows::{Win32::Storage::FileSystem::GetLongPathNameW, core::HSTRING};
    // %TEMP% may use an 8.3 alias for the profile. Expand only the spelling
    // of the parent, never canonicalize (which would follow a junction).
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("Parent manquant"))?;
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::other("Nom manquant"))?;
    let mut buffer = vec![0u16; 32768];
    let len =
        unsafe { GetLongPathNameW(&HSTRING::from(parent.as_os_str()), Some(&mut buffer)) } as usize;
    if len == 0 || len >= buffer.len() {
        return Err(io::Error::other("Parent non vérifiable"));
    }
    let expanded = PathBuf::from(std::ffi::OsString::from_wide(&buffer[..len]));
    safe_directory(&expanded)?;
    Ok(expanded.join(name))
}

#[cfg(windows)]
fn open_target(path: &Path, delete: bool) -> io::Result<(File, (u64, u64))> {
    use std::os::windows::{ffi::OsStringExt, fs::OpenOptionsExt, io::AsRawHandle};
    use windows::Win32::{Foundation::HANDLE, Storage::FileSystem::*};
    let expected = delete.then(|| expected_path(path)).transpose()?;
    let file = OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES.0 | if delete { DELETE.0 } else { 0 })
        .share_mode(if delete {
            0
        } else {
            (FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE).0
        })
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(path)?;
    let handle = HANDLE(file.as_raw_handle());
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the File owns the live handle for both calls.
    unsafe {
        GetFileInformationByHandle(handle, &mut info)?;
    }
    if info.nNumberOfLinks != 1
        || info.dwFileAttributes
            & (FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_READONLY | FILE_ATTRIBUTE_SYSTEM).0
            != 0
    {
        return Err(io::Error::other("Fichier protégé ou lié"));
    }
    if let Some(expected) = expected {
        // Verify the physical path on the exclusive handle, not a second lookup.
        let mut buf = vec![0u16; 32768];
        let count =
            unsafe { GetFinalPathNameByHandleW(handle, &mut buf, FILE_NAME_NORMALIZED) } as usize;
        if count >= buf.len()
            || !buf[..count]
                .strip_prefix(&[92, 92, 63, 92])
                .is_some_and(|s| Path::new(&std::ffi::OsString::from_wide(s)) == expected)
        {
            return Err(io::Error::other("Le chemin a changé"));
        }
    }
    let id = (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow);
    Ok((file, (u64::from(info.dwVolumeSerialNumber), id)))
}

#[cfg(not(windows))]
fn open_target(path: &Path, _delete: bool) -> io::Result<(File, (u64, u64))> {
    use std::os::unix::fs::MetadataExt;
    let file = OpenOptions::new().read(true).open(path)?;
    let meta = file.metadata()?;
    if meta.nlink() != 1 || meta.permissions().readonly() {
        return Err(io::Error::other("Lien ou lecture seule"));
    }
    Ok((file, (meta.dev(), meta.ino())))
}

fn inspect(
    root: usize,
    path: &Path,
    now: SystemTime,
    apply: bool,
) -> io::Result<Option<(Candidate, File)>> {
    let (file, identity) = open_target(path, apply)?;
    let meta = file.metadata()?;
    let modified = meta.modified()?;
    if is_link(&meta)
        || !meta.is_file()
        || meta.permissions().readonly()
        || now.duration_since(modified).unwrap_or_default() < WEEK
    {
        return Ok(None);
    }
    Ok(Some((
        Candidate {
            root,
            path: path.into(),
            bytes: meta.len(),
            modified,
            identity,
        },
        file,
    )))
}

pub fn preview(local: &Path, now: SystemTime) -> io::Result<Preview> {
    safe_directory(local)?;
    let mut summary = Preview::default();
    let mut found = Vec::new();
    for (root, (suffix, _)) in TARGETS.iter().enumerate() {
        let base = local.join(suffix);
        match safe_directory(&base) {
            Ok(()) => (),
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(_) => {
                summary.skipped += 1;
                continue;
            }
        }
        let mut stack = vec![base];
        while let Some(dir) = stack.pop() {
            if safe_directory(&dir).is_err() {
                summary.skipped += 1;
                continue;
            }
            let Ok(entries) = fs::read_dir(dir) else {
                summary.skipped += 1;
                continue;
            };
            for entry in entries {
                if found.len() >= MAX_FILES {
                    summary.truncated = true;
                    break;
                }
                let Ok(entry) = entry else {
                    summary.skipped += 1;
                    continue;
                };
                let path = entry.path();
                let Ok(meta) = fs::symlink_metadata(&path) else {
                    summary.skipped += 1;
                    continue;
                };
                if is_link(&meta) {
                    summary.skipped += 1;
                    continue;
                }
                if meta.is_dir() {
                    stack.push(path);
                    continue;
                }
                if !meta.is_file()
                    || !meta
                        .modified()
                        .is_ok_and(|t| now.duration_since(t).unwrap_or_default() >= WEEK)
                {
                    continue;
                }
                match inspect(root, &path, now, false) {
                    Ok(Some((item, _))) => {
                        summary.counts[root].0 += 1;
                        summary.counts[root].1 += item.bytes;
                        found.push(item);
                    }
                    Ok(None) => (),
                    Err(_) => summary.skipped += 1,
                }
            }
            if summary.truncated {
                break;
            }
        }
        if summary.truncated {
            break;
        }
    }
    summary.files = Arc::new(found);
    Ok(summary)
}

fn remove(local: &Path, item: &Candidate, now: SystemTime) -> io::Result<()> {
    let root = local.join(TARGETS[item.root].0);
    if !item.path.starts_with(&root) {
        return Err(io::Error::other("Chemin hors périmètre"));
    }
    safe_directory(
        item.path
            .parent()
            .ok_or_else(|| io::Error::other("Parent manquant"))?,
    )?;
    let Some((current, file)) = inspect(item.root, &item.path, now, true)? else {
        return Err(io::Error::other("Fichier devenu inéligible"));
    };
    if *item != current {
        return Err(io::Error::other("Fichier modifié"));
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        use windows::Win32::{Foundation::HANDLE, Storage::FileSystem::*};
        let info = FILE_DISPOSITION_INFO { DeleteFile: true };
        // SAFETY: private exclusive handle verified above, no path re-resolution.
        unsafe {
            SetFileInformationByHandle(
                HANDLE(file.as_raw_handle()),
                FileDispositionInfo,
                (&info as *const FILE_DISPOSITION_INFO).cast(),
                size_of_val(&info) as u32,
            )?;
        }
    }
    #[cfg(not(windows))]
    {
        drop(file);
        fs::remove_file(&item.path)?;
    }
    Ok(())
}

pub fn clean(local: &Path, preview: &Preview, now: SystemTime) -> ResultSet {
    let mut result = ResultSet::default();
    let mut count = 0usize;
    let mut size = 0u64;
    for item in preview.files.iter() {
        match remove(local, item, now) {
            Ok(()) => {
                count += 1;
                size += item.bytes;
            }
            Err(error) => {
                #[cfg(test)]
                eprintln!("Suppression de la cible de test refusée : {error}");
                #[cfg(not(test))]
                let _ = error;
            }
        }
    }
    let omitted = preview.count() - count;
    result.push(if omitted==0 {Level::Ok} else {Level::Warning},"Fichiers supprimés",
        format!("Supprimés · {count} pour {} de données. Ignorés car modifiés, occupés ou inaccessibles · {omitted}.", bytes(size)));
    result
}
