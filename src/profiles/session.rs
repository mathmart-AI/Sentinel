//! Explicit, interactive game sessions. Only touched HKCU flags are eligible
//! for restoration. Neither the executable nor its PID is persisted.
#[cfg(any(windows, all(test, not(feature = "store"))))]
use super::{Backend, Backup, commit};
use super::{Environment, Plan, Profile};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Game {
    pub name: String,
    pub pid: u32,
    pub created: u64,
}

impl std::fmt::Display for Game {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} · PID {}", self.name, self.pid)
    }
}

#[derive(Clone, Debug)]
pub struct Stop(Arc<AtomicBool>);

impl PartialEq for Stop {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
impl Eq for Stop {}

impl Stop {
    pub fn request(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
    pub fn requested(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub game: Game,
    pub plan: Plan,
    pub stop: Stop,
}

impl Request {
    pub fn new(game: Game, plan: Plan) -> Self {
        Self {
            game,
            plan,
            stop: Stop(Arc::new(AtomicBool::new(false))),
        }
    }
}

impl Environment {
    pub fn session_plan(&self, profile: Profile) -> Result<Plan, String> {
        if self.backup.is_some() {
            return Err("Restaurez d’abord le profil sauvegardé. Il ne sera pas remplacé.".into());
        }
        if !profile.game() {
            return Err("Choisissez un profil de jeu.".into());
        }
        let mut plan = self.plan(profile)?;
        plan.temporary = true;
        plan.target.scheme.clone_from(&self.current.scheme);
        plan.note = Some("Le plan d’alimentation ne change pas. Certains réglages peuvent ne prendre effet qu’au prochain lancement du jeu.".into());
        if plan.target == self.current {
            return Err("Ces réglages sont déjà actifs. Pas de session à ouvrir.".into());
        }
        Ok(plan)
    }

    pub(super) fn session_restore(&self) -> Result<Plan, String> {
        let saved = self
            .backup
            .as_ref()
            .filter(|b| b.temporary)
            .ok_or("Sauvegarde temporaire absente.")?;
        let applied = saved.pending.as_ref().unwrap_or(&saved.applied);
        let mut target = self.current.clone();
        let mut skipped = false;
        for (i, flag) in target.flags.iter_mut().enumerate() {
            if applied.flags[i] != saved.original.flags[i] {
                if *flag == applied.flags[i] {
                    *flag = saved.original.flags[i];
                } else if *flag != saved.original.flags[i] {
                    skipped = true;
                }
            }
        }
        let note = skipped.then(|| {
            "Modifications externes conservées. Seuls les réglages encore attribuables à la session seront restaurés.".into()
        });
        Ok(Plan {
            profile: Profile::Restore,
            env: self.clone(),
            target,
            temporary: true,
            note,
        })
    }
}

#[cfg(any(windows, all(test, not(feature = "store"))))]
pub fn run(
    backend: &mut impl Backend,
    request: &Request,
    mut alive: impl FnMut(u32) -> Result<bool, String>,
    progress: &crate::model::Progress,
) -> Result<(Environment, bool), String> {
    let now = backend.inspect()?;
    let plan = &request.plan;
    if now.session_plan(plan.profile)? != *plan || request.stop.requested() || !alive(0)? {
        return Err(
            "Jeu arrêté, session annulée ou aperçu obsolète. Aucun réglage appliqué.".into(),
        );
    }
    let expected = Backup {
        temporary: true,
        machine: now.machine.clone(),
        original: now.current.clone(),
        applied: plan.target.clone(),
        pending: None,
    };
    // Saving and re-reading the journal can take long enough for the game
    // to exit. Validate the same opened instance again just before writing.
    commit(backend, plan, now, || {
        if request.stop.requested() || !alive(0)? {
            return Err("Session terminée avant application. Aucun changement.".into());
        }
        Ok(())
    })?;
    let observed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        progress("Session active. Restauration à la fermeture du jeu ou sur demande.".into());
        while !request.stop.requested() && alive(500)? {}
        Ok::<(), String>(())
    }));
    let lost = !matches!(observed, Ok(Ok(())));
    let env = backend.inspect()?;
    if env.backup.as_ref() != Some(&expected) {
        return Err("Sauvegarde de session modifiée. Vérifiez les réglages dans Profils.".into());
    }
    let restore = env.plan(Profile::Restore)?;
    let preserved = restore.note.is_some();
    super::apply(backend, &restore)?;
    let after = backend.inspect()?;
    if after.current != restore.target || after.backup.is_some() {
        return Err("Restauration à vérifier dans Profils.".into());
    }
    if lost {
        progress("Suivi du jeu interrompu. Profil restauré par précaution.".into());
    }
    Ok((after, preserved || lost))
}
