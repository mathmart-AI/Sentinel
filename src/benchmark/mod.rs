//! Local, user-initiated WinSAT measurements. Neither the PC health index nor
//! the (no longer representative) D3D score is part of this comparison.
mod archive;
mod panel;
mod recovery;
mod series;
pub use panel::{Conditions, Panel};
pub use recovery::ReturnState;
pub use series::{Analysis, Choice, Event};
#[cfg(test)]
mod tests;

use crate::profiles::{Environment, Plan, Profile, Settings};
use serde::{Deserialize, Serialize};
use time::{OffsetDateTime, PrimitiveDateTime};

pub const METRICS: [&str; 5] = [
    "Indice WinSAT",
    "Processeur",
    "Mémoire",
    "Disque principal",
    "Bureau graphique",
];
pub const MAX_RUNS: usize = 30;
pub const MAX_LOAD: u8 = 25;

// Windows records local wall time (ordinal day and milliseconds since midnight)
// in SystemEnvironment/ExecDateTOD. Never parse the localized Friendly label.
#[derive(Clone, Copy, Debug, Eq, PartialEq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Stamp(i64);

impl Stamp {
    pub fn parse(raw: &str) -> Option<Self> {
        let (days, ms) = raw.trim().split_once(':')?;
        if days.len() > 7
            || ms.len() > 8
            || !days.bytes().chain(ms.bytes()).all(|b| b.is_ascii_digit())
        {
            return None;
        }
        let days = days.parse::<i64>().ok()?;
        let ms = ms.parse::<i64>().ok()?;
        if ms >= 86_400_000 {
            return None;
        }
        let stamp = Self((days - 719_163) * 86_400_000 + ms);
        stamp.valid().then_some(stamp)
    }
    pub fn local(now: OffsetDateTime) -> Self {
        let wall = PrimitiveDateTime::new(now.date(), now.time()).assume_utc();
        Self((wall.unix_timestamp_nanos() / 1_000_000) as i64)
    }
    fn valid(self) -> bool {
        // 2006 .. 9999. Reject invalid dates even when loading a local archive.
        (1_136_073_600_000..253_402_300_800_000).contains(&self.0)
    }
    pub fn display(self) -> String {
        match OffsetDateTime::from_unix_timestamp_nanos(i128::from(self.0) * 1_000_000) {
            Ok(d) => format!("{}:{:02}", crate::dates::timestamp(d), d.second()),
            Err(_) => "Date inconnue".into(),
        }
    }
}

// Store tenths, never floating-point differences or percentages.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
pub struct Score(u8);

