//! Changes apply to the current user only. A single journal in HKCU keeps
//! the exact pre-profile state, including values that did not exist.
use serde::{Deserialize, Serialize};
pub mod session;
pub const BALANCED: &str = "381b4222-f694-41f0-9685-ff5bb260df2e";
pub const SAVER: &str = "a1841308-3541-4fab-bc81-f71556f20b4a";
pub const PERFORMANCE: &str = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c";

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Profile {
    Gaming,
    Competitive,
    Lightweight,
    Recording,
    Balanced,
    Battery,
    Restore,
}

impl Profile {
    pub fn game(self) -> bool {
        matches!(self, Self::Gaming | Self::Competitive | Self::Recording)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Gaming => "Jeu",
            Self::Competitive => "Jeu compétitif",
            Self::Lightweight => "Bureau léger",
            Self::Recording => "Jeu + capture",
            Self::Balanced => "Équilibré",
            Self::Battery => "Autonomie",
            Self::Restore => "Restaurer",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Gaming => {
                "Active le mode Jeu et coupe la capture Xbox. Haute performance uniquement sur PC fixe alimenté et compatible."
            }
            Self::Competitive => {
                "Mode Jeu, capture et enregistrement en arrière-plan coupés, transparence et animations de la barre des tâches réduites. Haute performance sur PC fixe compatible."
            }
            Self::Lightweight => {
                "Plan équilibré, effets de transparence, animations de la barre des tâches et capture en arrière-plan désactivés. Conserve la capture manuelle d’origine."
            }
            Self::Recording => {
                "Active le mode Jeu et conserve les réglages de capture Xbox d’origine. Haute performance uniquement sur PC fixe alimenté et compatible."
            }
            Self::Balanced => {
                "Rétablit les réglages de capture et d’interface d’origine et privilégie le mode d’alimentation équilibré."
            }
            Self::Battery => {
                "Privilégie l’économie d’énergie, désactive les effets de transparence et la capture Xbox."
            }
            Self::Restore => {
                "Récupère les valeurs et le plan sauvegardés avant le premier profil Sentinel."
            }
        }
    }
}

pub const LABELS: [&str; 6] = [
    "Mode Jeu",
    "Capture Xbox",
    "Enregistrement Game DVR",
    "Effets de transparence",
    "Capture en arrière-plan",
    "Animations de la barre des tâches",
];

#[derive(Default, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub scheme: String,
    pub flags: [Option<u32>; LABELS.len()],
}

impl Settings {
    pub(crate) fn same_value(&self, index: usize, other: &Self) -> bool {
        if index == LABELS.len() {
            self.scheme == other.scheme
        } else {
            self.flags[index] == other.flags[index]
        }
    }

