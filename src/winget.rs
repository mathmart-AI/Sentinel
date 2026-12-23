//! Fixed WinGet operations. Exact upgrades only accept a rechecked, complete
//! package identity. Never interpret a localized name or a path as a command.
use crate::model::{Finding, Level};
use sha2::{Digest, Sha256};
use unicode_width::UnicodeWidthStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Options {
    pub unknown: bool,
    pub pinned: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            unknown: true,
            pinned: true,
        }
    }
}

impl Options {
    pub fn store_preview(self, agreed: bool) -> Vec<&'static str> {
        let mut args = self.preview();
        args.extend(["--source", "msstore"]);
        if agreed {
            args.push("--accept-source-agreements");
        }
        args
    }

    pub fn details(self) -> Vec<&'static str> {
        let mut args = self.community_preview();
        args[0] = "list";
        args.extend(["--upgrade-available", "--details"]);
        args
    }

    pub fn preview(self) -> Vec<&'static str> {
        let mut args = vec!["upgrade"];
        if self.unknown {
            args.push("--include-unknown");
        }
        if self.pinned {
            args.push("--include-pinned");
        }
        args.push("--disable-interactivity");
        args
    }

    pub fn community_preview(self) -> Vec<&'static str> {
        let mut args = self.preview();
        args.extend(["--source", "winget"]);
        args
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview {
    pub notes: Vec<String>,
    pub version: String,
    pub packages: Vec<Package>,
    pub status: Finding,
    pub can_upgrade: bool,
    pub store_pending: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    pub route: Option<crate::vendors::Route>,
    pub name: String,
    pub id: String,
    pub current: String,
    pub available: String,
    pub source: String,
}

impl Package {
    pub fn explain(&self, attempt: &Attempt) -> &'static str {
        if attempt.code.map(|n| n as u32) == Some(0x8a150010) {
            if self.id.eq_ignore_ascii_case("Cisco.CiscoWebexMeetings") {
                return "MSI incompatible. Vérifiez la version proposée sur le site Webex de votre organisation.";
            }
            if self.id.eq_ignore_ascii_case("Logitech.LGS") {
                return "Migration LGS non confirmée pour votre matériel. Ne remplacez pas ce logiciel par G HUB sans vérifier le modèle.";
            }
        }
        if self.route.is_some() && attempt.code.is_none() {
            return "Paquet éditeur non installé. Consultez le rapport puis actualisez les offres.";
        }
        attempt.reason()
    }

    pub fn provider(&self) -> &str {
        match &self.route {
            Some(r) if r.direct => "Éditeur vérifié",
            Some(_) => "WinGet + secours éditeur",
            None => &self.source,
        }
    }

    pub fn machine(&self) -> bool {
        if self.source == "msstore" || self.id.eq_ignore_ascii_case("Nvidia.GeForceNow") {
            return false;
        }
        self.route
            .as_ref()
            .is_none_or(|r| r.app.scope == crate::distribution::Scope::Machine)
    }

    pub fn fingerprint(&self) -> String {
        let mut hash = Sha256::new();
        for field in [&self.source, &self.id, &self.current, &self.available] {
            hash.update((field.len() as u64).to_le_bytes());
            hash.update(field.as_bytes());
        }
        if let Some(route) = &self.route {
            hash.update(route.identity());
        }
        format!("{:x}", hash.finalize())
    }

    pub fn is_exact(&self) -> bool {
        let valid = |s: &str| {
            !s.is_empty()
                && s.len() <= 150
                && s.as_bytes()[0].is_ascii_alphanumeric()
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b".-_+".contains(&b))
                && !s.contains("..")
        };
        valid(&self.id)
            && valid(&self.available)
            && match self.source.as_str() {
                "winget" => self.id.contains('.'),
                "éditeur" => self.route.as_ref().is_some_and(|r| {
                    r.direct && r.app.id == self.id && r.app.version == self.available
                }),
                "msstore" => {
                    self.id.len() >= 9 && self.id.bytes().all(|b| b.is_ascii_alphanumeric())
                }
                _ => false,
            }
    }

    pub fn key(&self) -> String {
        let source = if self.source == "éditeur" {
            "winget"
        } else {
            self.source.as_str()
        };
        format!("{}:{}", source, self.id.to_ascii_lowercase())
    }

    pub fn command(&self, options: Options) -> Option<Vec<&str>> {
        if !self.is_exact() || self.source == "éditeur" {
            return None;
        }
        let mut args = vec![
            "upgrade",
            "--id",
            &self.id,
            "--exact",
            "--source",
            &self.source,
        ];
        if self.source == "winget" {
            args.extend(["--version", &self.available]);
            if !self.machine() {
                args.extend(["--scope", "user"]);
            }
        }
        if options.unknown {
            args.push("--include-unknown");
        }
        if options.pinned {
            args.push("--include-pinned");
        }
        args.extend([
            "--accept-source-agreements",
            "--accept-package-agreements",
            "--silent",
            "--disable-interactivity",
        ]);
        Some(args)
    }
}

