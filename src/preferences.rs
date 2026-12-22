//! Single preference per confirmation. The backup has no writable path,
//! no program name and no arbitrary registry data. No elevation.
use crate::checks::{AUTOPLAY, EXPLORER};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Setting {
    Extensions,
    AutoPlay,
}

impl Setting {
    pub const ALL: [Setting; 2] = [Self::Extensions, Self::AutoPlay];
    pub fn key(self) -> (&'static str, &'static str) {
        match self {
            Self::Extensions => (EXPLORER, "HideFileExt"),
            Self::AutoPlay => (AUTOPLAY, "DisableAutoplay"),
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Extensions => "Afficher les extensions",
            Self::AutoPlay => "Désactiver la lecture automatique",
        }
    }
    pub fn target(self) -> u32 {
        match self {
            Self::Extensions => 0,
            Self::AutoPlay => 1,
        }
    }
    pub fn describe(self, v: Option<u32>) -> &'static str {
        match (self, v) {
            (_, None) => "Défaut Windows (valeur absente)",
            (Self::Extensions, Some(0)) => "Extensions visibles",
            (Self::Extensions, Some(1)) => "Extensions masquées",
            (Self::AutoPlay, Some(1)) => "Lecture automatique désactivée",
            (Self::AutoPlay, Some(0)) => "Lecture automatique autorisée",
            _ => "Valeur inattendue",
        }
    }
}

