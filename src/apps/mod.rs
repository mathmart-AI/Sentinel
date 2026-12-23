//! Application inventory is informational. Only a separate, revalidated
//! Windows Installer identity can be used to request a change.
mod panel;
pub use panel::{Event, PAGE, Panel, Work};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;

pub const MAX_BATCH: usize = 20;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Source {
    Desktop,
    Store,
    Portable,
    Winget,
}
impl Source {
    pub fn label(self) -> &'static str {
        match self {
            Self::Desktop => "Bureau",
            Self::Store => "Store / MSIX",
            Self::Portable => "Portable",
            Self::Winget => "WinGet",
        }
    }
}
#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub enum Identity {
    Desktop {
        machine: bool,
        x86_view: bool,
        key: String,
    },
    Package(String),
    Portable(PathBuf),
    Winget(String, String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    Estimated(u64),
    File(u64),
    Folder {
        bytes: u64,
        allocated: u64,
        partial: bool,
    },
    Unknown,
}

impl Size {
    fn bytes(self) -> Option<u64> {
        match self {
            Self::Estimated(n) | Self::File(n) | Self::Folder { bytes: n, .. } => Some(n),
            Self::Unknown => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Action {
    Repair,
    Remove,
}
impl Action {
    pub fn label(self) -> &'static str {
        match self {
            Self::Repair => "Réparer",
            Self::Remove => "Désinstaller",
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            Self::Repair => "Réparation des applications",
            Self::Remove => "Désinstallation des applications",
        }
    }
    pub fn effect(self) -> &'static str {
        match self {
            Self::Repair => {
                "Windows Installer vérifiera les fichiers et pourra remplacer les éléments manquants et restaurer des réglages. La source d’installation peut être nécessaire."
            }
            Self::Remove => {
                "Windows Installer retirera les produits et leurs raccourcis pour tous les comptes. Selon l’éditeur, réglages ou données peuvent aussi disparaître. Sauvegardez-les avant de confirmer. L’opération n’est pas annulable."
            }
        }
    }
}

// No paths, installer arguments or executable names on the elevated protocol.
// The digest binds the action to the exact record seen in the preview.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub action: Action,
    pub code: String,
    pub fingerprint: [u8; 32],
}
impl Request {
    pub fn valid(&self) -> bool {
        valid_code(&self.code) && self.fingerprint != [0; 32]
    }
}

pub fn valid_code(id: &str) -> bool {
    id.len() == 38
        && id.bytes().enumerate().all(|(i, c)| match i {
            0 => c == b'{',
            37 => c == b'}',
            9 | 14 | 19 | 24 => c == b'-',
            _ => c.is_ascii_hexdigit(),
        })
        && id != "{00000000-0000-0000-0000-000000000000}"
}

pub fn safe_text(value: &str) -> bool {
    !value.trim().is_empty()
        && value.len() <= 512
        && !value.chars().any(|c| {
            c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'|'\u{fffd}')
        })
}

pub fn known_version(s: &str) -> bool {
    safe_text(s)
        && s.bytes().any(|b| b.is_ascii_digit())
        && !s.contains(['…', '<', '>', '?', '*', '~'])
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Product {
    pub id: Identity,
    pub name: String,
    pub version: String,
    pub publisher: String,
    pub arch: String,
    pub size: Size,
    pub location: Option<PathBuf>,
    pub winget: Option<String>,
    pub uncertain: bool,
    pub msi: Option<[u8; 32]>,
    pub repair: bool,
    pub remove: bool,
    pub reason: &'static str,
}

impl Product {
    pub fn source(&self) -> Source {
        match self.id {
            Identity::Desktop { .. } => Source::Desktop,
            Identity::Package(_) => Source::Store,
            Identity::Portable(_) => Source::Portable,
            Identity::Winget(..) => Source::Winget,
        }
    }
    pub fn scope(&self) -> &'static str {
        match self.id {
            Identity::Desktop { machine: true, .. } => "Tous les comptes",
            Identity::Desktop { machine: false, .. } | Identity::Package(_) => "Ce compte",
            Identity::Portable(_) => "Cette session",
            Identity::Winget(..) => "Portée inconnue",
        }
    }
    pub fn new(id: Identity, name: String, version: String) -> Self {
        Self {
            id,
            name,
            uncertain: !known_version(&version),
            version,
            publisher: String::new(),
            arch: String::new(),
            size: Size::Unknown,
            location: None,
            winget: None,
            msi: None,
            repair: false,
            remove: false,
            reason: "Inventaire uniquement · installateur non vérifié.",
        }
    }
    pub fn request(&self, action: Action) -> Option<Request> {
        let Identity::Desktop {
            machine: true, key, ..
        } = &self.id
        else {
            return None;
        };
        if !matches!(
            (action, self.repair, self.remove),
            (Action::Repair, true, _) | (Action::Remove, _, true)
        ) {
            return None;
        }
        let req = Request {
            action,
            code: key.to_ascii_uppercase(),
            fingerprint: self.msi?,
        };
        req.valid().then_some(req)
    }
}

