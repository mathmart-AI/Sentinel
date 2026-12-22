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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub app_attempts: Vec<crate::winget::Attempt>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trace: Option<String>,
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
            app_attempts: result.app_attempts.clone(),
            version: Some(env!("CARGO_PKG_VERSION").into()),
            trace: result.trace.clone(),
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
        if let Some(version) = &self.version {
            message.push_str(&format!("Version · {version}\n"));
        }
        if let Some(trace) = &self.trace {
            message.push_str(&format!("Journal · {trace}\n"));
        }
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

fn files(dir: &Path, prefix: &str, suffix: &str) -> io::Result<Vec<PathBuf>> {
    safe_directory(dir)?;
    let mut list = Vec::new();
    for file in fs::read_dir(dir)? {
        let file = file?;
        let name = file.file_name();
        let Some(stamp) = name
            .to_str()
            .and_then(|n| n.strip_prefix(prefix))
            .and_then(|n| n.strip_suffix(suffix))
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
    Ok(files(dir, "bilan-", ".json")?
        .into_iter()
        .filter_map(|path| load(&path))
        .take(30)
        .collect())
}

/// Newest reports first. A search before reboot does not settle a driver
/// reboot request, even if Windows Update itself already reports "ready".
#[cfg(any(windows, test))]
pub fn reboot_review(
    items: &[Entry],
    boot: time::OffsetDateTime,
    now: time::OffsetDateTime,
) -> (bool, bool) {
    let mut checked_since_boot = false;
    for entry in items.iter().filter(|e| e.when <= now) {
        match entry.task.as_str() {
            "Recherche des mises à jour" => {
                checked_since_boot |= entry.when >= boot && entry.status < Level::Error;
            }
            "Tout mettre à jour" | "Installer la sélection" | "Installation des mises à jour" => {
                if entry.restart {
                    let pending = entry.when >= boot;
                    return (pending, !pending && !checked_since_boot);
                }
                break;
            }
            _ => {}
        }
    }
    (false, false)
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
    for file in files(dir, "bilan-", ".json")?
        .into_iter()
        .filter(|path| load(path).is_some())
        .skip(30)
    {
        fs::remove_file(file)?;
    }
    Ok(())
}

/// Append steps while work is running. An interrupted operation leaves its
/// last known stage, without an invented completion record.
pub struct Trace {
    file: fs::File,
    name: String,
    lines: usize,
    start: std::time::Instant,
}

impl Trace {
    pub fn start(dir: &Path, title: &str) -> io::Result<Self> {
        safe_directory(dir)?;
        let name = format!("operation-{}.log", dates::stamp(dates::local_now()));
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(dir.join(&name))?;
        writeln!(file, "Sentinel Maintenance · {name}")?;
        let mut this = Self {
            file,
            name,
            lines: 0,
            start: std::time::Instant::now(),
        };
        this.line(&format!("Début · v{} · {title}", env!("CARGO_PKG_VERSION")))?;
        for path in files(dir, "operation-", ".log")?
            .into_iter()
            .filter(|path| {
                let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                    return false;
                };
                let header = format!("Sentinel Maintenance · {name}\n");
                let mut first = vec![0; header.len()];
                fs::File::open(path)
                    .and_then(|mut f| f.read_exact(&mut first))
                    .is_ok()
                    && first == header.as_bytes()
            })
            .skip(30)
        {
            fs::remove_file(path)?;
        }
        Ok(this)
    }

    fn line(&mut self, message: &str) -> io::Result<()> {
        let single: String = message
            .chars()
            .filter(|c| !c.is_control())
            .take(240)
            .collect();
        let now = dates::local_now()
            .format(&time::format_description::well_known::Rfc3339)
            .map_err(io::Error::other)?;
        writeln!(self.file, "{now} · {single}")?;
        self.file.flush()
    }

    pub fn step(&mut self, message: &str) -> io::Result<()> {
        if self.lines < 400 {
            self.line(message)?;
        } else if self.lines == 400 {
            self.line("Limite de 400 étapes atteinte.")?;
        }
        self.lines += 1;
        Ok(())
    }

    pub fn finish(mut self, result: &ResultSet) -> io::Result<String> {
        self.line(&format!(
            "Fin · {} · {} résultats · redémarrage : {} · {} s",
            result.level().label(),
            result.findings.len(),
            if result.restart { "oui" } else { "non" },
            self.start.elapsed().as_secs()
        ))?;
        self.file.sync_all()?;
        Ok(self.name)
    }
}

#[test]
fn closing_sentinel_is_not_a_reboot_and_a_preboot_search_is_not_a_review() {
    let now = dates::local_now();
    let mut install = Entry::from_result("Tout mettre à jour", &ResultSet::default());
    install.when = now - time::Duration::minutes(10);
    install.restart = true;
    let mut search = Entry::from_result("Recherche des mises à jour", &ResultSet::default());
    search.when = now - time::Duration::minutes(8);
    let mut log = [search, install];
    assert_eq!(
        reboot_review(&log, now - time::Duration::hours(2), now),
        (true, false)
    );
    let boot = now - time::Duration::minutes(5);
    assert_eq!(reboot_review(&log, boot, now), (false, true));
    log[0].when = now;
    assert_eq!(reboot_review(&log, boot, now), (false, false));
    log[0].status = Level::Error;
    assert_eq!(reboot_review(&log, boot, now), (false, true));
    log[1].when = now + time::Duration::days(1);
    assert_eq!(reboot_review(&log, boot, now), (false, false));
}
