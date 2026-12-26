//! Fixed, user-local targets only. The preview is kept in memory, never
//! deserialized. Apply can only remove unchanged files from this exact list.
use crate::model::{Level, ResultSet, bytes};
use std::fs::{self, File, Metadata, OpenOptions};
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Age {
    #[default]
    Week,
    Month,
    Quarter,
}

impl Age {
    pub const ALL: [Self; 3] = [Self::Week, Self::Month, Self::Quarter];

    pub fn days(self) -> u64 {
        match self {
            Self::Week => 7,
            Self::Month => 30,
            Self::Quarter => 90,
        }
    }

    fn minimum(self) -> Duration {
        Duration::from_secs(self.days() * 86_400)
    }
}

const MAX_FILES: usize = 100_000;
const MAX_PROFILES: usize = 100;
pub const TARGETS: [(&str, &str); 6] = [
    ("Temp", "Fichiers temporaires"),
    ("Microsoft/Edge/User Data", "Cache Microsoft Edge"),
    ("Google/Chrome/User Data", "Cache Google Chrome"),
    ("BraveSoftware/Brave-Browser/User Data", "Cache Brave"),
    ("Vivaldi/User Data", "Cache Vivaldi"),
    ("Mozilla/Firefox/Profiles", "Cache Firefox"),
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Totals {
    pub count: usize,
    pub bytes: u64,
    pub allocated: u64,
}

impl Totals {
    pub fn add(&mut self, other: Self) {
        self.count += other.count;
        self.bytes = self.bytes.saturating_add(other.bytes);
        self.allocated = self.allocated.saturating_add(other.allocated);
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub profiles: usize,
    pub recent: usize,
    pub excluded: usize,
    pub oldest_days: u64,
    totals: [Totals; Age::ALL.len()],
}

impl Stats {
    pub fn totals(&self, age: Age) -> Totals {
        self.totals[age as usize]
    }

    pub fn newer(&self, age: Age) -> usize {
        self.recent + self.totals(Age::Week).count - self.totals(age).count
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Preview {
    pub age: Age,
    pub skipped: usize,
    pub truncated: bool,
    pub stats: Arc<[Stats; TARGETS.len()]>,
    measured_at: Option<SystemTime>,
    files: Arc<Vec<Candidate>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Candidate {
    root: usize,
    path: PathBuf,
    bytes: u64,
    allocated: u64,
    modified: SystemTime,
    identity: (u64, u64),
}

impl Preview {
    pub fn total(&self, age: Age) -> Totals {
        let mut result = Totals::default();
        for stats in self.stats.iter() {
            result.add(stats.totals(age));
        }
        result
    }
    pub fn count(&self) -> usize {
        self.total(self.age).count
    }
    pub fn size(&self) -> u64 {
        self.total(self.age).bytes
    }
    pub fn selected(&self, enabled: [bool; TARGETS.len()]) -> Self {
        let mut subset = self.clone();
        if self.age == Age::Week && enabled.into_iter().all(|v| v) {
            return subset;
        }
        for (i, flag) in enabled.iter().enumerate() {
            if !flag {
                Arc::make_mut(&mut subset.stats)[i] = Stats::default();
            }
        }
        subset.files = Arc::new(
            self.files
                .iter()
                .filter(|item| {
                    enabled[item.root]
                        && self.measured_at.is_some_and(|at| {
                            at.duration_since(item.modified).unwrap_or_default()
                                >= self.age.minimum()
                        })
                })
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
    for ancestor in path.ancestors().collect::<Vec<_>>().into_iter().rev() {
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
        .custom_flags((FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OPEN_NO_RECALL).0)
        .open(path)?;
    let handle = HANDLE(file.as_raw_handle());
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the File owns the live handle for both calls.
    unsafe {
        GetFileInformationByHandle(handle, &mut info)?;
    }
    if info.nNumberOfLinks != 1
        || info.dwFileAttributes
            & (FILE_ATTRIBUTE_REPARSE_POINT
                | FILE_ATTRIBUTE_READONLY
                | FILE_ATTRIBUTE_SYSTEM
                | FILE_ATTRIBUTE_OFFLINE
                | FILE_ATTRIBUTE_RECALL_ON_OPEN
                | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS)
                .0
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
    minimum: Age,
    apply: bool,
) -> io::Result<Option<(Candidate, File)>> {
    let (file, identity) = open_target(path, apply)?;
    let meta = file.metadata()?;
    let modified = meta.modified()?;
    if is_link(&meta)
        || !meta.is_file()
        || meta.permissions().readonly()
        || now.duration_since(modified).unwrap_or_default() < minimum.minimum()
    {
        return Ok(None);
    }
    Ok(Some((
        Candidate {
            root,
            path: path.into(),
            bytes: meta.len(),
            allocated: crate::storage::allocation(&file)?,
            modified,
            identity,
        },
        file,
    )))
}

const FIREFOX: usize = 5;

fn cache_path(root: usize, base: &Path, name: &str) -> Option<PathBuf> {
    if name.len() > 120
        || name.ends_with(['.', ' '])
        || name.contains([':', '/', '\\'])
        || name.chars().any(char::is_control)
    {
        return None;
    }
    if root == FIREFOX {
        let (salt, profile) = name.split_once('.')?;
        if salt.len() != 8
            || !salt.bytes().all(|c| c.is_ascii_alphanumeric())
            || profile.is_empty()
            || profile.starts_with('.')
        {
            return None;
        }
        Some(base.join(name).join("cache2/entries"))
    } else if root > 0
        && root < FIREFOX
        && (name == "Default"
            || name.strip_prefix("Profile ").is_some_and(|n| {
                !n.is_empty() && n.len() <= 6 && n.bytes().all(|c| c.is_ascii_digit())
            }))
    {
        Some(base.join(name).join("Cache/Cache_Data"))
    } else {
        None
    }
}

fn temp_component(part: &std::ffi::OsStr) -> bool {
    let Some(name) = part.to_str() else {
        return false;
    };
    let lower = name.to_ascii_lowercase();
    !name.starts_with(['.', '$'])
        && !name.contains(':')
        && !matches!(
            lower.as_str(),
            "cookies"
                | "history"
                | "login data"
                | "local state"
                | "session storage"
                | "sessions"
                | "saved games"
                | "saves"
                | "savegames"
                | "shadercache"
                | "d3dscache"
                | "dxcache"
                | "glcache"
                | "downloads"
                | "backup"
                | "backups"
                | "recovery"
                | "profiles"
                | "userdata"
        )
}

fn eligible_path(root: usize, local: &Path, path: &Path) -> bool {
    let Some((suffix, _)) = TARGETS.get(root) else {
        return false;
    };
    let base = local.join(suffix);
    let Ok(relative) = path.strip_prefix(&base) else {
        return false;
    };
    if relative
        .components()
        .any(|c| !matches!(c, Component::Normal(_)))
    {
        return false;
    }
    if root == 0 {
        // Keep personal documents, recovery files, downloads and other apps'
        // state even if left in a temporary directory.
        return relative.components().all(|c| temp_component(c.as_os_str()))
            && path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|ext| {
                    matches!(
                        ext.to_ascii_lowercase().as_str(),
                        "tmp" | "temp" | "cache" | "etl" | "log" | "dmp"
                    )
                });
    }
    let Some(profile) = relative
        .components()
        .next()
        .and_then(|c| c.as_os_str().to_str())
    else {
        return false;
    };
    let Some(cache) = cache_path(root, &base, profile) else {
        return false;
    };
    // Cache leaves only. Never descend into profiles, sessions, databases,
    // Code Cache, shader caches or extensions, even for nested lookalikes.
    if path.parent() != Some(&cache) {
        return false;
    }
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let hex = |s: &str, len: usize| s.len() == len && s.bytes().all(|c| c.is_ascii_hexdigit());
    if root == FIREFOX {
        hex(name, 40)
    } else {
        name.split_once('_')
            .is_some_and(|(key, suffix)| hex(key, 16) && matches!(suffix, "0" | "1" | "s"))
            || name.strip_prefix("f_").is_some_and(|k| hex(k, 6))
    }
}

fn directories(local: &Path, root: usize, stats: &mut Stats, truncated: &mut bool) -> Vec<PathBuf> {
    let base = local.join(TARGETS[root].0);
    if let Err(e) = safe_directory(&base) {
        if e.kind() != io::ErrorKind::NotFound {
            stats.excluded += 1;
        }
        return vec![];
    }
    if root == 0 {
        return vec![base];
    }
    let Ok(entries) = fs::read_dir(&base) else {
        stats.excluded += 1;
        return vec![];
    };
    let mut list = Vec::new();
    for (i, entry) in entries.enumerate() {
        if i >= 4096 || list.len() >= MAX_PROFILES {
            *truncated = true;
            break;
        }
        let Ok(entry) = entry else {
            stats.excluded += 1;
            continue;
        };
        let Some(dir) = entry
            .file_name()
            .to_str()
            .and_then(|name| cache_path(root, &base, name))
        else {
            continue;
        };
        match safe_directory(&dir) {
            Ok(()) => list.push(dir),
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(_) => stats.excluded += 1,
        }
    }
    list.sort();
    list
}

pub fn preview(local: &Path, now: SystemTime) -> io::Result<Preview> {
    safe_directory(local)?;
    let mut summary = Preview {
        measured_at: Some(now),
        ..Preview::default()
    };
    let mut found = Vec::new();
    let mut remaining = MAX_FILES;
    for root in 0..TARGETS.len() {
        let stats = &mut Arc::make_mut(&mut summary.stats)[root];
        for dir in directories(local, root, stats, &mut summary.truncated) {
            if remaining == 0 {
                summary.truncated = true;
                break;
            }
            let Ok(tree) = crate::storage::measure_folder(&dir, remaining + 1, |part| {
                root == 0 && temp_component(part)
            }) else {
                stats.excluded += 1;
                continue;
            };
            remaining = remaining.saturating_sub(tree.nodes.len() - 1);
            let skipped = tree.skipped;
            stats.excluded +=
                (skipped.denied + skipped.unavailable + skipped.aliases + skipped.excluded)
                    as usize;
            remaining = remaining.saturating_sub(
                (skipped.denied + skipped.unavailable + skipped.aliases + skipped.excluded)
                    as usize,
            );
            summary.truncated |= skipped.limited;
            stats.profiles += 1;
            for (i, node) in tree.nodes.iter().enumerate().skip(1) {
                if node.folder.is_some() {
                    continue;
                }
                let path = tree.path(i);
                if !eligible_path(root, local, &path) {
                    stats.excluded += 1;
                    continue;
                }
                let age = now.duration_since(node.modified).unwrap_or_default();
                if age < Age::Week.minimum() {
                    stats.recent += 1;
                    continue;
                }
                match inspect(root, &path, now, Age::Week, false) {
                    Ok(Some((item, _)))
                        if item.identity == (node.id.0, node.id.1)
                            && item.modified == node.modified
                            && item.bytes == node.size.bytes =>
                    {
                        for threshold in Age::ALL {
                            if age >= threshold.minimum() {
                                stats.totals[threshold as usize].add(Totals {
                                    count: 1,
                                    bytes: item.bytes,
                                    allocated: item.allocated,
                                });
                            }
                        }
                        stats.oldest_days = stats.oldest_days.max(age.as_secs() / 86_400);
                        // The diagnostic edition only needs aggregate counts and sizes.
                        if !crate::store::ENABLED {
                            found.push(item);
                        }
                    }
                    _ => stats.excluded += 1,
                }
            }
        }
        summary.skipped += stats.excluded;
    }
    summary.files = Arc::new(found);
    Ok(summary)
}

fn remove(local: &Path, item: &Candidate, now: SystemTime, age: Age) -> io::Result<()> {
    if !eligible_path(item.root, local, &item.path) {
        return Err(io::Error::other("Chemin hors périmètre"));
    }
    safe_directory(
        item.path
            .parent()
            .ok_or_else(|| io::Error::other("Parent manquant"))?,
    )?;
    let Some((current, file)) = inspect(item.root, &item.path, now, age, true)? else {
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

#[cfg(all(test, not(feature = "store")))]
pub fn clean(local: &Path, preview: &Preview, now: SystemTime) -> ResultSet {
    clean_checked(local, preview, now, |_| Some(false))
}

pub fn clean_checked(
    local: &Path,
    preview: &Preview,
    now: SystemTime,
    running: impl Fn(&str) -> Option<bool>,
) -> ResultSet {
    if crate::store::ENABLED {
        return ResultSet::failure("Nettoyage indisponible", crate::store::READ_ONLY);
    }
    if preview.count() != preview.files.len() {
        return ResultSet::failure(
            "Sélection incohérente",
            "Relancez l’estimation du nettoyage.",
        );
    }
    const PROCESS: [&str; TARGETS.len()] = [
        "",
        "msedge.exe",
        "chrome.exe",
        "brave.exe",
        "vivaldi.exe",
        "firefox.exe",
    ];
    let mut result = ResultSet::default();
    for (root, (_, title)) in TARGETS.iter().enumerate() {
        let expected = preview.stats[root].totals(preview.age).count;
        if expected == 0 {
            continue;
        }
        if root != 0 {
            let state = running(PROCESS[root]);
            if state != Some(false) {
                let reason = if state.is_some() {
                    "navigateur encore ouvert, y compris en arrière-plan"
                } else {
                    "impossible de vérifier si le navigateur est fermé"
                };
                result.push(Level::Warning,*title,format!("{expected} fichier(s) conservé(s) : {reason}. Fermez-le puis refaites une estimation."));
                continue;
            }
        }
        let before = crate::storage::available_space(local);
        let mut count = 0usize;
        let mut size = 0u64;
        let mut allocated = 0u64;
        for item in preview.files.iter().filter(|item| item.root == root) {
            if remove(local, item, now, preview.age).is_ok() {
                count += 1;
                size = size.saturating_add(item.bytes);
                allocated = allocated.saturating_add(item.allocated);
            }
        }
        let change = match before.zip(crate::storage::available_space(local)) {
            Some((b, a)) if a >= b => format!("+{}", bytes(a - b)),
            Some((b, a)) => format!("−{}", bytes(b - a)),
            None => "non mesurée".into(),
        };
        let omitted = expected.saturating_sub(count);
        result.push(if omitted==0 {Level::Ok} else {Level::Warning}, *title,
            format!("{count} supprimé(s) · {} de données, {} alloués. Ignorés (modifiés, occupés ou inaccessibles) : {omitted}. Variation d’espace libre du disque : {change} (toutes activités).", bytes(size),bytes(allocated)));
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        app::{App, Message, Page},
        model::Job,
    };

    fn fixture() -> (tempfile::TempDir, PathBuf, SystemTime, Preview) {
        let keep = tempfile::tempdir().unwrap();
        #[cfg(not(windows))]
        let root = keep.path().canonicalize().unwrap();
        #[cfg(windows)]
        let root = keep.path().to_path_buf();
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_750_000_000);
        let temp = root.join("Temp");
        fs::create_dir(&temp).unwrap();
        for (i, threshold) in Age::ALL.into_iter().enumerate() {
            for (name, delay) in [("before", 60), ("exact", 0)] {
                let path = temp.join(format!("{i}-{name}.tmp"));
                fs::write(&path, [0; 10]).unwrap();
                File::options()
                    .write(true)
                    .open(path)
                    .unwrap()
                    .set_modified(now - threshold.minimum() + Duration::from_secs(delay))
                    .unwrap();
            }
        }
        let snapshot = preview(&root, now).unwrap();
        (keep, root, now, snapshot)
    }

    #[test]
    fn exact_age_is_included_and_newer_files_are_not() {
        let (_keep, _, _, snapshot) = fixture();
        for (age, count) in Age::ALL.into_iter().zip([5, 3, 1]) {
            let total = snapshot.total(age);
            assert_eq!(total.count, count);
            assert_eq!(total.bytes, count as u64 * 10);
            assert_eq!(snapshot.stats[0].newer(age), 6 - count);
        }
        assert_eq!(
            snapshot.files.len(),
            if crate::store::ENABLED { 0 } else { 5 }
        );
    }

    fn render(app: &App) {
        let target = std::env::var_os("SENTINEL_UI_TEST_DIR").map(PathBuf::from);
        for (w, h) in [(880, 580), (1150, 900)] {
            let mut sim = iced_test::Simulator::with_size(
                iced::Settings::default(),
                iced::Size::new(w as f32, h as f32),
                app.view(),
            );
            assert_eq!(
                sim.find("Tout sélectionner").is_ok(),
                !crate::store::ENABLED
            );
            assert_eq!(sim.find("Nettoyer · 0 o").is_ok(), !crate::store::ENABLED);
            assert_eq!(sim.find("Tout corriger").is_ok(), !crate::store::ENABLED);
            for dark in [false, true] {
                let frame = sim.snapshot(&crate::ui::palette::theme(dark)).unwrap();
                if let Some(dir) = &target {
                    assert!(
                        frame
                            .matches_image(dir.join(format!("caches-{w}-{dark}")))
                            .unwrap()
                    );
                }
            }
        }
    }

    #[test]
    fn cache_filters_work_offline_with_no_store_mutation() {
        let (_keep, root, now, preview) = fixture();
        let mut app = App::default();
        let _ = app.update(Message::Go(Page::CACHE_PAGE));
        assert!(app.idle() && app.cleanup.is_none());
        app.busy = Some(Job::PreviewCleanup);
        let _ = app.update(Message::Completed(
            ResultSet {
                cleanup: Some(preview),
                ..Default::default()
            }
            .into(),
        ));
        assert!(app.entries.is_empty() && app.admin.is_none());
        app.last.get_mut(&Page::CACHE_PAGE).unwrap().when =
            time::OffsetDateTime::from_unix_timestamp(1_750_000_000).unwrap();
        if !crate::store::ENABLED {
            let _ = app.update(Message::CleanupAll(true));
            assert!(app.cleanup_enabled[0]);
        }
        let mut sim = iced_test::Simulator::with_size(
            iced::Settings::default(),
            iced::Size::new(880., 580.),
            app.view(),
        );
        sim.click("30 j · 30 o").unwrap();
        let msg = sim.into_messages().next().unwrap();
        assert!(matches!(msg, Message::CleanupAge(Age::Month)));
        assert_eq!(app.update(msg).units(), 0);
        assert!(!app.cleanup_enabled.into_iter().any(|v| v));
        assert_eq!(app.cleanup.as_ref().unwrap().count(), 3);
        assert_eq!(fs::read_dir(root.join("Temp")).unwrap().count(), 6);
        render(&app);
        if crate::store::ENABLED {
            let preview = app.cleanup.clone().unwrap();
            for msg in [
                Message::CleanupAll(true),
                Message::RequestCleanup,
                Message::Request(Job::Cleanup(preview.clone())),
            ] {
                let _ = app.update(msg);
                assert!(app.idle() && app.confirmation.is_none());
            }
            assert_eq!(
                clean_checked(&root, &preview, now, |_| panic!()).level(),
                Level::Error
            );
            assert_eq!(fs::read_dir(root.join("Temp")).unwrap().count(), 6);
        } else {
            let _ = app.update(Message::CleanupAll(true));
            let _ = app.update(Message::RequestCleanup);
            let Some(Job::Cleanup(plan)) = &app.confirmation else {
                panic!("no preview")
            };
            assert_eq!(
                (plan.age, plan.count(), plan.files.len()),
                (Age::Month, 3, 3)
            );
            // Simulate a clock rollback: recheck the selected age, not just seven days.
            clean_checked(&root, plan, now - Duration::from_secs(60), |_| Some(false));
            assert!(root.join("Temp/1-exact.tmp").exists());
            assert!(!root.join("Temp/2-exact.tmp").exists());
        }
    }
}
