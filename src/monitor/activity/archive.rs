//! Only fixed-name 15-minute records in our private LocalAppData subdirectory.
//! Replacing an entire small record avoids ever writing through an existing link.
use super::*;
use crate::cleanup::{is_link, safe_directory};
use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

const LIMIT: u64 = 128 * 1024;
const FOLDER: &str = "Activite-v1";
const MAX_FILES: usize = (WEEK / SLOT) as usize;

#[derive(Debug, Default, Clone)]
pub struct Loaded {
    pub journal: Journal,
    pub incomplete: bool,
}

fn path(root: &Path, start: i64) -> PathBuf {
    // A circular set of slots also bounds the number of records after a clock jump.
    root.join(format!(
        "periode-{:03}.json",
        start.div_euclid(SLOT).rem_euclid(MAX_FILES as i64)
    ))
}

fn folder(local: &Path, create: bool) -> io::Result<PathBuf> {
    let dir = if create {
        crate::history::directory(local)?
    } else {
        local.join("SentinelMaintenance")
    };
    let root = dir.join(FOLDER);
    if create {
        match fs::create_dir(&root) {
            Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e),
            _ => {}
        }
    }
    safe_directory(&root)?;
    Ok(root)
}
fn invalid() -> io::Error {
    io::Error::other("Historique de mesures invalide")
}

fn validate(meta: &fs::Metadata) -> io::Result<()> {
    if is_link(meta) || !meta.is_file() || meta.len() > LIMIT {
        return Err(invalid());
    }
    Ok(())
}

fn sane(b: &Bucket) -> bool {
    let ms = b.elapsed_ms;
    b.start >= 0
        && b.start <= 253402300799
        && b.start == slot(b.start)
        && (b.start..b.start + SLOT).contains(&b.last)
        && ms <= SLOT as u64 * 1000 + MAX_GAP_MS
        && b.heat.iter().all(|h| {
            if h.count == 0 {
                *h == Heat::default()
            } else {
                h.count <= 1000
                    && (b.start..=b.last).contains(&h.peak_at)
                    && (1.0..=150.0).contains(&h.peak)
                    && h.mean().is_some_and(|t| t >= 1.0 && t <= h.peak + 0.001)
            }
        })
        && b.apps.len() <= MAX_APPS
        && b.apps.iter().all(|(key, a)| {
            valid_name(&a.name)
                && key == &a.name.to_lowercase()
                && a.ram_ms <= ms
                && a.cpu_ms <= ms
                && a.gpu_ms <= ms
                && (0.0..=100.0).contains(&a.gpu_peak)
                && (0.0..=a.gpu_peak * a.gpu_ms as f64 + 0.001).contains(&a.gpu_area)
                && (0.0..=100.0).contains(&a.cpu_peak)
                && (0.0..=a.cpu_peak * a.cpu_ms as f64 + 0.001).contains(&a.cpu_area)
                && (0.0..=a.ram_peak as f64 * a.ram_ms as f64 * 1.00001).contains(&a.ram_area)
        })
}

fn read_record(p: &Path) -> io::Result<Bucket> {
    validate(&fs::symlink_metadata(p)?)?;
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(::windows::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT.0);
    }
    let file = options.open(p)?;
    validate(&file.metadata()?)?;
    let mut buf = Vec::new();
    file.take(LIMIT + 1).read_to_end(&mut buf)?;
    if buf.len() as u64 > LIMIT {
        return Err(invalid());
    }
    let b: Bucket = serde_json::from_slice(&buf)?;
    if !sane(&b) {
        return Err(invalid());
    }
    Ok(b)
}

