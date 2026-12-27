//! A volatile timeline: normalized instants, never raw event text. Linking
//! independent observations must not imply a causal relationship.
use crate::{
    diagnostics::{Channel, Record},
    history::Entry,
    model::Level,
};
use std::sync::Arc;
use time::{Duration, OffsetDateTime, UtcOffset};

#[cfg(test)]
mod tests;

pub const PAGE: usize = 15;
pub const LIMIT: usize = 256;

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Span {
    Day,
    ThreeDays,
    #[default]
    Week,
}

impl Span {
    pub const ALL: [Self; 3] = [Self::Day, Self::ThreeDays, Self::Week];
    pub fn label(self) -> &'static str {
        match self {
            Self::Day => "24 h",
            Self::ThreeDays => "3 jours",
            Self::Week => "7 jours",
        }
    }
    fn length(self) -> Duration {
        Duration::days(match self {
            Self::Day => 1,
            Self::ThreeDays => 3,
            Self::Week => 7,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Topic {
    Windows,
    Updates,
    Devices,
    Profiles,
    Storage,
    Other,
}

impl Topic {
    pub const ALL: [Self; 6] = [
        Self::Windows,
        Self::Updates,
        Self::Devices,
        Self::Profiles,
        Self::Storage,
        Self::Other,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Windows => "Windows",
            Self::Updates => "Mises à jour",
            Self::Devices => "Pilotes",
            Self::Profiles => "Profils",
            Self::Storage => "Stockage",
            Self::Other => "Autres",
        }
    }
    fn of_report(s: &str) -> Self {
        match s {
            "Recherche des mises à jour"
            | "Installer la sélection"
            | "Installation des mises à jour"
            | "Mise à jour des applications"
            | "Tout mettre à jour"
            | "Version de Sentinel"
            | "Mettre à jour Sentinel"
            | "Télécharger Sentinel" => Self::Updates,
            "Inventaire des périphériques" => Self::Devices,
            "Lecture des profils"
            | "Jeu"
            | "Jeu compétitif"
            | "Bureau léger"
            | "Jeu + capture"
            | "Équilibré"
            | "Autonomie"
            | "Restaurer"
            | "Session de jeu temporaire" => Self::Profiles,
            "Nettoyage des fichiers temporaires"
            | "Estimation du nettoyage"
            | "Optimisation du disque système"
            | "Analyse de fragmentation"
            | "Vérification du volume Windows"
            | "Nettoyage des composants remplacés" => Self::Storage,
            "Vérification de Windows" | "Journaux Windows · 7 jours" | "Réparation de Windows" => {
                Self::Windows
            }
            _ => Self::Other,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Log {
    System,
    Apps,
    Updates,
    Pnp,
}

impl Log {
    pub const ALL: [Self; 4] = [Self::System, Self::Apps, Self::Updates, Self::Pnp];
    pub fn label(self) -> &'static str {
        match self {
            Self::System => "Système",
            Self::Apps => "Application",
            Self::Updates => "Windows Update",
            Self::Pnp => "Configuration PnP",
        }
    }
    pub fn path(self) -> &'static str {
        match self {
            Self::System => Channel::System.path(),
            Self::Apps => Channel::Applications.path(),
            Self::Updates => Channel::Updates.path(),
            Self::Pnp => "Microsoft-Windows-Kernel-PnP/Configuration",
        }
    }
    pub fn filter(self) -> &'static str {
        match self {
            Self::System => "Level=1 or Level=2 or Level=3",
            Self::Apps => "Level=1 or Level=2",
            Self::Updates | Self::Pnp => "Level=1 or Level=2 or Level=3 or Level=4",
        }
    }
    fn topic(self, provider: &str) -> Topic {
        match self {
            Self::Updates => Topic::Updates,
            Self::Pnp => Topic::Devices,
            Self::System => match provider.to_ascii_lowercase().as_str() {
                "microsoft-windows-windowsupdateclient" => Topic::Updates,
                "microsoft-windows-kernel-pnp"
                | "microsoft-windows-userpnp"
                | "display"
                | "microsoft-windows-driverframeworks-usermode" => Topic::Devices,
                "disk" | "ntfs" | "microsoft-windows-ntfs" | "stornvme" | "storahci" | "volmgr" => {
                    Topic::Storage
                }
                _ => Topic::Windows,
            },
            Self::Apps => Topic::Windows,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Measurement {
    pub when: OffsetDateTime,
    pub size: u64,
    pub files: u32,
    pub partial: bool,
    pub before: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct Observation {
    pub at: OffsetDateTime,
    pub level: Level,
    pub topic: Topic,
    pub log: Log,
    pub id: u16,
    pub provider: String,
}

#[derive(Default, Debug)]
pub struct Events {
    pub records: Vec<Observation>,
    pub missing: Vec<Log>,
    pub truncated: Vec<Log>,
    pub ignored: usize,
}

impl Events {
    pub fn collect(now: OffsetDateTime, mut read: impl FnMut(Log) -> Option<Vec<Record>>) -> Self {
        let mut batch = Self::default();
        for log in Log::ALL {
            let Some(data) = read(log) else {
                batch.missing.push(log);
                continue;
            };
            if data.len() > LIMIT {
                batch.truncated.push(log);
            }
            for event in data.into_iter().take(LIMIT) {
                if event.when > now || event.when < now - Duration::days(7) {
                    batch.ignored += 1;
                    continue;
                }
                let topic = log.topic(&event.provider);
                let level = match event.level {
                    1 => Level::Critical,
                    2 => Level::Error,
                    3 => Level::Warning,
                    _ => Level::Info,
                };
                let provider =
                    if event.provider.len() <= 160 && crate::apps::safe_text(&event.provider) {
                        event.provider
                    } else {
                        "Source non affichée".to_string()
                    };
                batch.records.push(Observation {
                    at: event.when,
                    log,
                    topic,
                    level,
                    id: event.id,
                    provider,
                });
            }
        }
        batch
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Origin<'a> {
    Report(usize, &'a Entry),
    Event(&'a Observation),
    Space(&'a Measurement),
}

#[derive(Clone, Copy, Debug)]
pub struct Row<'a> {
    pub when: OffsetDateTime,
    pub level: Level,
    pub topic: Topic,
    pub origin: Origin<'a>,
}

#[derive(Clone, Debug)]
pub enum Action {
    Toggle,
    Span(Span),
    Filter(Option<Topic>),
    Warnings(bool),
    Around(Option<OffsetDateTime>),
    Page(usize),
    Preview,
    Fetch,
    Received(Option<Arc<Events>>),
}

#[derive(Default)]
pub struct Timeline {
    pub open: bool,
    pub span: Span,
    pub filter: Option<Topic>,
    pub warnings: bool,
    pub around: Option<OffsetDateTime>,
    pub page: usize,
    pub loaded: Option<Arc<Events>>,
    pub reading: bool,
    pub failed: bool,
    pub read_at: Option<OffsetDateTime>,
    storage: std::collections::VecDeque<Measurement>,
}

pub struct Window<'a> {
    pub start: OffsetDateTime,
    pub end: OffsetDateTime,
    pub rows: Vec<Row<'a>>,
    pub page: usize,
}

impl Timeline {
    pub fn remember_scan(
        &mut self,
        tree: &crate::storage::Tree,
        changes: Option<&crate::storage::Difference>,
    ) {
        if let Some(node) = tree.nodes.first() {
            if tree.skipped.cancelled {
                return;
            }
            let item = Measurement {
                when: tree.at.into(),
                size: node.size.bytes,
                files: node.size.files,
                partial: tree.skipped.partial() || changes.is_some_and(|c| c.partial),
                before: changes.map(|c| c.total_before.bytes),
            };
            self.storage.push_front(item);
            self.storage.truncate(30);
        }
    }

    pub fn window<'a>(&'a self, reports: &'a [Entry], now: OffsetDateTime) -> Window<'a> {
        let mut start = now - self.span.length();
        let mut end = now;
        if let Some(at) = self.around {
            start = start.max(at.saturating_sub(Duration::minutes(30)));
            end = end.min(at.saturating_add(Duration::minutes(30)));
        }
        let mut rows = Vec::new();
        let mut append = |when, topic, level, origin| {
            if (start..=end).contains(&when)
                && self.filter.is_none_or(|t| t == topic)
                && (!self.warnings || level >= Level::Warning)
            {
                rows.push(Row {
                    when,
                    level,
                    topic,
                    origin,
                });
            }
        };
        for (index, r) in reports.iter().take(30).enumerate() {
            append(
                r.when,
                Topic::of_report(&r.task),
                r.status,
                Origin::Report(index, r),
            );
        }
        for r in &self.storage {
            append(
                r.when,
                Topic::Storage,
                if r.partial {
                    Level::Warning
                } else {
                    Level::Info
                },
                Origin::Space(r),
            );
        }
        if let Some(events) = self.loaded.as_ref() {
            for r in &events.records {
                append(r.at, r.topic, r.level, Origin::Event(r));
            }
        }
        rows.sort_by_key(|r| std::cmp::Reverse(r.when));
        let page = self.page.min(rows.len().saturating_sub(1) / PAGE);
        Window {
            start,
            end,
            rows,
            page,
        }
    }

    pub fn update(&mut self, a: Action) -> iced::Task<crate::app::Message> {
        use Action::*;
        self.page = 0;
        match a {
            Toggle => self.open = !self.open,
            Span(choice) => {
                self.around = None;
                self.span = choice;
            }
            Around(at) => {
                self.around = at;
                self.filter = None;
                self.warnings = false;
            }
            Filter(t) => self.filter = t,
            Warnings(flag) => self.warnings = flag,
            Page(n) => self.page = n,
            Fetch if !self.reading => {
                self.around = None;
                self.reading = true;
                self.failed = false;
                return fetch();
            }
            Received(result) if self.reading => {
                self.reading = false;
                self.read_at = result.as_ref().map(|_| OffsetDateTime::now_utc());
                self.failed = result.is_none();
                self.loaded = result;
            }
            _ => {}
        }
        iced::Task::none()
    }
}

pub fn local(t: OffsetDateTime) -> String {
    let offset = UtcOffset::local_offset_at(t).unwrap_or(UtcOffset::UTC);
    let minutes = offset.whole_minutes();
    format!(
        "{} · UTC{}{:02}:{:02}",
        crate::dates::timestamp(t.to_offset(offset)),
        if minutes < 0 { "-" } else { "+" },
        minutes.unsigned_abs() / 60,
        minutes.unsigned_abs() % 60
    )
}

fn fetch() -> iced::Task<crate::app::Message> {
    use crate::app::Message;
    #[cfg(all(windows, not(test)))]
    {
        let (send, receive) = iced::futures::channel::oneshot::channel();
        let _ = std::thread::Builder::new()
            .name("sentinel-timeline".into())
            .spawn(move || {
                let _ = send.send(Arc::new(crate::windows::timeline_events()));
            });
        iced::Task::perform(receive, |r| Message::Timeline(Action::Received(r.ok())))
    }
    #[cfg(any(not(windows), test))]
    iced::Task::done(Message::Timeline(Action::Received(None)))
}