// Only data, never an installer command. Include source and both versions
// so that a new release is eligible immediately.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Attempt {
    pub fingerprint: String,
    pub code: Option<i32>,
    // Derived only from the report timestamp. Do not trust a stored expiry.
    #[serde(skip)]
    pub until: Option<time::OffsetDateTime>,
}

impl Attempt {
    pub fn new(package: &Package, code: Option<i32>) -> Self {
        Self {
            fingerprint: package.fingerprint(),
            code,
            until: None,
        }
    }

    pub fn reason(&self) -> &'static str {
        match self.code.map(|c| c as u32) {
            Some(0) => {
                "Succès annoncé, ancienne version encore détectée. Vérifiez la version dans l’application."
            }
            Some(0x8a150010) => {
                "Pas d’installateur compatible selon WinGet. Vérifiez l’édition installée."
            }
            Some(0x80190194) => {
                "Fichier introuvable (HTTP 404). Attendez une correction de la source."
            }
            Some(0x8a150006) => {
                "L’installateur n’a pas démarré. Fermez l’application avant de réessayer."
            }
            Some(0x8a150011) => "Empreinte invalide. Attendez la correction du paquet.",
            Some(0x8a150101 | 0x8a150103) => "Application utilisée. Fermez-la avant de réessayer.",
            Some(0x8a150068) => "Épinglage bloquant conservé.",
            Some(0x8a150109 | 0x8a15010a | 0x8a15010b | 3010 | 1641) => {
                "Redémarrage demandé. Revérifiez après le redémarrage."
            }
            Some(0x8a150014 | 0x8a15002b) => "Aucune installation applicable au dernier essai.",
            _ if retryable(self.code) => {
                "Erreur temporaire après tentative. Vérifiez le réseau et les autres installations."
            }
            _ => "Dernière tentative sans mise à jour confirmée. Détails dans Historique.",
        }
    }
}

pub type Holds = std::collections::BTreeMap<String, Attempt>;

// 5.4 and 5.5 logged the exact community ID, versions and hexadecimal
// result but not the fingerprint. Import only this narrow, complete format.
fn legacy_attempt(f: &Finding) -> Option<Attempt> {
    let id = f.title.strip_prefix("Application · ")?;
    let (current, detail) = f.detail.split_once(" → ")?;
    let (available, outcome) = detail.split_once(" · ")?;
    let (_, hex) = outcome.strip_suffix(')')?.rsplit_once("(0x")?;
    if hex.len() != 8 || current.is_empty() || current.len() > 150 {
        return None;
    }
    let package = Package {
        route: None,
        name: String::new(),
        source: "winget".into(),
        id: id.into(),
        current: current.into(),
        available: available.into(),
    };
    if !package.is_exact() {
        return None;
    }
    Some(Attempt::new(
        &package,
        Some(u32::from_str_radix(hex, 16).ok()? as i32),
    ))
}

