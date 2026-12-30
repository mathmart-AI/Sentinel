//! A read is not a measurement. Only a confirmed, successful assessment
//! carries both a report and conditions captured by the interactive account.
use super::*;
use crate::model::{AdminTask, Job, Level, ResultSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Conditions {
    pub context: Context,
    pub settings: Option<ProfileState>,
}

#[derive(Default)]
pub struct Panel {
    pub book: Journal,
    pub selection: series::Selection,
    pub recent: Option<Report>,
    pub blocked: bool,
}

pub struct Work {
    dir: PathBuf,
    before: Journal,
}

impl Panel {
    pub fn load(&mut self, dir: &Path) {
        match Journal::load(dir) {
            Ok(book) => {
                self.book = book;
                self.blocked = false;
            }
            Err(_) => self.blocked = true,
        }
    }

    pub fn validate(&self, job: &Job) -> Result<(), String> {
        if self.blocked && !matches!(job, Job::ReadBenchmark) {
            return Err("Historique inaccessible. Vérifiez benchmark-v2.json (ou v1 avant migration) avant de rouvrir Sentinel.".into());
        }
        if let Job::EditBenchmark(action) = job {
            self.book.clone().update(*action)?;
        }
        Ok(())
    }

    pub fn work(&self, job: &Job, dir: Option<&Path>) -> Option<Work> {
        if !self.blocked
            && (matches!(
                job,
                Job::Admin(AdminTask::Benchmark) | Job::EditBenchmark(_)
            ) || (matches!(job, Job::Apply(_)) && !self.book.runs.is_empty()))
        {
            Some(Work {
                dir: dir?.to_owned(),
                before: self.book.clone(),
            })
        } else {
            None
        }
    }

    pub fn finish(&mut self, job: &Job, result: &mut ResultSet) {
        if matches!(
            job,
            Job::ReadBenchmark | Job::Admin(AdminTask::Benchmark) | Job::EditBenchmark(_)
        ) {
            self.recent = if result.level() < Level::Error && result.benchmark.is_none() {
                result.winsat.take()
            } else {
                None
            };
        }
        if let Some(new) = result.benchmark.take() {
            self.book = *new;
            self.selection.preview = None;
            self.selection.summary = false;
            self.selection
                .marked
                .retain(|t| self.book.find(Some(*t)).is_some());
        }
    }
}

impl Work {
    /// The journal is never forwarded to the elevated worker. Read it again
    /// here, off the UI thread, after collecting the live conditions.
    pub fn preflight(&self, now: Stamp, current: &Conditions) -> Result<(), &'static str> {
        if Journal::load(&self.dir).as_ref().ok() != Some(&self.before) {
            return Err("Historique modifié ou inaccessible. Aucun test lancé. Rouvrez Sentinel.");
        }
        if self.before.awaiting_c() && !self.before.return_matches(now, current.settings.as_ref()) {
            return Err(
                "Retour aux réglages de A non confirmé. Aucun test lancé. Vérifiez les profils ou choisissez « Ignorer C » pour conserver A et B.",
            );
        }
        Ok(())
    }

    pub fn finish(self, job: &Job, result: &mut ResultSet) {
        let success = result.level() < Level::Error;
        if !success && !matches!(job,Job::Apply(p) if p.profile==Profile::Restore) {
            return;
        }
        let mut book = self.before.clone();
        let updated = match job {
            Job::Apply(plan)
                if plan.profile == Profile::Restore
                    && book.restoration(
                        Stamp::local(crate::dates::local_now()),
                        plan,
                        result.environment.as_ref(),
                        success,
                    ) =>
            {
                Ok("État de la restauration enregistré.")
            }
            Job::Apply(_) if !success => return,
            Job::Apply(plan) => {
                if !book.changed(
                    Stamp::local(crate::dates::local_now()),
                    plan,
                    result.environment.as_ref(),
                ) {
                    return;
                }
                Ok("Changement vérifié et rattaché à l’historique.")
            }
            Job::Admin(AdminTask::Benchmark) => match (&result.winsat, result.measured.take()) {
                (Some(report), Some(conditions)) => book
                    .record(report.clone(), conditions.context, conditions.settings)
                    .map(|_| "Essai enregistré sur ce compte."),
                _ => Err("Mesure non vérifiée. Aucun nouvel essai."),
            },
            Job::EditBenchmark(selection) => book.update(*selection).map(|_| match selection {
                Select::Remove(_) => "Mesure retirée de Sentinel. Le bilan Windows est conservé.",
                Select::Compare(_) => "Comparaison enregistrée.",
                Select::SkipReturn(_) => "Essai C ignoré. Mesures A et B conservées.",
                Select::Pin(_) => "Référence A enregistrée.",
            }),
            _ => return,
        };
        match updated {
            Err(e) => result.error("Historique inchangé", e),
            Ok(_) if book.save(&self.dir, &self.before).is_err() => result.push(
                Level::Warning,
                "Historique du benchmark inchangé",
                "Enregistrement impossible. Vérifiez l’espace disponible et les fichiers du benchmark puis rouvrez Sentinel.",
            ),
            Ok(text) => {
                result.benchmark = Some(Box::new(book));
                if !matches!(job, Job::Apply(_)) {
                    result.push(Level::Ok, job.title(), text);
                }
            }
        }
    }
}