pub fn save(local: &Path, b: &Bucket) -> io::Result<()> {
    if !sane(b) {
        return Err(invalid());
    }
    let bytes = serde_json::to_vec(b)?;
    if bytes.len() as u64 > LIMIT {
        return Err(invalid());
    }
    let dir = folder(local, true)?;
    let p = path(&dir, b.start);
    match fs::symlink_metadata(&p) {
        Ok(meta) => validate(&meta)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let mut tmp = tempfile::NamedTempFile::new_in(&dir)?;
    tmp.write_all(&bytes)?;
    tmp.flush()?;
    safe_directory(&dir)?;
    tmp.persist(&p).map_err(|e| e.error)?;
    Ok(())
}

pub fn load(local: &Path, now: i64) -> io::Result<Loaded> {
    let dir = match folder(local, false) {
        Ok(root) => root,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Loaded::default()),
        Err(e) => return Err(e),
    };
    let mut loaded = Loaded::default();
    for i in 0..MAX_FILES {
        let p = path(&dir, i as i64 * SLOT);
        match read_record(&p) {
            Ok(b) if path(&dir, b.start) != p => loaded.incomplete = true,
            Ok(b) if b.start <= now - WEEK => {
                if fs::remove_file(p).is_err() {
                    loaded.incomplete = true
                }
            }
            Ok(b) if b.last <= now => {
                loaded.journal.buckets.insert(b.start, b);
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            _ => loaded.incomplete = true,
        }
    }
    Ok(loaded)
}

pub fn clear(local: &Path) -> io::Result<()> {
    let dir = match folder(local, false) {
        Ok(root) => root,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    let mut incomplete = false;
    for i in 0..MAX_FILES {
        let p = path(&dir, i as i64 * SLOT);
        match fs::symlink_metadata(&p) {
            Ok(meta) if meta.is_file() && !is_link(&meta) => {
                if fs::remove_file(p).is_err() {
                    incomplete = true;
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            _ => incomplete = true,
        }
    }
    if incomplete { Err(invalid()) } else { Ok(()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const T: i64 = 1_800_000_000;
    fn record() -> Bucket {
        let mut b = Bucket::new(T);
        b.temperatures(
            Temperatures {
                disk: Some(45.),
                ..Default::default()
            },
            T,
        );
        b
    }
    #[test]
    fn ring_round_trip_and_clear_preserves_unrelated_files() {
        let local = tempfile::tempdir().unwrap();
        #[cfg(unix)]
        let base = &local.path().canonicalize().unwrap();
        #[cfg(not(unix))]
        let base = local.path();
        assert!(load(base, T).unwrap().journal.buckets.is_empty());
        assert!(!base.join("SentinelMaintenance").exists());
        let mut b = record();
        save(base, &b).unwrap();
        b.temperatures(
            Temperatures {
                cpu: Some(67.),
                ..Default::default()
            },
            T + 5,
        );
        save(base, &b).unwrap();
        let dir = folder(base, false).unwrap();
        fs::write(dir.join("notes.txt"), b"keep").unwrap();
        assert_eq!(load(base, T + 10).unwrap().journal.buckets[&T], b);
        assert!(load(base, T - 1).unwrap().incomplete);
        assert!(load(base, T + WEEK).unwrap().journal.buckets.is_empty());
        assert!(!path(&dir, T).exists());
        save(base, &b).unwrap();
        clear(base).unwrap();
        assert!(!path(&dir, T).exists());
        assert_eq!(fs::read(dir.join("notes.txt")).unwrap(), b"keep");
        assert_eq!(path(&dir, T), path(&dir, T + WEEK));
    }
    #[test]
    fn corrupt_oversized_and_untrusted_records_do_not_become_measurements() {
        let local = tempfile::tempdir().unwrap();
        #[cfg(unix)]
        let base = &local.path().canonicalize().unwrap();
        #[cfg(not(unix))]
        let base = local.path();
        let dir = folder(base, true).unwrap();
        let p = path(&dir, T);
        for data in [vec![0u8; LIMIT as usize + 1], b"mauvais".to_vec()] {
            fs::write(&p, data).unwrap();
            let loaded = load(base, T + 5).unwrap();
            assert!(loaded.incomplete && loaded.journal.buckets.is_empty());
        }
        let mut b = record();
        b.heat[2].peak_at = T - 1;
        assert!(save(base, &b).is_err());
        b.heat[2].peak_at = T;
        b.apps.insert(
            "jeu.exe".into(),
            Totals {
                name: r"C:\private\jeu.exe".into(),
                ..Default::default()
            },
        );
        assert!(save(base, &b).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn refuses_redirected_history_and_never_touches_other_files() {
        use std::os::unix::fs::symlink;
        let local = tempfile::tempdir().unwrap();
        #[cfg(unix)]
        let base = &local.path().canonicalize().unwrap();
        #[cfg(not(unix))]
        let base = local.path();
        let dir = folder(base, true).unwrap();
        let target = base.join("private.txt");
        fs::write(&target, b"keep").unwrap();
        symlink(&target, path(&dir, T)).unwrap();
        assert!(save(base, &record()).is_err());
        assert!(load(base, T).unwrap().incomplete);
        assert!(clear(base).is_err());
        assert_eq!(fs::read(&target).unwrap(), b"keep");
        let other = tempfile::tempdir().unwrap();
        let root = crate::history::directory(&other.path().canonicalize().unwrap()).unwrap();
        symlink(&dir, root.join(FOLDER)).unwrap();
        assert!(save(other.path(), &record()).is_err());
        assert!(load(other.path(), T).is_err());
        assert!(clear(other.path()).is_err());
    }
}
