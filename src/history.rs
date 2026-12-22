use crate::dates;
use crate::{
    cleanup::{is_link, safe_directory},
    model::{Finding, Level, ResultSet},
};
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entry {
    #[serde(with = "time::serde::rfc3339")]
    pub when: time::OffsetDateTime,
    pub task: String,
    pub status: Level,
    pub restart: bool,
    pub details: Vec<Finding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub health: Option<crate::health::Health>,
}

impl Entry {
    pub fn from_result(task: &str, result: &ResultSet) -> Self {
        Self {
            when: dates::local_now(),
            task: task.into(),
            status: result.level(),
            restart: result.restart,
            details: result.findings.clone(),
            health: result.health.clone(),
        }
    }

    pub fn text(&self) -> String {
        let mut message = format!(
            "Sentinel · {} · {}\n{}\n",
            self.task,
            dates::timestamp(self.when),
            self.status.label()
        );
        if self.restart {
            message.push_str("Redémarrage demandé par Windows.\n");
        }
        if let Some(h) = &self.health {
            message.push_str(&h.description());
            message.push('\n');
        }
        for f in &self.details {
            message.push_str(&format!(
                "\n[{}] {}\n{}\n",
                f.level.label(),
                f.title,
                f.detail
            ));
        }
        message
    }
}

pub fn directory(local: &Path) -> io::Result<PathBuf> {
    safe_directory(local)?;
    let dir = local.join("SentinelMaintenance");
    match fs::create_dir(&dir) {
        Ok(_) => (),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
        Err(e) => return Err(e),
    }
    safe_directory(&dir)?;
    Ok(dir)
}

const LIMIT: u64 = 512 * 1024;

fn reports(dir: &Path) -> io::Result<Vec<PathBuf>> {
    safe_directory(dir)?;
    let mut list = Vec::new();
    for file in fs::read_dir(dir)? {
        let file = file?;
        let name = file.file_name();
        let Some(stamp) = name
            .to_str()
            .and_then(|n| n.strip_prefix("bilan-"))
            .and_then(|n| n.strip_suffix(".json"))
        else {
            continue;
        };
        if stamp.len() != 23 || !stamp.bytes().all(|n| n.is_ascii_digit()) {
            continue;
        }
        let meta = fs::symlink_metadata(file.path())?;
        if meta.is_file() && !is_link(&meta) && meta.len() <= LIMIT {
            list.push(file.path());
        }
    }
    list.sort_unstable_by(|a, b| b.cmp(a));
    Ok(list)
}

fn load(file: &Path) -> Option<Entry> {
    let mut buf = Vec::new();
    fs::File::open(file)
        .ok()?
        .take(LIMIT + 1)
        .read_to_end(&mut buf)
        .ok()?;
    if buf.len() as u64 > LIMIT {
        return None;
    }
    let entry: Entry = serde_json::from_slice(&buf).ok()?;
    let expected = format!("bilan-{}.json", dates::stamp(entry.when));
    (file.file_name()? == std::ffi::OsStr::new(&expected)).then_some(entry)
}

pub fn read(dir: &Path) -> io::Result<Vec<Entry>> {
    Ok(reports(dir)?
        .into_iter()
        .filter_map(|path| load(&path))
        .take(30)
        .collect())
}

pub fn record(dir: &Path, entry: &Entry) -> io::Result<()> {
    safe_directory(dir)?;
    let buf = serde_json::to_vec_pretty(entry)?;
    if buf.len() as u64 > LIMIT {
        return Err(io::Error::other("Rapport trop volumineux"));
    }
    let path = dir.join(format!("bilan-{}.json", dates::stamp(entry.when)));
    let mut stream = OpenOptions::new().create_new(true).write(true).open(path)?;
    stream.write_all(&buf)?;
    stream.sync_all()?;
    drop(stream);
    // Retention is limited to previously generated Sentinel reports.
    for file in reports(dir)?
        .into_iter()
        .filter(|path| load(path).is_some())
        .skip(30)
    {
        fs::remove_file(file)?;
    }
    Ok(())
}