#[derive(Debug, Default, Clone)]
pub struct Inventory {
    pub rows: Vec<Product>,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Listing {
    pub name: String,
    pub id: String,
    pub version: String,
}

impl Inventory {
    pub fn combine(&mut self, listing: Vec<Listing>) {
        let mut keys = HashSet::new();
        self.rows.retain(|p| keys.insert(p.id.clone()));
        let mut matches = BTreeMap::<(String, String), Vec<usize>>::new();
        let mut names = BTreeMap::<String, Vec<usize>>::new();
        for (i, p) in self.rows.iter().enumerate() {
            if matches!(p.source(), Source::Desktop | Source::Store) {
                matches
                    .entry((p.name.to_lowercase(), p.version.to_lowercase()))
                    .or_default()
                    .push(i);
                names.entry(p.name.to_lowercase()).or_default().push(i);
            }
        }
        let mut by_version = BTreeMap::<(String, String), Vec<Listing>>::new();
        for row in listing {
            let id = Identity::Winget(row.id.to_lowercase(), row.version.to_lowercase());
            if !keys.insert(id) || !safe_text(&row.name) || !safe_text(&row.id) {
                continue;
            }
            by_version
                .entry((row.name.to_lowercase(), row.version.to_lowercase()))
                .or_default()
                .push(row);
        }
        for ((name, ver), mut group) in by_version {
            if let Some(position) = matches.get(&(name.clone(), ver.clone()))
                && position.len() == 1
                && group.len() == 1
                && known_version(&ver)
            {
                self.rows[position[0]].winget = Some(group.pop().unwrap().id);
                continue;
            }
            if let Some(conflicts) = names.get(&name) {
                for &i in conflicts {
                    self.rows[i].uncertain = true;
                }
            }
            for row in group {
                let mut p = Product::new(
                    Identity::Winget(row.id.clone(), row.version.clone()),
                    row.name,
                    row.version,
                );
                p.winget = Some(row.id);
                p.reason = "Relevé WinGet non rapproché · aucune action automatique.";
                p.uncertain = true;
                self.rows.push(p);
            }
        }
        self.rows.sort_by_cached_key(|p| {
            (
                p.name.to_lowercase(),
                p.version.clone(),
                p.arch.clone(),
                p.scope(),
            )
        });
    }
}

pub fn parse_list(text: &str) -> Vec<Listing> {
    let mut previous = "";
    let mut header = None;
    let mut out = Vec::new();
    for line in text
        .split(['\n', '\r'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if line.len() >= 10 && line.bytes().all(|c| c == b'-') && previous.len() <= 512 {
            header = Some(previous);
        } else if let Some(head) = header
            && line.len() <= 1024
            && let Some(parts) = crate::winget::cells(head, line)
            && !parts[0].contains(['…', '\\', '/'])
            && safe_text(parts[0])
            && safe_text(parts[2])
            && parts[1].contains('.')
            && parts[1].len() <= 180
            && parts[1]
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
            && (parts.len() == 4 || parts.last() == Some(&"winget"))
        {
            out.push(Listing {
                name: parts[0].into(),
                id: parts[1].into(),
                version: parts[2].into(),
            });
        }
        previous = line;
    }
    out
}

#[derive(Debug, Clone)]
pub struct Plan {
    pub action: Action,
    pub rows: Vec<Product>,
}

impl Plan {
    pub fn from_selection(
        inventory: &Inventory,
        selected: &HashSet<Identity>,
        action: Action,
    ) -> Result<Self, String> {
        if selected.is_empty() || selected.len() > MAX_BATCH {
            return Err(format!("Sélectionnez entre 1 et {MAX_BATCH} produits."));
        }
        let mut codes = HashSet::new();
        let mut rows = Vec::new();
        for p in &inventory.rows {
            if !selected.contains(&p.id) {
                continue;
            }
            let req = p
                .request(action)
                .ok_or_else(|| format!("{} : action indisponible.", p.name))?;
            if !codes.insert(req.code) {
                return Err("Produit présent plusieurs fois. Actualisez l’inventaire.".into());
            }
            rows.push(p.clone());
        }
        if rows.len() != selected.len() {
            return Err("La sélection a changé. Actualisez la liste.".into());
        }
        Ok(Self { action, rows })
    }
}

#[derive(Debug, Clone)]
pub struct Line {
    pub name: String,
    pub message: String,
    pub success: bool,
    pub remainder: Option<PathBuf>,
}
#[derive(Debug, Clone, Default)]
pub struct Report {
    pub action: Option<Action>,
    pub trace: Option<String>,
    pub log_error: bool,
    pub lines: Vec<Line>,
    pub restart: bool,
    pub skipped: usize,
}

pub fn execute(
    plan: &Plan,
    stop: &std::sync::atomic::AtomicBool,
    mut apply: impl FnMut(&Product, &Request) -> Result<(String, bool, Option<PathBuf>), String>,
    notify: &dyn Fn(String),
) -> Report {
    let mut report = Report {
        action: Some(plan.action),
        ..Default::default()
    };
    for (i, p) in plan.rows.iter().enumerate() {
        if stop.load(std::sync::atomic::Ordering::Acquire) || report.restart {
            break;
        }
        notify(format!(
            "{} / {} · {} · {}",
            i + 1,
            plan.rows.len(),
            plan.action.label(),
            p.name
        ));
        let result = p
            .request(plan.action)
            .ok_or_else(|| "Action non autorisée.".to_string())
            .and_then(|req| apply(p, &req));
        let mut line = Line {
            name: p.name.clone(),
            message: String::new(),
            success: false,
            remainder: None,
        };
        match result {
            Ok((message, restart, remainder)) => {
                line.message = message;
                report.restart = restart;
                line.success = true;
                line.remainder = remainder;
            }
            Err(e) => line.message = e,
        }
        report.lines.push(line);
    }
    report.skipped = plan.rows.len() - report.lines.len();
    report
}

pub fn installer_result(code: i32) -> Result<&'static str, String> {
    match code {
        0=>Ok("Windows Installer a terminé."),
        3010|1641=>Ok("Redémarrage requis. Vérifiez le produit au prochain inventaire."),
        1602=>Err("Installation annulée.".into()),
        1603=>Err("Opération refusée : fichiers occupés, interface nécessaire ou erreur de l’installateur (1603).".into()),
        1605=>Err("Produit non reconnu. Actualisez la liste.".into()),
        1612=>Err("Source d’installation introuvable. Utilisez l’installateur de l’éditeur.".into()),
        1618=>Err("Une autre installation est en cours.".into()),
        1625=>Err("Opération interdite par la stratégie Windows.".into()),
        n=>Err(format!("Échec de Windows Installer · code {n}.")),
    }
}

#[cfg(test)]
mod tests;

impl Report {
    pub fn history(&self) -> crate::model::ResultSet {
        use crate::model::{Level, ResultSet};
        let mut result = ResultSet {
            restart: self.restart,
            trace: self.trace.clone(),
            ..ResultSet::default()
        };
        for line in &self.lines {
            let state = if line.success {
                Level::Ok
            } else {
                Level::Error
            };
            let mut message = line.message.clone();
            if line.remainder.is_some() {
                message.push_str(" Un dossier subsiste ; aucune suppression complémentaire.");
            }
            result.push(state, &line.name, message);
        }
        if self.skipped > 0 {
            result.push(
                Level::Warning,
                "Lot arrêté",
                format!("{} opération(s) non lancée(s).", self.skipped),
            );
        }
        if self.log_error {
            result.push(
                Level::Warning,
                "Journal d’étapes non enregistré",
                "Dossier des journaux indisponible.",
            );
        }
        result
    }
}
