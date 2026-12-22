//! Changes apply to the current user only. A single journal in HKCU keeps
//! the exact pre-profile state, including values that did not exist.
use serde::{Deserialize, Serialize};
pub const BALANCED: &str = "381b4222-f694-41f0-9685-ff5bb260df2e";
pub const SAVER: &str = "a1841308-3541-4fab-bc81-f71556f20b4a";
pub const PERFORMANCE: &str = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Profile {
    Gaming,
    Recording,
    Balanced,
    Battery,
    Restore,
}

impl Profile {
    pub fn name(self) -> &'static str {
        match self {
            Self::Gaming => "Jeu",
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

pub const LABELS: [&str; 4] = [
    "Mode Jeu",
    "Capture Xbox",
    "Enregistrement Game DVR",
    "Effets de transparence",
];

#[derive(Default, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub scheme: String,
    pub flags: [Option<u32>; 4],
}

impl Settings {
    fn same_value(&self, index: usize, other: &Self) -> bool {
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
    pub machine: String,
    pub original: Settings,
    pub applied: Settings,
    pub pending: Option<Settings>,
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
            Profile::Gaming | Profile::Recording => {
                target.flags[0] = Some(1);
                if profile == Profile::Gaming {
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
            Profile::Battery => {
                target.flags[1..4].fill(Some(0));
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
    if plan.target == now.current && plan.profile != Profile::Restore {
        return Ok(());
    }

    let mut journal = Backup {
        machine: now.machine.clone(),
        original: now
            .backup
            .as_ref()
            .map(|b| b.original.clone())
            .unwrap_or_else(|| now.current.clone()),
        applied: now.current.clone(),
        pending: Some(plan.target.clone()),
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
    let mut written = now.current.clone();
    let result = write_changes(backend, &now.current, &plan.target, &mut written).and_then(|_| {
        journal.applied = plan.target.clone();
        journal.pending = None;
        let final_backup = (plan.profile != Profile::Restore).then_some(&journal);
        backend.store(final_backup)
    });
    if let Err(failure) = result {
        return Err(match rollback(backend, &now, &written) {
            Ok(()) => format!("{failure} Changements annulés."),
            Err(e) => format!("{failure} Restauration incomplète ({e}). Vérifiez le profil."),
        });
    }
    Ok(())
}