/// A recent attempt is an exclusion only from bulk actions. The user can
/// still select an individual application after addressing the reason.
pub fn recent_attempts(entries: &[crate::history::Entry], now: time::OffsetDateTime) -> Holds {
    let mut held = Holds::new();
    for entry in entries.iter().take(30) {
        if entry.when > now || now - entry.when >= time::Duration::hours(24) {
            continue;
        }
        if !matches!(
            entry.task.as_str(),
            "Tout mettre à jour" | "Installer la sélection"
        ) {
            continue;
        }
        let mut remember = |mut item: Attempt| {
            item.until = entry.when.checked_add(time::Duration::hours(24));
            held.entry(item.fingerprint.clone()).or_insert(item);
        };
        if matches!(entry.version.as_deref(), Some("5.4.0" | "5.5.0")) {
            for item in entry.details.iter().rev().filter_map(legacy_attempt) {
                remember(item);
            }
        }
        for item in entry.app_attempts.iter().rev() {
            if item.fingerprint.len() == 64
                && item.fingerprint.bytes().all(|b| b.is_ascii_hexdigit())
            {
                remember(item.clone());
            }
        }
    }
    held
}

// An application is eligible only once per offer. A second pass may
// include newly uncovered dependencies and transient failures. Never
// replay successes, user cancellations, unknown versions or a manual set.
#[derive(Default)]
pub struct Passes {
    seen: std::collections::HashSet<String>,
    retried: std::collections::HashSet<String>,
    held: Holds,
}

impl Passes {
    pub fn excluding(held: &Holds) -> Self {
        Self {
            held: held.clone(),
            ..Self::default()
        }
    }

    pub fn next(&mut self, preview: &Preview, retry: &[String]) -> Vec<Package> {
        let mut batch = Vec::new();
        for p in &preview.packages {
            if !preview.selectable(p) || self.held.contains_key(&p.fingerprint()) {
                continue;
            }
            let key = p.key();
            let fresh = self.seen.insert(key.clone());
            let transient = retry.contains(&p.fingerprint()) && self.retried.insert(key);
            if fresh || transient {
                batch.push(p.clone());
            }
        }
        batch
    }
}

pub fn retryable(code: Option<i32>) -> bool {
    matches!(
        code.map(|n| n as u32),
        Some(0x80072ee7 | 0x80072ee2 | 0x80072efd | 0x8a150102 | 0x8a150104 | 0x8a150107 | 1618)
    )
}

pub fn official_source(text: &str) -> bool {
    let Ok(data) =
        serde_json::from_str::<serde_json::Value>(text.trim().trim_start_matches('\u{feff}'))
    else {
        return false;
    };
    let expected = "Microsoft.Winget.Source_8wekyb3d8bbwe";
    data["Name"] == "winget"
        && data["Arg"] == "https://cdn.winget.microsoft.com/cache"
        && data["Type"] == "Microsoft.PreIndexed.Package"
        && data["Data"]
            .as_str()
            .is_some_and(|s| s.eq_ignore_ascii_case(expected))
        && data["Identifier"]
            .as_str()
            .is_some_and(|s| s.eq_ignore_ascii_case(expected))
}

pub fn official_store(text: &str) -> bool {
    let Ok(data) =
        serde_json::from_str::<serde_json::Value>(text.trim().trim_start_matches('\u{feff}'))
    else {
        return false;
    };
    data["Name"] == "msstore"
        && data["Type"] == "Microsoft.Rest"
        && data["Arg"] == "https://storeedgefd.dsx.mp.microsoft.com/v9.0"
        && data["Identifier"] == "StoreEdgeFD"
}

// Display only. Never derive an installer or an ID from registry entries.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Software {
    pub name: String,
    pub version: String,
    pub publisher: String,
}

impl Software {
    pub fn new(name: &str, version: &str, publisher: &str) -> Option<Self> {
        let valid = |v: &str| {
            v.len() <= 300
                && !v.contains(['\\', '@', ':'])
                && !v.chars().any(|c| {
                    c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
                })
        };
        let clean = |v: &str| {
            if valid(v) {
                v.trim().to_owned()
            } else {
                String::new()
            }
        };
        let name = clean(name);
        (!name.is_empty()).then(|| Self {
            name,
            version: clean(version),
            publisher: clean(publisher),
        })
    }