/// Preferences for future actions, never an instruction to start a job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    pub apps: crate::winget::Options,
    pub quick_scan: bool,
    pub optional: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            apps: Default::default(),
            quick_scan: true,
            optional: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Backup(pub Option<u32>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct State {
    pub current: Option<u32>,
    pub backup: Option<Backup>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    pub setting: Setting,
    pub before: State,
    pub after: Option<u32>,
}

impl State {
    pub fn plan(self, setting: Setting) -> Result<Option<Change>, String> {
        let target = Some(setting.target());
        if self.current.is_some_and(|v| v > 1) {
            return Err("Valeur inhabituelle. Aucune écriture proposée.".into());
        }
        let after = if let Some(Backup(initial)) = self.backup {
            if initial == target || initial.is_some_and(|v| v > 1) {
                return Err("Sauvegarde non valide. Aucun changement.".into());
            }
            if self.current != target && self.current != initial {
                return Err("Réglage modifié hors de Sentinel. Restauration suspendue.".into());
            }
            initial
        } else if self.current == target {
            return Ok(None);
        } else {
            target
        };
        Ok(Some(Change {
            setting,
            before: self,
            after,
        }))
    }
}

pub trait Backend {
    fn read(&self, setting: Setting) -> Result<State, String>;
    fn save(
        &mut self,
        setting: Setting,
        expected: Option<Backup>,
        data: Option<Backup>,
    ) -> Result<(), String>;
    fn write(
        &mut self,
        setting: Setting,
        previous: Option<u32>,
        next: Option<u32>,
    ) -> Result<(), String>;
}

impl Change {
    pub fn title(self) -> &'static str {
        if self.before.backup.is_some() {
            match self.setting {
                Setting::Extensions => "Restaurer les extensions",
                Setting::AutoPlay => "Restaurer la lecture automatique",
            }
        } else {
            self.setting.label()
        }
    }

    pub fn apply(self, io: &mut impl Backend) -> Result<(), String> {
        let setting = self.setting;
        if io.read(setting)?.plan(setting)? != Some(self) {
            return Err("Le réglage a changé. Refaites le diagnostic.".into());
        }
        let data = self.before.backup.unwrap_or(Backup(self.before.current));
        if self.before.backup.is_none() {
            io.save(setting, None, Some(data))?;
        }
        if io.read(setting)?
            != (State {
                current: self.before.current,
                backup: Some(data),
            })
        {
            return Err("État ou sauvegarde non confirmé. Aucune écriture du réglage.".into());
        }
        if self.before.current != self.after {
            io.write(setting, self.before.current, self.after)
                .map_err(|e| format!("{e} Sauvegarde conservée. Relancez le diagnostic."))?;
        }
        if io.read(setting)?
            != (State {
                current: self.after,
                backup: Some(data),
            })
        {
            return Err(
                "Résultat non confirmé. Relancez le diagnostic avant toute autre action.".into(),
            );
        }
        if self.before.backup.is_some() {
            io.save(setting, Some(data), None)?;
            if io.read(setting)?
                != (State {
                    current: self.after,
                    backup: None,
                })
            {
                return Err("La fin de la restauration n’a pas pu être confirmée.".into());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Debug)]
    struct Account {
        state: State,
        fail_save: bool,
        fail_write: bool,
        writes: usize,
    }
    impl Account {
        fn new(current: Option<u32>) -> Self {
            Self {
                state: State {
                    current,
                    backup: None,
                },
                fail_save: false,
                fail_write: false,
                writes: 0,
            }
        }
    }
    impl Backend for Account {
        fn read(&self, _: Setting) -> Result<State, String> {
            Ok(self.state)
        }
        fn save(
            &mut self,
            _: Setting,
            before: Option<Backup>,
            next: Option<Backup>,
        ) -> Result<(), String> {
            if self.fail_save || self.state.backup != before {
                return Err("save".into());
            }
            self.state.backup = next;
            Ok(())
        }
        fn write(
            &mut self,
            _: Setting,
            before: Option<u32>,
            next: Option<u32>,
        ) -> Result<(), String> {
            assert!(self.state.backup.is_some());
            if self.fail_write || self.state.current != before {
                return Err("write".into());
            }
            self.writes += 1;
            self.state.current = next;
            Ok(())
        }
    }
    #[test]
    fn reversible_even_when_registry_value_was_missing() {
        for setting in Setting::ALL {
            for original in [None, Some(1 - setting.target())] {
                let mut io = Account::new(original);
                let before = io.state;
                io.state
                    .plan(setting)
                    .unwrap()
                    .unwrap()
                    .apply(&mut io)
                    .unwrap();
                assert_eq!(io.state.current, Some(setting.target()));
                assert_eq!(io.state.backup, Some(Backup(original)));
                io.state
                    .plan(setting)
                    .unwrap()
                    .unwrap()
                    .apply(&mut io)
                    .unwrap();
                assert_eq!(io.state, before);
            }
            assert!(
                Account::new(Some(setting.target()))
                    .state
                    .plan(setting)
                    .unwrap()
                    .is_none()
            );
        }
    }

    #[test]
    fn lost_backup_or_changed_state_blocks_writes_and_allows_interrupted_recovery() {
        let mut io = Account::new(None);
        let change = io.state.plan(Setting::Extensions).unwrap().unwrap();
        io.fail_save = true;
        assert!(change.apply(&mut io).is_err());
        assert_eq!(io.writes, 0);
        io.fail_save = false;
        io.state.current = Some(1);
        assert!(change.apply(&mut io).is_err());
        io.state.current = None;
        io.fail_write = true;
        assert!(change.apply(&mut io).is_err());
        assert_eq!(io.state.backup, Some(Backup(None)));
        io.state
            .plan(Setting::Extensions)
            .unwrap()
            .unwrap()
            .apply(&mut io)
            .unwrap();
        assert_eq!(io.state.backup, None);
        assert_eq!(io.writes, 0);
    }

    #[test]
    fn reject_corrupt_preference_journals_and_foreign_updates() {
        for (current, initial) in [
            (Some(2), None),
            (Some(0), Some(9)),
            (Some(0), Some(0)),
            (Some(1), None),
        ] {
            let state = State {
                current,
                backup: Some(Backup(initial)),
            };
            assert!(state.plan(Setting::Extensions).is_err());
        }
    }
}