impl Score {
    pub fn parse(n: f32) -> Option<Self> {
        let scaled = n * 10.;
        ((1.0..=9.9).contains(&n) && (scaled - scaled.round()).abs() < 0.001)
            .then(|| Self(scaled.round() as u8))
    }
    pub fn display(self) -> String {
        format!("{},{}", self.0 / 10, self.0 % 10)
    }
    pub fn delta(self, after: Self) -> String {
        let n = i16::from(after.0) - i16::from(self.0);
        let sign = match n.cmp(&0) {
            std::cmp::Ordering::Less => "−",
            std::cmp::Ordering::Equal => "",
            std::cmp::Ordering::Greater => "+",
        };
        format!("{sign}{},{} pt", n.abs() / 10, n.abs() % 10)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Report {
    pub when: Stamp,
    pub scores: [Option<Score>; 5],
}

impl Report {
    pub fn complete(&self) -> bool {
        self.when.valid()
            && self
                .scores
                .iter()
                .all(|s| s.is_some_and(|n| (10..=99).contains(&n.0)))
    }

    pub fn check_new(
        &self,
        previous: Option<Stamp>,
        start: Stamp,
        end: Stamp,
        elapsed_ms: i64,
    ) -> Result<(), &'static str> {
        if !self.complete() {
            return Err("Bilan WinSAT incomplet. Aucun nouvel essai.");
        }
        if !start.valid()
            || !end.valid()
            || end < start
            || (end.0 - start.0).abs_diff(elapsed_ms) > 2_000
            || self.when < start
            || self.when > end
            || previous.is_some_and(|old| old >= self.when)
        {
            return Err("Bilan ancien ou horaire incertain. La référence reste inchangée.");
        }
        Ok(())
    }
}

/// Never persist Environment/Backup (they include the machine identifier).
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Context {
    pub build: Option<String>,
    pub cpu: Option<String>,
    pub memory: Option<String>,
    pub disk: Option<String>,
    pub disk_key: Option<[u8; 32]>,
    pub graphics: Option<String>,
    pub drivers: Option<String>,
    pub scheme: Option<String>,
    pub load: Option<u8>,
}

impl Context {
    pub fn reason(&self, b: &Self, index: usize) -> Option<&'static str> {
        let different = |a: &Option<String>, b: &Option<String>| a.is_none() || a != b;
        if different(&self.build, &b.build) {
            return Some("Build Windows différente ou inconnue");
        }
        if !matches!(
            (self.load, b.load),
            (Some(x), Some(y)) if x <= MAX_LOAD && y <= MAX_LOAD && x.abs_diff(y) <= 15
        ) {
            return Some("Charge initiale élevée, variable ou inconnue");
        }
        if self.scheme.is_none() || b.scheme.is_none() {
            return Some("Alimentation inconnue");
        }
        if matches!(index, 0..=2) && different(&self.cpu, &b.cpu) {
            return Some("Processeur différent ou inconnu");
        }
        if matches!(index, 0..=2) && different(&self.memory, &b.memory) {
            return Some("Mémoire différente ou inconnue");
        }
        if matches!(index, 0 | 3)
            && (different(&self.disk, &b.disk)
                || self.disk_key.is_none()
                || self.disk_key != b.disk_key)
        {
            return Some("Disque différent ou inconnu");
        }
        if matches!(index, 0 | 4) {
            if different(&self.graphics, &b.graphics) {
                return Some("Carte graphique différente ou inconnue");
            }
            if different(&self.drivers, &b.drivers) {
                return Some("Pilote graphique différent ou inconnu");
            }
        }
        None
    }
    pub fn power(&self) -> &'static str {
        match self.scheme.as_deref() {
            Some(crate::profiles::BALANCED) => "Équilibré",
            Some(crate::profiles::PERFORMANCE) => "Haute performance",
            Some(crate::profiles::SAVER) => "Économie d’énergie",
            Some(_) => "Personnalisé",
            None => "Plan inconnu",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Run {
    pub report: Report,
    pub context: Context,
    pub profile: Option<Profile>,
    // 6.5 recorded only a profile name. Never infer a fingerprint from it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings: Option<[u8; 32]>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Applied {
    pub when: Stamp,
    pub profile: Profile,
    pub changed: [bool; 7],
    settings: [u8; 32],
}

pub fn settings_key(settings: &Settings) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    hash.update(settings.scheme.as_bytes());
    for value in settings.flags {
        hash.update([u8::from(value.is_some())]);
        hash.update(value.unwrap_or_default().to_le_bytes());
    }
    hash.finalize().into()
}

/// A pre-existing profile can only be inferred when a permanent, verified
/// backup exists and exactly one profile matches every live setting.
/// Neither the backup nor the machine ID leaves this method.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfileState {
    key: [u8; 32],
    matching: Option<Profile>,
    applied: bool,
    restored: bool,
}

