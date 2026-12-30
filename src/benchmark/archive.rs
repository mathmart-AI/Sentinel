//! Fixed, bounded, per-user file, never opened by the privileged worker.
//! Read the current revision before replacing it. A corrupt or newer journal
//! must not be overwritten with an empty one.
use super::*;
use crate::cleanup::{is_link, safe_directory};
use std::{
    fs,
    io::{self, Read, Write},
    path::Path,
};

// The 6.5 reader rejects unknown fields: never replace its only journal.
const FILE: &str = "benchmark-v2.json";
const LEGACY: &str = "benchmark-v1.json";
const LIMIT: u64 = 128 * 1024;

fn invalid() -> io::Error {
    io::Error::other("Historique de benchmark illisible ou incohérent")
}

fn validate(m: &fs::Metadata) -> io::Result<()> {
    if !m.is_file() || is_link(m) || m.len() > LIMIT {
        return Err(invalid());
    }
    Ok(())
}

impl Journal {
    fn valid(&self) -> bool {
        self.runs.len() <= MAX_RUNS
            && self.recovery_valid()
            && self.changes.len() <= MAX_RUNS
            && self
                .runs
                .windows(2)
                .all(|w| w[0].report.when < w[1].report.when)
            && self.changes.windows(2).all(|w| w[0].when < w[1].when)
            && self.changes.iter().all(|c| {
                c.when.valid()
                    && c.changed.contains(&true)
                    && self.runs.first().is_some_and(|r| r.report.when < c.when)
            })
            && self
                .reference
                .is_none_or(|_| self.find(self.reference).is_some())
            && self.after.is_none_or(|b| {
                self.reference.is_some_and(|a| a < b) && self.find(Some(b)).is_some()
            })
            && self.runs.iter().all(|r| {
                let c = &r.context;
                r.report.complete()
                    && c.load.is_none_or(|n| n <= 100)
                    && [
                        &c.build,
                        &c.cpu,
                        &c.memory,
                        &c.disk,
                        &c.graphics,
                        &c.drivers,
                        &c.scheme,
                    ]
                    .into_iter()
                    .flatten()
                    .all(|s| {
                        !s.trim().is_empty() && s.len() <= 192 && !s.chars().any(char::is_control)
                    })
            })
    }

    pub fn load(dir: &Path) -> io::Result<Self> {
        safe_directory(dir)?;
        let mut p = dir.join(FILE);
        match fs::symlink_metadata(&p) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                p = dir.join(LEGACY);
                match fs::symlink_metadata(&p) {
                    Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
                    meta => validate(&meta?)?,
                }
            }
            meta => validate(&meta?)?,
        }
        let mut opts = fs::OpenOptions::new();
        opts.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            opts.custom_flags(
                ::windows::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT.0,
            );
        }
        let file = opts.open(p)?;
        validate(&file.metadata()?)?;
        let mut buf = Vec::new();
        file.take(LIMIT + 1).read_to_end(&mut buf)?;
        if buf.len() as u64 > LIMIT {
            return Err(invalid());
        }
        let book: Self = serde_json::from_slice(&buf).map_err(|_| invalid())?;
        if !book.valid() {
            return Err(invalid());
        }
        Ok(book)
    }

    pub fn save(&self, dir: &Path, before: &Self) -> io::Result<()> {
        if !self.valid() {
            return Err(invalid());
        }
        let bytes = serde_json::to_vec(self)?;
        if bytes.len() as u64 > LIMIT {
            return Err(invalid());
        }
        safe_directory(dir)?;
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        tmp.write_all(&bytes)?;
        tmp.as_file().sync_all()?;
        if Self::load(dir)? != *before {
            return Err(io::Error::other(
                "Historique modifié depuis la lecture. Rouvrez Sentinel.",
            ));
        }
        tmp.persist(dir.join(FILE)).map_err(|e| e.error)?;
        Ok(())
    }
}