    pub fn matches(&self, query: &str) -> bool {
        let query = query.trim().to_lowercase();
        [&self.name, &self.publisher, &self.version]
            .into_iter()
            .any(|s| s.to_lowercase().contains(&query))
    }
}

pub fn needs_agreement(code: Option<i32>) -> bool {
    matches!(code.map(|n| n as u32), Some(0x8A150041 | 0x8A150046))
}

pub fn version(text: &str) -> Option<String> {
    let v = text
        .trim()
        .trim_start_matches('\u{feff}')
        .trim_start_matches('v');
    (v.len() <= 50
        && v.starts_with(|c: char| c.is_ascii_digit())
        && v.contains('.')
        && v.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b".-+".contains(&c)))
    .then(|| format!("v{v}"))
}

// WinGet reports a table in console *columns*, not UTF-8 bytes. Infer the
// column boundaries from its header and verify each separator in the row.
// Don't guess IDs from free text (names, localized status lines, errors).
pub(crate) fn cells<'a>(header: &str, line: &'a str) -> Option<Vec<&'a str>> {
    let offsets: Vec<_> = header
        .match_indices(|c: char| !c.is_whitespace())
        .filter(|(i, _)| *i == 0 || header[..*i].ends_with(char::is_whitespace))
        .map(|(i, _)| header[..i].width())
        .collect();
    if !(4..=5).contains(&offsets.len()) || offsets[0] != 0 {
        return None;
    }
    let mut fields = Vec::new();
    let mut start = 0;
    for offset in &offsets[1..] {
        let end = line
            .char_indices()
            .find(|(i, _)| line[..*i].width() == *offset)?
            .0;
        if !line[..end].ends_with(' ') || end <= start {
            return None;
        }
        fields.push(line[start..end].trim());
        start = end;
    }
    fields.push(line[start..].trim());
    Some(fields)
}