    pub fn describe(&self, index: usize) -> String {
        if index == LABELS.len() {
            return match self.scheme.as_str() {
                BALANCED => "Équilibré".into(),
                PERFORMANCE => "Haute performance".into(),
                SAVER => "Économie d’énergie".into(),
                other => format!("Personnalisé ({other})"),
            };
        }
        match self.flags[index] {
            Some(0) => "Désactivé".into(),
            Some(1) => "Activé".into(),
            Some(value) => format!("Valeur {value}"),
            None => "Défaut Windows".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Backup {
    // Keep ordinary profiles compatible with previous versions. No process
    // identifier, executable name or user path is stored in this journal.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub temporary: bool,
    pub machine: String,
    pub original: Settings,
    pub applied: Settings,
    pub pending: Option<Settings>,
}

// V5.2 knew four flags. For a legacy backup only, snapshot the two
// untouched settings as they are right now, including missing values.
pub fn decode_backup(text: &str, current: &[Option<u32>; LABELS.len()]) -> Result<Backup, String> {
    const INVALID: &str = "Sauvegarde de profil illisible. Aucun changement.";
    let mut raw: serde_json::Value = serde_json::from_str(text).map_err(|_| INVALID)?;
    let legacy = raw["original"]["flags"]
        .as_array()
        .is_some_and(|a| a.len() == 4);
    if legacy {
        for field in ["original", "applied", "pending"] {
            if field == "pending" && raw[field].is_null() {
                continue;
            }
            let flags = raw[field]["flags"]
                .as_array_mut()
                .filter(|a| a.len() == 4)
                .ok_or(INVALID)?;
            flags.extend(current[4..].iter().map(|v| serde_json::json!(v)));
        }
    }
    serde_json::from_value(raw).map_err(|_| INVALID.into())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Environment {
    pub machine: String,
    pub current: Settings,
    pub schemes: Vec<String>,
    pub desktop_ac: bool,
    pub backup: Option<Backup>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub temporary: bool,
    pub profile: Profile,
    pub env: Environment,
    pub target: Settings,
    pub note: Option<String>,
}

impl Plan {
    pub fn changes(&self) -> Vec<String> {
        LABELS
            .iter()
            .copied()
            .chain(["Alimentation"])
            .enumerate()
            .filter_map(|(i, name)| {
                let from = self.env.current.describe(i);
                let to = self.target.describe(i);
                (from != to).then(|| format!("{name}    {from}  →  {to}"))
            })
            .collect()
    }
}

impl Environment {
    pub fn plan(&self, profile: Profile) -> Result<Plan, String> {
        if self.machine.is_empty()
            || self
                .backup
                .as_ref()
                .is_some_and(|b| b.machine != self.machine)
        {
            return Err("La sauvegarde ne correspond pas à cet ordinateur.".into());
        }
        if self.backup.as_ref().is_some_and(|b| b.temporary) {
            if profile != Profile::Restore {
                return Err(
                    "Session de jeu interrompue. Restaurez les réglages avant de continuer.".into(),
                );
            }
            return self.session_restore();
        }
        if self.backup.as_ref().is_some_and(|b| b.pending.is_some()) && profile != Profile::Restore
        {
            return Err(
                "Une opération a été interrompue. Restaurez le profil avant de continuer.".into(),
            );
        }
        let original = self
            .backup
            .as_ref()
            .map(|b| &b.original)
            .unwrap_or(&self.current);
        let mut target = original.clone();
        let mut note = None;
        let desired = match profile {
            Profile::Gaming | Profile::Recording | Profile::Competitive => {
                target.flags[0] = Some(1);
                if profile == Profile::Competitive {
                    target.flags[1..].fill(Some(0));
                } else if profile == Profile::Gaming {
                    target.flags[1..3].fill(Some(0));
                }
                if self.desktop_ac && self.schemes.iter().any(|s| s == PERFORMANCE) {
                    PERFORMANCE
                } else {
                    note = Some(
                        "Haute performance ignorée. PC portable, type inconnu ou plan absent."
                            .into(),
                    );
                    &original.scheme
                }
            }
            Profile::Lightweight => {
                target.flags[3..].fill(Some(0));
                BALANCED
            }
            Profile::Battery => {
                target.flags[1..].fill(Some(0));
                if self.schemes.iter().any(|s| s == SAVER) {
                    SAVER
                } else {
                    note = Some(
                        "Plan d’économie absent. Le plan équilibré est utilisé s’il existe.".into(),
                    );
                    BALANCED
                }
            }
            Profile::Balanced => BALANCED,
            Profile::Restore if self.backup.is_some() => &original.scheme,
            Profile::Restore => return Err("Aucun profil à restaurer sur ce compte.".into()),
        };
        if self.schemes.iter().any(|s| s == desired) {
            target.scheme = desired.into();
        } else if profile == Profile::Restore {
            return Err(
                "Le plan sauvegardé n’est plus disponible. La sauvegarde reste intacte.".into(),
            );
        } else {
            note = Some("Plan demandé indisponible. Le plan actuel est conservé.".into());
            target.scheme.clone_from(&self.current.scheme);
        }
        if let Some(b) = &self.backup {
            // Do not silently overwrite settings the user changed since applying
            // the profile. An interrupted write may match either transaction end.
            let expected = |i| {
                self.current.same_value(i, &b.applied)
                    || b.pending
                        .as_ref()
                        .is_some_and(|s| self.current.same_value(i, s))
                    || self.current.same_value(i, &b.original)
            };
            for i in 0..=LABELS.len() {
                if !expected(i) && !self.current.same_value(i, &target) {
                    return Err(format!(
                        "{} modifié hors de Sentinel. Valeur attendue avant restauration : {}.",
                        LABELS.get(i).unwrap_or(&"Plan"),
                        b.applied.describe(i)
                    ));
                }
            }
        }
        Ok(Plan {
            temporary: false,
            profile,
            env: self.clone(),
            target,
            note,
        })
    }
}

pub trait Backend {
    fn inspect(&self) -> Result<Environment, String>;
    fn store(&mut self, backup: Option<&Backup>) -> Result<(), String>;
    fn write_flag(
        &mut self,
        index: usize,
        previous: Option<u32>,
        value: Option<u32>,
    ) -> Result<(), String>;
    fn write_scheme(&mut self, previous: &str, scheme: &str) -> Result<(), String>;
}

fn write_changes(
    backend: &mut impl Backend,
    from: &Settings,
    target: &Settings,
    written: &mut Settings,
) -> Result<(), String> {
    for (i, flag) in target.flags.iter().enumerate() {
        if *flag != from.flags[i] {
            backend.write_flag(i, from.flags[i], *flag)?;
            written.flags[i] = *flag;
        }
    }
    if from.scheme != target.scheme {
        backend.write_scheme(&from.scheme, &target.scheme)?;
        written.scheme.clone_from(&target.scheme);
    }
    if &backend.inspect()?.current != target {
        return Err("Vérification des réglages échouée.".into());
    }
    Ok(())
}

// Undo only writes we actually performed. A concurrent change in Windows
// Settings must survive even if it is the reason the transaction failed.
fn rollback(
    backend: &mut impl Backend,
    now: &Environment,
    written: &Settings,
) -> Result<(), String> {
    let current = backend.inspect()?;
    let mut failed = false;
    if written.scheme != now.current.scheme && current.current.scheme != now.current.scheme {
        failed |= backend
            .write_scheme(&written.scheme, &now.current.scheme)
            .is_err();
    }
    for (i, value) in written.flags.iter().enumerate().rev() {
        if *value != now.current.flags[i] && current.current.flags[i] != now.current.flags[i] {
            failed |= backend.write_flag(i, *value, now.current.flags[i]).is_err();
        }
    }
    let final_state = backend.inspect()?;
    if failed
        || (0..=LABELS.len()).any(|i| {
            !now.current.same_value(i, written) && !now.current.same_value(i, &final_state.current)
        })
    {
        return Err("Un réglage a été modifié entre-temps ou n’a pas pu être rétabli.".into());
    }
    backend.store(now.backup.as_ref())
}

pub fn apply(backend: &mut impl Backend, plan: &Plan) -> Result<(), String> {
    let now = backend.inspect()?;
    if &now.plan(plan.profile)? != plan {
        return Err("Le PC a changé depuis l’aperçu. Actualisez le profil.".into());
    }
    commit(backend, plan, now, || Ok(()))
}

fn commit(
    backend: &mut impl Backend,
    plan: &Plan,
    now: Environment,
    validate: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    if plan.target == now.current && plan.profile != Profile::Restore {
        return Ok(());
    }

    // Keep the original write set during a temporary restore. If a second
    // interruption occurs mid-restore, its target must not hide that set.
    let mut journal = if let Some(saved) = now.backup.as_ref().filter(|b| b.temporary) {
        saved.clone()
    } else {
        Backup {
            temporary: plan.temporary,
            machine: now.machine.clone(),
            original: now
                .backup
                .as_ref()
                .map(|b| b.original.clone())
                .unwrap_or_else(|| now.current.clone()),
            applied: now.current.clone(),
            pending: Some(plan.target.clone()),
        }
    };
    backend.store(Some(&journal))?;
    let before = backend.inspect()?;
    if before.backup.as_ref() != Some(&journal) {
        return Err("État ou sauvegarde modifiés. Aucun réglage appliqué.".into());
    }
    if before.current != now.current
        || before.desktop_ac != now.desktop_ac
        || before.machine != now.machine
        || before.schemes != now.schemes
    {
        backend.store(now.backup.as_ref())?;
        return Err("Le PC a changé. Aucun réglage appliqué.".into());
    }
    if let Err(reason) = validate() {
        backend.store(now.backup.as_ref())?;
        return Err(reason);
    }
    let mut written = now.current.clone();
    let result = write_changes(backend, &now.current, &plan.target, &mut written).and_then(|_| {
        journal.applied = plan.target.clone();
        journal.pending = None;
        let final_backup = (plan.profile != Profile::Restore).then_some(&journal);
        backend.store(final_backup)
    });
    if let Err(failure) = result {
        if plan.temporary && plan.profile == Profile::Restore {
            // A partial undo is safe to resume with the original journal.
            // Do not re-enable temporary settings that are already restored.
            return Err(format!("{failure} Restauration à reprendre dans Profils."));
        }
        return Err(match rollback(backend, &now, &written) {
            Ok(()) => format!("{failure} Changements annulés."),
            Err(e) => format!("{failure} Restauration incomplète ({e}). Vérifiez le profil."),
        });
    }
    Ok(())
}

pub fn memory_usage(rows: impl IntoIterator<Item = (String, u64)>) -> Vec<(String, u64, usize)> {
    let mut groups = std::collections::BTreeMap::new();
    for (name, size) in rows {
        if size == 0 || name.trim().is_empty() {
            continue;
        }
        let item = groups
            .entry(name.to_lowercase())
            .or_insert((name, 0u64, 0usize));
        item.1 = item.1.saturating_add(size);
        item.2 += 1;
    }
    let mut top: Vec<_> = groups.into_values().collect();
    top.sort_by_key(|(_, total, _)| std::cmp::Reverse(*total));
    top.truncate(5);
    top
}

#[test]
fn memory_sums_instances_and_ranks_groups_not_processes() {
    let rows = [
        ("app", 4),
        ("game", 8),
        ("APP", 6),
        ("foo", 1),
        ("bar", 2),
        ("idle", 0),
        ("", 100),
        ("z", 3),
        ("another", 5),
    ];
    let top = memory_usage(rows.map(|(n, b)| (n.into(), b)));
    assert_eq!(top.len(), 5);
    assert_eq!(top[0], ("app".into(), 10, 2));
    assert_eq!(top[1], ("game".into(), 8, 1));
    assert_eq!(top[4], ("bar".into(), 2, 1));
}
