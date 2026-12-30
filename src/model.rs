use crate::{
    catalog::{Device, Offer, validate_keys},
    profiles::{Environment, Plan},
};
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default, Serialize, Deserialize)]
pub enum Level {
    #[default]
    Info,
    Ok,
    Warning,
    Error,
    Critical,
}

impl Level {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ok => "Validé",
            Self::Info => "Info",
            Self::Warning => "À vérifier",
            Self::Error => "Échec",
            Self::Critical => "Alerte",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    pub level: Level,
    pub title: String,
    pub detail: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follow_up: Option<FollowUp>,
}

/// Results can only direct users to a fixed page, not start a system command.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum FollowUp {
    Security,
    Updates,
    Maintenance,
    Profiles,
    Reliability,
    Logs,
    Diagnostics,
    Startup,
}

impl Finding {
    pub fn new(level: Level, title: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            level,
            title: title.into(),
            detail: detail.into(),
            follow_up: None,
        }
    }
    pub fn suggest(mut self, action: FollowUp) -> Self {
        self.follow_up = Some(action);
        self
    }
    pub fn error(title: impl Into<String>, e: impl fmt::Display) -> Self {
        Self::new(Level::Error, title, e.to_string())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Scan {
    Quick,
    Full,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum AdminTask {
    #[cfg(not(feature = "store"))]
    Benchmark,
    Product(crate::apps::Request),
    Install(Vec<String>),
    InstallAll(Vec<String>),
    Applications {
        keys: Vec<String>,
        options: crate::winget::Options,
    },
    RepairAll {
        quick_scan: bool,
    },
    Antivirus(Scan),
    Signatures,
    SecurityAudit,
    Diagnostics,
    Logs,
    DiskAnalysis,
    FileSystem,
    InspectStore,
    CleanStore(crate::components::Store),
    CheckSystem,
    RepairSystem,
    OptimizeDisk,
}

impl AdminTask {
    pub fn validate(&self) -> Result<(), String> {
        if let Self::Product(req) = self
            && !req.valid()
        {
            return Err("Référence Windows Installer invalide.".into());
        }
        if let Self::Install(keys) | Self::InstallAll(keys) | Self::Applications { keys, .. } = self
        {
            validate_keys(keys)?;
        }
        if let Self::CleanStore(store) = self
            && !store.can_clean()
        {
            return Err("Pas de nettoyage recommandé.".into());
        }
        Ok(())
    }
    pub fn title(&self) -> &'static str {
        match self {
            #[cfg(not(feature = "store"))]
            Self::Benchmark => "Lancer le benchmark WinSAT",
            Self::Product(req) => req.action.label(),
            Self::Install(_) | Self::InstallAll(_) => "Installation des mises à jour",
            Self::Applications { .. } => "Mise à jour des applications",
            Self::RepairAll { .. } => "Tout corriger",
            Self::Antivirus(Scan::Quick) => "Analyse rapide",
            Self::Antivirus(Scan::Full) => "Analyse complète",
            Self::Signatures => "Mise à jour des signatures",
            Self::SecurityAudit => "Audit de sécurité avancé",
            Self::Diagnostics => "Diagnostic complet",
            Self::Logs => "Journaux Windows · 7 jours",
            Self::DiskAnalysis => "Analyse de fragmentation",
            Self::FileSystem => "Vérification du volume Windows",
            Self::InspectStore => "Analyse des composants Windows",
            Self::CleanStore(_) => "Nettoyage des composants remplacés",
            Self::CheckSystem => "Vérification de Windows",
            Self::RepairSystem => "Réparation de Windows",
            Self::OptimizeDisk => "Optimisation du disque système",
        }
    }
    pub fn explanation(&self) -> &'static str {
        match self {
            #[cfg(not(feature = "store"))]
            Self::Benchmark => {
                "Windows va solliciter fortement le processeur, la mémoire, le disque et le graphisme pendant plusieurs minutes. Branchez le PC, enregistrez votre travail et fermez les tâches lourdes. Windows enregistrera un bilan formel et Sentinel gardera jusqu’à 30 mesures locales. Aucun profil, redémarrage ou envoi automatique."
            }
            Self::Product(req) => req.action.effect(),
            Self::Applications { .. } => "Applications vérifiées dans la source Microsoft WinGet.",
            Self::Install(_) | Self::InstallAll(_) => {
                "Sentinel revérifie les offres et le point de restauration avant tout pilote. L’écran ou le réseau peuvent être coupés. Enregistrez votre travail. Les installations sont demandées en mode silencieux, sans redémarrage automatique."
            }
            Self::RepairAll { .. } => {
                "Contrôle du stockage, actualisation des signatures Defender, réparation des composants (DISM) et des fichiers Windows (SFC). Des fichiers peuvent être téléchargés ou remplacés. Branchez le PC et enregistrez votre travail."
            }
            Self::Antivirus(_) => {
                "Sentinel essaiera d’actualiser les signatures puis exécutera Microsoft Defender. Selon vos règles Windows, Defender peut mettre des éléments en quarantaine. L’analyse complète peut durer plusieurs heures."
            }
            Self::Signatures => {
                "Télécharge les dernières définitions proposées par Microsoft Defender."
            }
            Self::SecurityAudit => {
                "Relit les protections avec les droits administrateur et vérifie aussi le TPM, BitLocker, la sécurité basée sur la virtualisation et le Bureau à distance. Aucun réglage ne sera modifié."
            }
            Self::Diagnostics => {
                "Registre du compte, performances, protections avancées, cinq journaux sur sept jours et analyse de fragmentation. Peut solliciter les disques plusieurs minutes. Aucun réglage, nettoyage, téléchargement ni analyse antivirus. Le rapport est enregistré localement."
            }
            Self::Logs => {
                "Examine les journaux Système, Application, Sécurité, Defender et Windows Update. Seuls les sources, numéros, dates et compteurs sont utilisés. Aucun journal n’est effacé."
            }
            Self::DiskAnalysis => {
                "Analyse les volumes fixes locaux compatibles via Windows (WMI ou defrag /A /V). Peut occuper les disques plusieurs minutes. Aucune optimisation n’est lancée."
            }
            Self::FileSystem => {
                "Exécute CHKDSK sans option de réparation sur le volume Windows. Pas de démontage, pas de redémarrage. Un volume très actif peut provoquer des résultats provisoires."
            }
            Self::InspectStore => {
                "Demande à DISM si le magasin Windows contient des composants remplacés récupérables. Aucun fichier ne sera supprimé."
            }
            Self::CleanStore(_) => {
                "DISM supprimera immédiatement des composants remplacés, sans attendre le délai habituel de 30 jours. Cette opération est irréversible. Attendez si une mise à jour récente pose problème. N’utilise pas ResetBase et ne redémarre pas le PC."
            }
            Self::CheckSystem => {
                "Analyse le magasin de composants (DISM) et vérifie les fichiers protégés (SFC). Les résultats détaillés sont conservés dans les journaux Windows."
            }
            Self::RepairSystem => {
                "DISM peut télécharger des fichiers via Windows Update. SFC peut ensuite remplacer les fichiers système endommagés. Gardez le PC branché jusqu’à la fin."
            }
            Self::OptimizeDisk => {
                "Après contrôle des volumes, des disques et du journal Système, Windows choisit l’opération adaptée au volume système (optimisation ou TRIM). Le disque reste occupé pendant cette étape."
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Job {
    #[cfg(not(feature = "store"))]
    ReadBenchmark,
    #[cfg(not(feature = "store"))]
    EditBenchmark(crate::benchmark::Select),
    Connect,
    Overview,
    Inventory,
    Search,
    CheckRelease,
    InstallRelease(crate::release::Release),
    FetchRelease(crate::release::Release),
    UpdateAll {
        keys: Vec<String>,
        apps: Option<crate::winget::Options>,
    },
    UpdateSelected {
        keys: Vec<String>,
        packages: Vec<crate::winget::Package>,
    },
    RepairAll {
        quick_scan: bool,
    },
    Protection,
    Registry,
    #[cfg(not(feature = "store"))]
    Network,
    #[cfg(not(feature = "store"))]
    Lifecycle,
    Startup,
    ChangeStartup(crate::startup::Change),
    Tuning,
    Preference(crate::preferences::Change),
    ReadProfiles,
    #[cfg(not(feature = "store"))]
    ReadBackups,
    GameWindows,
    Play(Box<crate::profiles::session::Request>),
    Apply(Box<Plan>),
    Admin(AdminTask),
    PreviewCleanup,
    Cleanup(crate::cleanup::Preview),
}

impl Job {
    pub fn needs_admin(&self) -> bool {
        matches!(
            self,
            Self::Admin(_)
                | Self::UpdateAll { .. }
                | Self::UpdateSelected { .. }
                | Self::RepairAll { .. }
        )
    }

    pub fn direct(&self) -> bool {
        matches!(
            self,
            Self::Admin(
                AdminTask::Antivirus(Scan::Quick)
                    | AdminTask::Signatures
                    | AdminTask::SecurityAudit
                    | AdminTask::Diagnostics
                    | AdminTask::Logs
                    | AdminTask::DiskAnalysis
                    | AdminTask::InspectStore
                    | AdminTask::FileSystem
                    | AdminTask::CheckSystem
            )
        )
    }

    pub fn is_update(&self) -> bool {
        matches!(
            self,
            Self::Search
                | Self::CheckRelease
                | Self::InstallRelease(_)
                | Self::FetchRelease(_)
                | Self::UpdateSelected { .. }
                | Self::UpdateAll { .. }
                | Self::Admin(AdminTask::Install(_))
        )
    }

    pub fn title(&self) -> &'static str {
        match self {
            Self::Connect => "Autorisation pour cette session",
            #[cfg(not(feature = "store"))]
            Self::ReadBenchmark => "Dernier bilan WinSAT",
            #[cfg(not(feature = "store"))]
            Self::EditBenchmark(crate::benchmark::Select::Remove(_)) => {
                "Supprimer la mesure locale"
            }
            #[cfg(not(feature = "store"))]
            Self::EditBenchmark(_) => "Comparaison WinSAT",
            Self::Overview => "Bilan du PC",
            Self::Inventory => "Inventaire des périphériques",
            Self::Search => "Recherche des mises à jour",
            Self::CheckRelease => "Version de Sentinel",
            Self::InstallRelease(_) => "Mettre à jour Sentinel",
            Self::FetchRelease(_) => "Télécharger Sentinel",
            Self::UpdateAll { .. } => "Tout mettre à jour",
            Self::UpdateSelected { .. } => "Installer la sélection",
            Self::RepairAll { .. } => "Tout corriger",
            Self::Protection => "État de la protection",
            Self::Registry => "Audit du registre",
            #[cfg(not(feature = "store"))]
            Self::Network => "Liaisons réseau locales",
            #[cfg(not(feature = "store"))]
            Self::Lifecycle => "Prise en charge de Windows",
            Self::Startup => "Analyse du démarrage",
            Self::ChangeStartup(c) if c.restore => "Restaurer au démarrage",
            Self::ChangeStartup(_) => "Désactiver au démarrage",
            Self::Tuning => "Diagnostic des performances",
            Self::Preference(change) => change.title(),
            Self::ReadProfiles => "Lecture des profils",
            #[cfg(not(feature = "store"))]
            Self::ReadBackups => "Lecture des sauvegardes",
            Self::GameWindows => "Fenêtres de jeu disponibles",
            Self::Play(_) => "Session de jeu temporaire",
            Self::Apply(p) => p.profile.name(),
            Self::Admin(task) => task.title(),
            Self::PreviewCleanup => "Estimation du nettoyage",
            Self::Cleanup(_) => "Nettoyage des fichiers temporaires",
        }
    }

    pub fn transient(&self) -> bool {
        #[cfg(not(feature = "store"))]
        if matches!(
            self,
            Self::ReadBackups
                | Self::ReadBenchmark
                | Self::EditBenchmark(_)
                | Self::Admin(AdminTask::Benchmark)
        ) {
            return true;
        }
        matches!(
            self,
            Self::ReadProfiles | Self::GameWindows | Self::PreviewCleanup
        )
    }

    pub fn confirm(&self) -> bool {
        #[cfg(not(feature = "store"))]
        if matches!(
            self,
            Self::EditBenchmark(crate::benchmark::Select::Remove(_))
        ) {
            return true;
        }
        matches!(
            self,
            Self::Admin(_)
                | Self::Apply(_)
                | Self::Play(_)
                | Self::Preference(_)
                | Self::ChangeStartup(_)
                | Self::Cleanup(_)
                | Self::UpdateAll { .. }
                | Self::FetchRelease(_)
                | Self::InstallRelease(_)
                | Self::UpdateSelected { .. }
                | Self::RepairAll { .. }
        )
    }
}

/// Priorities shown after a local check. The UI can navigate to an action,
/// but a finding can never directly launch an elevated or destructive job.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Advice {
    Threat,
    Backup,
    Security,
    Restart,
    Drivers,
    Storage,
    Startup,
    Memory,
}

impl Advice {
    pub fn detail(self) -> &'static str {
        match self {
            Self::Threat => "Defender signale une menace active. Consultez les actions demandées.",
            Self::Backup => {
                "Un disque signale une anomalie. Sauvegardez vos fichiers avant tout entretien."
            }
            Self::Security => "Une protection est désactivée ou n’a pas pu être vérifiée.",
            Self::Restart => {
                "Enregistrez votre travail et redémarrez avant d’installer les mises à jour."
            }
            Self::Drivers => "Vérifiez les périphériques signalés avant de choisir les pilotes.",
            Self::Storage => {
                "Un volume manque d’espace. Estimez ce que le nettoyage peut libérer sur le compte."
            }
            Self::Startup => {
                "De nombreux programmes se lancent à l’ouverture de session. Vérifiez la liste."
            }
            Self::Memory => {
                "Plus de 89 % de la mémoire est utilisée. Fermez les applications inutilisées et refaites un bilan."
            }
        }
    }
}

#[derive(Default, Debug, Clone, Serialize, Deserialize)]
pub struct ResultSet {
    #[cfg(not(feature = "store"))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub winsat: Option<crate::benchmark::Report>,
    #[cfg(not(feature = "store"))]
    #[serde(skip)]
    pub benchmark: Option<Box<crate::benchmark::Journal>>,
    #[cfg(not(feature = "store"))]
    #[serde(skip)]
    pub measured: Option<Box<crate::benchmark::Conditions>>,
    #[serde(skip)]
    pub trace: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub store: Option<crate::components::Store>,
    pub findings: Vec<Finding>,
    pub restart: bool,
    #[serde(default)]
    pub system_installed: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub user_installs: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub retry_apps: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub app_attempts: Vec<crate::winget::Attempt>,
    #[serde(skip)]
    pub app_targets: std::collections::BTreeSet<String>,
    #[serde(skip)]
    pub assessment: crate::health::Assessment,
    #[serde(skip)]
    pub health: Option<crate::health::Health>,
    #[serde(skip)]
    pub advice: std::collections::BTreeSet<Advice>,
    #[serde(skip)]
    pub devices: Option<Vec<Device>>,
    #[serde(skip)]
    pub offers: Option<Vec<Offer>>,
    #[serde(skip)]
    pub applications: Option<crate::winget::Preview>,
    #[serde(skip)]
    pub startup_report: Option<crate::startup::Report>,
    #[serde(skip)]
    pub software: Vec<crate::winget::Software>,
    #[serde(skip)]
    pub release: crate::release::Lookup,
    #[serde(skip)]
    pub setup_launched: bool,
    #[serde(skip)]
    pub environment: Option<Environment>,
    #[serde(skip)]
    pub games: Vec<crate::profiles::session::Game>,
    #[serde(skip)]
    pub cleanup: Option<crate::cleanup::Preview>,
    #[serde(skip)]
    pub preferences: Vec<crate::preferences::Change>,
}

impl ResultSet {
    pub fn include_diagnostic(&mut self, mut other: ResultSet) {
        self.restart |= other.restart;
        self.preferences.append(&mut other.preferences);
        self.findings.append(&mut other.findings);
        self.findings
            .sort_by_key(|item| std::cmp::Reverse(item.level));
    }

    pub fn assess(&mut self, area: crate::health::Area, first: usize) {
        self.assessment.include(area, &self.findings[first..]);
    }
    pub fn advise(&mut self, suggestion: Advice) {
        if suggestion == Advice::Threat {
            self.advice.remove(&Advice::Security);
        }
        if suggestion == Advice::Security && self.advice.contains(&Advice::Threat) {
            return;
        }
        self.advice.insert(suggestion);
    }
    pub fn push(&mut self, level: Level, title: impl Into<String>, detail: impl Into<String>) {
        self.findings.push(Finding::new(level, title, detail));
    }
    pub fn error(&mut self, title: impl Into<String>, e: impl fmt::Display) {
        self.findings.push(Finding::error(title, e));
    }
    pub fn failure(title: impl Into<String>, e: impl fmt::Display) -> Self {
        let mut result = Self::default();
        result.error(title, e);
        result
    }
    pub fn level(&self) -> Level {
        let worst = self
            .findings
            .iter()
            .map(|f| f.level)
            .max()
            .unwrap_or(Level::Info);
        if self.restart {
            worst.max(Level::Warning)
        } else {
            worst
        }
    }
}

pub type Progress<'a> = dyn Fn(String) + 'a;

pub fn bytes(n: u64) -> String {
    let mut amount = n as f64;
    let mut unit = "o";
    for next in ["Ko", "Mo", "Go", "To"] {
        if amount < 1024. {
            break;
        }
        amount /= 1024.;
        unit = next;
    }
    if unit == "o" {
        format!("{n} o")
    } else {
        format!("{amount:.1} {unit}").replace('.', ",")
    }
}

#[derive(Clone, Debug, Default)]
pub struct Protection {
    pub mode: Option<String>,
    pub enabled: Option<bool>,
    pub realtime: Option<bool>,
    pub age: Option<u32>,
    pub quick_end: Option<time::OffsetDateTime>,
    pub full_end: Option<time::OffsetDateTime>,
}

impl Protection {
    pub fn active(&self) -> bool {
        self.enabled == Some(true)
            && self
                .mode
                .as_deref()
                .is_some_and(|s| s.eq_ignore_ascii_case("normal"))
    }

    pub fn confirms(
        &self,
        before: &Self,
        kind: Scan,
        start: time::OffsetDateTime,
        end: time::OffsetDateTime,
    ) -> bool {
        let (old, new) = match kind {
            Scan::Quick => (before.quick_end, self.quick_end),
            Scan::Full => (before.full_end, self.full_end),
        };
        let tolerance = time::Duration::seconds(1);
        self.active()
            && before.active()
            && end >= start
            && new.is_some_and(|latest| {
                latest >= start - tolerance
                    && latest <= end + tolerance
                    && old.is_none_or(|t| latest > t)
            })
    }
    pub fn report(&self, out: &mut ResultSet) {
        let mode = self.mode.as_deref().unwrap_or("indéterminé");
        let (level, msg) = if !self.active() {
            (
                Level::Warning,
                "Protection active non confirmée. Vérifiez votre antivirus dans Sécurité Windows.",
            )
        } else if self.realtime == Some(true) {
            (Level::Ok, "Protection en temps réel active.")
        } else {
            (
                Level::Warning,
                "Protection en temps réel désactivée ou non vérifiable.",
            )
        };
        out.push(level, "Microsoft Defender", format!("{mode} · {msg}"));
        let age = match self.age {
            Some(0) => "Mise à jour aujourd’hui.".into(),
            Some(1) => "Mise à jour il y a un jour.".into(),
            Some(n) if n < 65_535 => format!("Dernière mise à jour il y a {n} jours."),
            _ => "Date des définitions inconnue.".into(),
        };
        out.push(
            if matches!(self.age, Some(0..=2)) {
                Level::Ok
            } else {
                Level::Warning
            },
            "Signatures antivirus",
            age,
        );
        let display = |stamp: Option<time::OffsetDateTime>| {
            stamp
                .map(|t| {
                    crate::dates::timestamp(
                        t.to_offset(time::UtcOffset::local_offset_at(t).unwrap_or(t.offset())),
                    )
                })
                .unwrap_or_else(|| "inconnue".into())
        };
        out.push(
            Level::Info,
            "Dernières analyses terminées",
            format!(
                "Rapide · {}     Complète · {}",
                display(self.quick_end),
                display(self.full_end)
            ),
        );
    }
}

pub fn scan_outcome(code: Option<i32>, completed: bool, active: Option<usize>) -> Finding {
    let title = "Résultat de l’analyse";
    let (level, text) = match (code,completed,active) {
        (_,_,Some(n)) if n > 0 => (Level::Critical, format!("Menaces actives · {n}. Ouvrez Sécurité Windows pour intervenir.")),
        (Some(0),true,Some(0)) => (Level::Ok,"Analyse terminée. Defender ne signale aucune menace active. Consultez l’historique pour les éléments déjà traités.".into()),
        (Some(0),true,None) => (Level::Warning,"Analyse terminée, état des menaces non vérifiable.".into()),
        (Some(0),false,_) => (Level::Warning,"Fin de l’analyse non confirmée par Defender. Consultez Sécurité Windows.".into()),
        (Some(2),_,_) => (Level::Warning,"Defender demande une intervention ou a rencontré une erreur. Consultez Sécurité Windows.".into()),
        (code,_,_) => (Level::Error,format!("Analyse interrompue ou en échec (code {}).",code.map(|n|format!("0x{n:08X}")).unwrap_or_else(||"inconnu".into()))),
    };
    Finding::new(level, title, text)
}