pub fn rows(text: &str, source: Option<&str>) -> Vec<Package> {
    let mut previous = "";
    let mut header = None;
    let mut packages = Vec::new();
    for line in text
        .split(['\n', '\r'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if line.len() >= 10 && line.bytes().all(|c| c == b'-') {
            header = Some(previous);
        } else if let Some(head) = header
            && line.len() <= 1024
            && head.len() <= 512
            && !line.chars().any(|c| {
                c.is_control()
                    || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'|'\u{fffd}')
            })
            && let Some(parts) = cells(head, line)
        {
            let from = parts.get(4).copied().or(source).unwrap_or_default();
            if parts[..4].iter().all(|s| !s.is_empty())
                && !parts[0].contains(['\\', '@', ':'])
                && parts[1..]
                    .iter()
                    .all(|s| !s.contains(['\\', '@', '/', ':']))
                && !parts[1].contains(' ')
                && (parts[1].contains('.') || from == "msstore" || parts[1].ends_with('…'))
            {
                packages.push(Package {
                    route: None,
                    name: parts[0].into(),
                    id: parts[1].into(),
                    current: parts[2].into(),
                    available: parts[3].into(),
                    source: from.into(),
                });
            }
        }
        previous = line;
    }
    packages
}

impl Preview {
    pub fn reconcile(&self, result: &mut crate::model::ResultSet) {
        for package in &self.packages {
            let key = package.fingerprint();
            if let Some(attempt) = result
                .app_attempts
                .iter()
                .rev()
                .find(|a| a.fingerprint == key && a.code == Some(0))
                && let Some(f) = result.findings.iter_mut().rev().find(|f| {
                    f.title == format!("Application · {}", package.id)
                        && f.detail
                            .starts_with(&format!("{} → {} · ", package.current, package.available))
                })
            {
                f.level = Level::Warning;
                f.detail = format!(
                    "{} → {} · {} (0x00000000)",
                    package.current,
                    package.available,
                    attempt.reason()
                );
            }
        }
    }

    pub fn summary(&self, targets: &std::collections::BTreeSet<String>) -> Finding {
        let title = "Vérification des applications";
        let incomplete =
            self.status.level >= Level::Warning || self.packages.iter().any(|p| !p.is_exact());
        let remaining: Vec<_> = self
            .packages
            .iter()
            .filter(|p| targets.contains(&p.key()))
            .collect();
        let names = remaining
            .iter()
            .take(12)
            .map(|p| p.id.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let others = self.packages.len() - remaining.len();
        let status = if remaining.is_empty() && !incomplete {
            Level::Info
        } else {
            Level::Warning
        };
        let mut detail = format!(
            "{} logiciel(s) ciblé(s) · {} encore proposé(s) · {others} autre(s) offre(s).",
            targets.len(),
            remaining.len()
        );
        if !names.is_empty() {
            detail.push_str(&format!(" Restent : {names}."));
        }
        if incomplete {
            detail.push_str(" Catalogue partiel : seules les offres visibles sont comptées, les autres versions restent à vérifier.");
        }
        Finding::new(status, title, detail)
    }

    pub fn selectable(&self, p: &Package) -> bool {
        self.can_upgrade
            && p.is_exact()
            && self
                .packages
                .iter()
                .filter(|q| q.id.eq_ignore_ascii_case(&p.id) && q.source == p.source)
                .count()
                == 1
    }
    pub fn contains(&self, p: &Package) -> bool {
        self.selectable(p) && self.packages.contains(p)
    }
}

// Newer clients expose untruncated identities through "list --details".
// Ignore all other metadata (URLs, install locations, uninstall strings).
pub fn detailed(text: &str) -> Vec<Package> {
    let mut list = Vec::new();
    let mut identity = None;
    let mut current = None;
    for line in text.lines().map(str::trim) {
        if line.len() > 640
            || line.contains(['\u{fffd}', '\\', '/']) && !line.starts_with('(')
            || line.chars().any(|c| {
                c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
            })
        {
            continue;
        }
        if let Some((label, v)) = line.split_once(':')
            && label.trim().eq_ignore_ascii_case("version")
        {
            current = Some(v.trim());
            continue;
        }
        let Some((head, value)) = line.strip_suffix(']').and_then(|s| s.rsplit_once(" [")) else {
            continue;
        };
        if matches!(head, "winget" | "msstore") {
            if let (Some((name, id)), Some(version)) = (identity, current) {
                let p = Package {
                    route: None,
                    name: String::from(name),
                    id: String::from(id),
                    current: version.into(),
                    available: value.into(),
                    source: head.into(),
                };
                if p.is_exact() && !version.is_empty() {
                    list.push(p);
                }
            }
        } else {
            let name = head
                .strip_prefix('(')
                .and_then(|s| s.split_once(") "))
                .filter(|(index, _)| {
                    index.contains('/') && index.bytes().all(|b| b.is_ascii_digit() || b == b'/')
                })
                .map_or(head, |(_, n)| n);
            current = None;
            identity =
                (!name.is_empty() && !name.contains(['/', ':', '@'])).then_some((name, value));
        }
    }
    list
}

pub fn complete(packages: &mut Vec<Package>, detailed: Vec<Package>) {
    for p in detailed {
        if let Some(previous) = packages.iter_mut().find(|q| {
            q.id.ends_with('…')
                && p.id.starts_with(q.id.trim_end_matches('…'))
                && p.name.starts_with(q.name.trim_end_matches('…'))
                && p.current == q.current
                && p.available == q.available
                && (q.source.is_empty() || q.source == p.source)
        }) {
            *previous = p;
        } else if !packages.iter().any(|q| q.key() == p.key()) {
            packages.push(p);
        }
    }
}

pub fn outcome(code: Option<i32>, install: bool) -> (Finding, bool) {
    use Level::*;
    let (level, detail, restart) = match code.map(|c| c as u32) {
        Some(0) if install => (
            Ok,
            "Installation terminée selon WinGet. Vérification automatique en fin de lot.",
            false,
        ),
        Some(0) => (
            Info,
            "Recherche terminée. La liste peut dépendre des sources disponibles.",
            false,
        ),
        Some(0x8A150014 | 0x8A15002B) => (
            Info,
            "Aucune mise à jour applicable signalée par WinGet.",
            false,
        ),
        _ if !install && needs_agreement(code) => (
            Warning,
            "Une source demande votre accord. La liste est incomplète ; vous pouvez autoriser le lot à la confirmation.",
            false,
        ),
        Some(0x8A150002) => (
            Error,
            "Options non prises en charge. Actualisez « Programme d’installation d’application » dans le Microsoft Store.",
            false,
        ),
        Some(0x8a150056) => (
            Warning,
            "Cet installateur nécessite une session standard.",
            false,
        ),
        Some(0x8a150068) => (Warning, "Épinglage bloquant conservé.", false),
        Some(0x8a150101 | 0x8a150103) => (
            Warning,
            "Fichier ou logiciel en cours d’utilisation. Fermez-le avant de réessayer.",
            false,
        ),
        Some(0x8a150011) => (Error, "Empreinte invalide. Installation refusée.", false),
        Some(0x8a150102 | 1618) => (Warning, "Un autre installateur est occupé.", false),
        Some(0x8a150104) => (Warning, "Dépendance manquante.", false),
        Some(0x8a150010) => (Warning, "Aucun installateur compatible avec ce PC.", false),
        Some(0x80190194) => (
            Error,
            "Téléchargement introuvable (HTTP 404). Attendez une correction de la source ou utilisez la mise à jour de l’éditeur.",
            false,
        ),
        Some(0x8a150006) => (
            Error,
            "Échec du lancement de l’installateur par WinGet. Fermez le logiciel et vérifiez sa mise à jour intégrée.",
            false,
        ),
        Some(0x80072ee7 | 0x80072ee2 | 0x80072efd | 0x8a150107) => (
            Warning,
            "Connexion ou résolution réseau indisponible.",
            false,
        ),
        Some(0x8A150109 | 0x8A15010A | 0x8A15010B | 3010 | 1641) => (
            Warning,
            "Redémarrage demandé. Contrôlez les installations après le redémarrage.",
            true,
        ),
        _ if install => (
            Error,
            "Mise à jour incomplète. Certaines applications peuvent avoir été installées. Actualisez avant de réessayer.",
            false,
        ),
        _ => (
            Warning,
            "Liste indisponible. Vérifiez la connexion et les sources WinGet.",
            false,
        ),
    };
    let code = code.map_or_else(|| "interrompu".into(), |n| format!("0x{n:08X}"));
    (
        Finding::new(level, "Applications · WinGet", format!("{detail} ({code})")),
        restart,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(n: usize) -> Preview {
        Preview {
            notes: vec![],
            version: "v1.30.0".into(),
            can_upgrade: true,
            store_pending: false,
            status: outcome(Some(0), false).0,
            packages: (0..n)
                .map(|i| Package {
                    route: None,
                    source: "winget".into(),
                    name: format!("Programme {i}"),
                    id: format!("Example.App{i}"),
                    current: "1.0".into(),
                    available: "2.0".into(),
                })
                .collect(),
        }
    }

    #[test]
    fn twenty_one_to_eight_is_not_a_complete_success_or_a_second_upgrade_all() {
        let first = sample(21);
        let mut passes = Passes::default();
        let initial = passes.next(&first, &[]);
        assert_eq!(initial.len(), 21);
        let keys = initial.iter().map(Package::key).collect();
        let mut next = sample(8);
        let result = next.summary(&keys);
        assert!(result.detail.contains("8 encore") && result.detail.contains("Example.App7"));
        assert_eq!(result.level, Level::Warning);
        assert!(passes.next(&next, &[]).is_empty());
        next.packages.push(first.packages[20].clone());
        next.packages.last_mut().unwrap().id = "Other.Dependency".into();
        let failed = &next.packages[1];
        let retry = vec![failed.fingerprint()];
        assert_eq!(
            passes.next(&next, &retry),
            vec![failed.clone(), next.packages[8].clone()]
        );
        assert!(passes.next(&next, &retry).is_empty());
        assert_eq!(sample(0).summary(&keys).level, Level::Info);
        next.status.level = Level::Warning;
        let partial = next.summary(&keys);
        assert!(partial.detail.contains("partiel") && partial.detail.contains("8 encore"));
        next.packages.clear();
        assert_eq!(next.summary(&keys).level, Level::Warning);
    }

    #[test]
    fn explicit_ids_bind_source_and_versions_and_only_retry_transient_results() {
        let p = sample(1).packages.remove(0);
        let mut other = p.clone();
        other.current = "1.1".into();
        assert_ne!(other.fingerprint(), p.fingerprint());
        let opts = Options {
            unknown: false,
            pinned: false,
        };
        let args = p.command(opts).unwrap();
        for flag in [
            "--force",
            "--all",
            "--allow-reboot",
            "--include-unknown",
            "--include-pinned",
            "--ignore-security-hash",
        ] {
            assert!(!args.contains(&flag));
        }
        assert!(args.contains(&"--exact") && args.contains(&"--silent"));
        for code in [
            0u32, 3010, 0x8a150056, 0x8a150011, 0x8a150077, 0x8a150068, 0x8a150101,
        ] {
            assert!(!retryable(Some(code as i32)));
        }
        assert!(retryable(Some(0x80072ee7u32 as i32)));
        assert!(retryable(Some(1618)));
    }

    #[test]
    fn only_a_known_microsoft_export_can_feed_the_admin_session() {
        let valid = r#"{"Name":"winget","Type":"Microsoft.PreIndexed.Package","Arg":"https://cdn.winget.microsoft.com/cache","Data":"Microsoft.Winget.Source_8wekyb3d8bbwe","Identifier":"Microsoft.Winget.Source_8wekyb3d8bbwe","Explicit":false}"#;
        assert!(official_source(valid));
        for value in ["https", "/cache", "8wekyb3d8bbwe", "PreIndexed", "winget"] {
            assert!(!official_source(&valid.replace(value, "other")));
        }
        assert!(!official_source("winget"));
    }

    #[test]
    fn french_tables_large_lists_and_precise_targets() {
        let line = |name: &str, id: &str, before: &str, after: &str| {
            format!("{name:<24} {id:<30} {before:<14} {after:<14} Source\n")
        };
        let mut table = line("Nom", "ID", "Version", "Disponible")
            + "--------------------------------------------------------\n";
        for i in 0..87 {
            table.push_str(
                &line(
                    "Éditeur multimédia",
                    &format!("Example.App{i}"),
                    "1.0",
                    "2.1",
                )
                .replace(" Source", " winget"),
            );
        }
        let mut packages = rows(&table, None);
        assert_eq!(packages.len(), 87);
        let p = &mut packages[0];
        let args = p.command(Default::default()).unwrap();
        assert!(args.starts_with(&[
            "upgrade",
            "--id",
            "Example.App0",
            "--exact",
            "--source",
            "winget",
            "--version",
            "2.1"
        ]));
        assert!(args.contains(&"--silent") && !args.contains(&"--all"));
        for bad in [
            "-exec",
            "bad id",
            "app.id…",
            "App.Exe --force",
            "../file",
            "https://example.com",
            "App.$(test)",
        ] {
            p.id = bad.into();
            assert!(p.command(Default::default()).is_none());
        }
        let extra = detailed(
            "(1/2) Lecteur [VideoLAN.VLC]\n  Version\u{a0}: 3.0.21\n   winget [3.0.24]\n(2/2) Other [Invalid]\n Version: 1.0\n winget [--help]\n",
        );
        assert_eq!(extra.len(), 1);
        assert_eq!(extra[0].name, "Lecteur");
        assert_eq!(extra[0].available, "3.0.24");
    }
    #[test]
    fn single_source_requires_confirmation_from_the_source_filter() {
        let line = |name: &str, id: &str, before: &str, after: &str| {
            format!("{name:<26} {id:<25} {before:<15} {after}\r\n")
        };
        let header = line("Nom", "ID", "Version", "Disponible")
            + "------------------------------------------------------\r\n";
        let table = header.clone()
            + &line("Audio/Vidéo", "VideoLAN.VLC", "3.0.23", "3.0.24")
            + &line("Éditeur", "Vendor.Application…", "1.0", "1.1")
            + "2 mises à niveau disponibles.\r\n"
            + &header
            + &line("Épinglé", "Example.Pinned", "Inconnu", "2.1");
        let unknown = rows(&table, None);
        assert_eq!(unknown.len(), 3);
        assert!(
            unknown
                .iter()
                .all(|p| p.command(Default::default()).is_none())
        );
        let mut known = rows(&table, Some("winget"));
        assert!(
            known[0].command(Default::default()).is_some()
                && known[1].command(Default::default()).is_none()
        );
        complete(
            &mut known,
            detailed("Éditeur [Vendor.Application.Full]\n Version\u{a0}: 1.0\n winget [1.1]\n"),
        );
        assert_eq!(known.len(), 3);
        assert_eq!(known[1].id, "Vendor.Application.Full");
        assert!(known.iter().all(Package::is_exact));
    }

    #[test]
    fn search_never_installs_or_accepts_agreements() {
        let options = Options::default();
        assert!(
            !options
                .store_preview(false)
                .contains(&"--accept-source-agreements")
        );
        let agreed = options.store_preview(true);
        assert!(
            agreed.contains(&"--accept-source-agreements")
                && agreed.contains(&"msstore")
                && !agreed.contains(&"--all")
        );
        let fallback = options.community_preview();
        assert!(fallback.ends_with(&["--source", "winget"]));
        assert!(
            !fallback
                .iter()
                .any(|arg| arg.starts_with("--accept") || *arg == "--all")
        );
        assert_eq!(
            options.preview(),
            [
                "upgrade",
                "--include-unknown",
                "--include-pinned",
                "--disable-interactivity"
            ]
        );
        let none = Options {
            unknown: false,
            pinned: false,
        };
        for args in [none.preview(), none.community_preview(), none.details()] {
            assert!(
                args.iter().all(|s| !s.contains("include-")
                    && !s.starts_with("--accept")
                    && *s != "--all")
            );
        }
    }
    #[test]
    fn missing_agreements_are_reported_but_unidentified_failures_are_distinct() {
        for code in [0x8A150041u32, 0x8A150046] {
            let code = Some(code as i32);
            assert!(needs_agreement(code));
            assert_eq!(outcome(code, false).0.level, Level::Warning);
            assert_eq!(outcome(code, true).0.level, Level::Error);
        }
        for code in [
            None,
            Some(-1),
            Some(0x8A15002Bu32 as i32),
            Some(0x8A150002u32 as i32),
        ] {
            assert!(!needs_agreement(code));
        }
    }

    #[test]
    fn untrusted_output_is_not_logged_as_a_command_or_error() {
        assert_eq!(version("v1.13.4\r\n").as_deref(), Some("v1.13.4"));
        assert!(version("v1.2\nanother line").is_none());
        let output = "loading\rName       ID           Old New Source\r\n--------------------------------------\r\nEditeur    Test.Editor  1   2   winget\r\nurl    https://site/?x=y   1  2\r\n1 mise à jour disponible.\r\n";
        let list = rows(output, None);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, "Test.Editor");
        assert!(rows("Secret error, no result table", None).is_empty());
        assert_eq!(
            outcome(Some(0x8A15002Bu32 as i32), true).0.level,
            Level::Info
        );
        assert_ne!(outcome(None, true).0.level, Level::Ok);
        assert!(outcome(Some(3010), true).1);
    }
}