impl ProfileState {
    pub fn identify(env: &Environment) -> Self {
        let applied = env.backup.as_ref().is_some_and(|b| {
            b.machine == env.machine
                && !b.temporary
                && b.pending.is_none()
                && b.applied == env.current
        });
        let mut profiles = [
            Profile::Gaming,
            Profile::Recording,
            Profile::Competitive,
            Profile::Balanced,
            Profile::Battery,
            Profile::Lightweight,
        ]
        .into_iter()
        .filter(|p| applied && env.plan(*p).is_ok_and(|plan| plan.target == env.current));
        let first = profiles.next();
        let matching = if profiles.next().is_none() {
            first
        } else {
            None
        };
        Self {
            key: settings_key(&env.current),
            matching,
            applied,
            restored: env.backup.is_none(),
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Journal {
    pub runs: Vec<Run>,
    pub reference: Option<Stamp>,
    pub after: Option<Stamp>,
    pub changes: Vec<Applied>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recovery: Option<recovery::Return>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Select {
    Pin(Stamp),
    Compare(Stamp),
    SkipReturn(Stamp),
    Remove(Stamp),
}

impl Journal {
    pub fn find(&self, id: Option<Stamp>) -> Option<&Run> {
        self.runs.iter().find(|r| Some(r.report.when) == id)
    }
    pub fn update(&mut self, selection: Select) -> Result<(), &'static str> {
        let id = match selection {
            Select::Pin(t) | Select::Compare(t) | Select::SkipReturn(t) | Select::Remove(t) => t,
        };
        if self.find(Some(id)).is_none() {
            return Err("Essai introuvable.");
        }
        match selection {
            Select::Pin(_) => {
                self.recovery = None;
                self.reference = Some(id);
                if self.after.is_some_and(|b| b <= id) {
                    self.after = None;
                }
            }
            Select::Compare(_) => {
                if !self.reference.is_some_and(|a| a < id) {
                    return Err("Choisissez une référence A antérieure à B.");
                }
                self.after = Some(id);
                self.recovery = None;
            }
            Select::SkipReturn(_) => {
                if self.after != Some(id) || !self.awaiting_c() {
                    return Err("Aucun essai C en attente pour cette paire.");
                }
                self.recovery = None;
            }
            Select::Remove(_) => {
                if [self.reference, self.after, self.return_id()].contains(&Some(id)) {
                    self.recovery = None;
                }
                self.runs.retain(|r| r.report.when != id);
                if self.reference == Some(id) {
                    self.reference = None;
                    self.after = None;
                }
                if self.after == Some(id) {
                    self.after = None;
                }
                self.trim_changes();
            }
        }
        Ok(())
    }
    fn trim_changes(&mut self) {
        self.changes
            .retain(|c| self.runs.first().is_some_and(|a| a.report.when < c.when));
    }
    pub fn record(
        &mut self,
        report: Report,
        context: Context,
        current: Option<ProfileState>,
    ) -> Result<(), &'static str> {
        if !report.complete()
            || self
                .runs
                .last()
                .is_some_and(|r| r.report.when >= report.when)
        {
            return Err("Ce bilan est incomplet ou déjà connu.");
        }
        let third = self.awaiting_c();
        if third
            && (!self.recovery_valid()
                || !self.recovery.as_ref().is_some_and(|r| r.when < report.when)
                || !current.as_ref().is_some_and(|s| {
                    s.restored && self.find(self.reference).and_then(|a| a.settings) == Some(s.key)
                }))
        {
            return Err(
                "Retour aux réglages de A non confirmé. Mesure C écartée, A et B conservées.",
            );
        }
        if self.runs.len() >= MAX_RUNS {
            let index = self
                .runs
                .iter()
                .position(|r| {
                    Some(r.report.when) != self.reference
                        && (!third || Some(r.report.when) != self.after)
                })
                .ok_or("Historique complet.")?;
            self.runs.remove(index);
            self.trim_changes();
        }
        let settings = current.as_ref().map(|s| s.key);
        let profile = current.and_then(|state| {
            self.changes
                .last()
                .filter(|c| {
                    c.when < report.when
                        && c.settings == state.key
                        && (state.applied || c.profile == Profile::Restore)
                })
                .map(|c| c.profile)
                .or(state.matching)
        });
        if third {
            if let Some(recovery) = &mut self.recovery {
                recovery.third = Some(report.when);
            }
        } else if self.reference.is_some() {
            self.recovery = None;
            self.after = Some(report.when);
        } else {
            self.reference = Some(report.when);
            self.after = None;
        }
        self.runs.push(Run {
            report,
            context,
            profile,
            settings,
        });
        Ok(())
    }
    pub fn changed(&mut self, when: Stamp, plan: &Plan, verified: Option<&Environment>) -> bool {
        let Some(now) = verified else { return false };
        if self.runs.last().is_none_or(|r| r.report.when >= when)
            || self.changes.last().is_some_and(|c| c.when >= when)
            || now.machine != plan.env.machine
            || now.current != plan.target
            || now.current == plan.env.current
            || plan.temporary
            || (plan.profile != Profile::Restore && !ProfileState::identify(now).applied)
            || (plan.profile == Profile::Restore && now.backup.is_some())
        {
            return false;
        }
        let changed = std::array::from_fn(|i| !plan.env.current.same_value(i, &plan.target));
        self.recovery = None;
        if self.changes.len() >= MAX_RUNS {
            self.changes.remove(0);
        }
        self.changes.push(Applied {
            when,
            profile: plan.profile,
            changed,
            settings: settings_key(&now.current),
        });
        true
    }
}
