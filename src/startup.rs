//! Data shown only in the interactive account. Do not serialize paths,
//! commands or registry value names to operation logs or the UAC worker.
use sha2::{Digest, Sha256};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Source {
    Account,
    Machine,
    Machine32,
    Once,
    Policy,
    Folder,
    CommonFolder,
    Task,
    Service,
}

impl Source {
    pub fn label(self) -> &'static str {
        match self {
            Self::Account => "Mon compte · Run",
            Self::Machine => "Tous les comptes · Run",
            Self::Machine32 => "Tous les comptes · Run 32 bits",
            Self::Once => "RunOnce · une fois",
            Self::Policy => "Stratégie Windows",
            Self::Folder => "Dossier personnel",
            Self::CommonFolder => "Dossier commun",
            Self::Task => "Tâche planifiée",
            Self::Service => "Service automatique",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum State {
    Enabled,
    Disabled,
    Unknown,
}
impl State {
    pub fn label(self) -> &'static str {
        match self {
            Self::Enabled => "Activé",
            Self::Disabled => "Désactivé",
            Self::Unknown => "État non vérifié",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Change {
    pub name: String,
    // Identity of the exact Run value, publisher and pre-change state.
    pub stamp: [u8; 32],
    pub restore: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Metrics {
    pub memory: Option<u64>,
    pub boot_ms: Option<u32>,
}

#[derive(Clone, Debug)]
pub struct Item {
    pub name: String,
    pub source: Source,
    pub target: String,
    pub state: State,
    pub publisher: Option<String>,
    pub review: Option<&'static str>,
    pub detail: Option<&'static str>,
    pub metrics: Metrics,
    pub change: Option<Change>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Filter {
    #[default]
    All,
    Review,
    Compatible,
    Measured,
}

impl Item {
    pub fn matches(&self, filter: Filter, query: &str) -> bool {
        let show = match filter {
            Filter::All => true,
            Filter::Review => self.review.is_some(),
            Filter::Compatible => self.change.is_some(),
            Filter::Measured => self.metrics.boot_ms.is_some() || self.metrics.memory.is_some(),
        };
        let term = query.trim().to_lowercase();
        show && (term.is_empty()
            || [
                self.name.as_str(),
                self.target.as_str(),
                self.source.label(),
                self.state.label(),
                self.publisher.as_deref().unwrap_or_default(),
                self.detail.unwrap_or_default(),
                self.review.unwrap_or_default(),
            ]
            .iter()
            .any(|s| s.to_lowercase().contains(&term)))
    }
}

#[derive(Clone, Debug, Default)]
pub struct Report {
    pub items: Vec<Item>,
    pub notes: Vec<&'static str>,
}

impl Report {
    #[cfg(not(feature = "store"))]
    pub fn restorable(&self) -> impl Iterator<Item = (&Item, &Change)> {
        self.items.iter().filter_map(|item| {
            let change = item.change.as_ref()?;
            (change.restore && self.permits(change)).then_some((item, change))
        })
    }

    pub fn mark_active(&mut self, files: &std::collections::HashSet<String>) -> usize {
        let mut count = 0;
        for item in &mut self.items {
            if fixed_path(&item.target) && files.contains(&item.target.to_lowercase()) {
                item.review = Some(ACTIVE);
                item.change = None;
                count += 1;
            }
        }
        count
    }
    pub fn permits(&self, change: &Change) -> bool {
        self.items
            .iter()
            .filter(|i| {
                i.source == Source::Account
                    && i.review.is_none()
                    && i.change.as_ref() == Some(change)
                    && i.name == change.name
                    && i.state
                        == if change.restore {
                            State::Disabled
                        } else {
                            State::Enabled
                        }
            })
            .count()
            == 1
    }
    pub fn sort(&mut self, measured: &HashMap<String, Metrics>) {
        use std::cmp::Reverse;
        for row in &mut self.items {
            if let Some(key) = metric_key(&row.target)
                && let Some(data) = measured.get(&key)
            {
                row.metrics = data.clone();
            }
        }
        self.items.sort_by_cached_key(|i| {
            (
                i.review != Some(ACTIVE),
                i.review.is_none(),
                i.change.is_none(),
                Reverse(i.metrics.boot_ms),
                Reverse(i.metrics.memory),
                i.source == Source::Service,
                i.name.to_lowercase(),
            )
        });
    }
    pub fn partial(&mut self, note: &'static str) {
        if !self.notes.contains(&note) {
            self.notes.push(note);
        }
    }
}

pub const ACTIVE: &str =
    "Chemin associé à une menace active dans Defender · consultez Sécurité Windows";

pub fn threat_file(resource: &str) -> Option<String> {
    let resource = resource.to_lowercase();
    let path = resource.strip_prefix("file:_")?;
    (fixed_path(path) && !path.contains(['|', '"', '<', '>', '*', '?'])).then(|| path.to_owned())
}

pub fn clean(value: &str, limit: usize) -> String {
    value
        .chars()
        .filter(|c| !c.is_control() && !matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
        .take(limit)
        .collect()
}

// Never guess a path from a shell command or display its arguments.
pub fn executable(command: &str) -> Option<&str> {
    let v = command.trim();
    let path = if let Some(rest) = v.strip_prefix('"') {
        let (p, tail) = rest.split_once('"')?;
        if !tail.is_empty() && !tail.starts_with(char::is_whitespace) {
            return None;
        }
        p
    } else {
        v.split_whitespace().next()?
    };
    (path.len() <= 1024
        && path.to_ascii_lowercase().ends_with(".exe")
        && !path.contains(['"', '<', '>', '|', '?', '*'])
        && clean(path, 1024) == path)
        .then_some(path)
}

pub fn fixed_path(path: &str) -> bool {
    let b = path.as_bytes();
    b.len() > 3
        && b[0].is_ascii_alphabetic()
        && b[1..3] == *b":\\"
        && !path[3..].contains([':', '/', '%'])
        && path[3..]
            .split('\\')
            .all(|c| !c.is_empty() && !c.ends_with(['.', ' ']) && !c.chars().any(char::is_control))
}

fn basename(path: &str) -> &str {
    path.rsplit('\\').next().unwrap_or_default()
}

pub fn metric_key(path: &str) -> Option<String> {
    let key = path.to_lowercase();
    (fixed_path(path)
        && key.ends_with(".exe")
        && !matches!(
            basename(&key),
            "svchost.exe"
                | "taskhostw.exe"
                | "explorer.exe"
                | "dllhost.exe"
                | "rundll32.exe"
                | "cmd.exe"
                | "powershell.exe"
                | "pwsh.exe"
                | "wscript.exe"
                | "cscript.exe"
                | "mshta.exe"
                | "conhost.exe"
                | "update.exe"
        ))
    .then_some(key)
}

pub fn signal(path: &str) -> Option<&'static str> {
    let s = path.to_lowercase();
    if s.starts_with(r"\\") || s.starts_with("//") {
        Some("Emplacement réseau ou spécial · non ouvert")
    } else if [
        r"\temp\",
        r"\tmp\",
        r"\downloads\",
        r"\téléchargements\",
        r"\$recycle.bin\",
    ]
    .iter()
    .any(|p| s.contains(p))
    {
        Some("Dossier temporaire, de téléchargement ou corbeille")
    } else if matches!(
        basename(&s),
        "cmd.exe"
            | "powershell.exe"
            | "pwsh.exe"
            | "wscript.exe"
            | "cscript.exe"
            | "mshta.exe"
            | "rundll32.exe"
            | "regsvr32.exe"
    ) || [".vbs", ".js", ".cmd", ".bat", ".ps1", ".hta"]
        .iter()
        .any(|p| s.ends_with(p))
    {
        Some("Script ou lanceur indirect · vérifiez son origine")
    } else {
        None
    }
}

pub fn identity(parts: &[&[u8]]) -> [u8; 32] {
    let mut sha = Sha256::new();
    for p in parts {
        sha.update((p.len() as u64).to_le_bytes());
        sha.update(p);
    }
    sha.finalize().into()
}

// Positive list only, not a blacklist of known security products. No
// generic executables, helpers with arbitrary arguments or Windows agents.
pub fn personal_app(name: &str, path: &str, publisher: &str) -> bool {
    if !fixed_path(path) || signal(path).is_some() {
        return false;
    }
    let file = path.to_ascii_lowercase();
    matches!(
        (
            name.to_ascii_lowercase().as_str(),
            basename(&file),
            publisher
        ),
        (
            "steam",
            "steam.exe",
            "Valve Corp." | "Valve Corp" | "Valve Corporation"
        ) | ("spotify", "spotify.exe", "Spotify AB")
            | (
                "lghub",
                "lghub.exe" | "lghub_system_tray.exe",
                "Logitech Inc" | "Logitech Inc."
            )
            | (
                "opera gx browser assistant" | "opera browser assistant",
                "browser_assistant.exe",
                "Opera Norway AS" | "Opera Norway AS."
            )
            | (
                "adobe acrobat synchronizer",
                "adobecollabsync.exe",
                "Adobe Inc." | "Adobe Systems Incorporated"
            )
            | (
                "skype for desktop",
                "skype.exe",
                "Microsoft Corporation" | "Skype Software Sarl"
            )
            | (
                "epicgameslauncher",
                "epicgameslauncher.exe",
                "Epic Games, Inc." | "Epic Games Inc."
            )
            | (
                "zoom" | "zoom meetings",
                "zoom.exe",
                "Zoom Video Communications, Inc." | "Zoom Communications, Inc."
            )
            | (
                "battle.net",
                "battle.net.exe",
                "Blizzard Entertainment, Inc."
            )
            | ("ubisoft connect", "upc.exe", "Ubisoft Entertainment")
            | (
                "telegramdesktop",
                "telegram.exe",
                "Telegram FZ-LLC" | "Telegram Messenger LLP"
            )
            | ("onedrive", "onedrive.exe", "Microsoft Corporation")
            | ("dropbox", "dropbox.exe", "Dropbox, Inc.")
    )
}
