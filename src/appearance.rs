//! Appearance is independent of maintenance profiles, history and permissions.
use std::fmt;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

impl Appearance {
    pub const ALL: [Self; 3] = [Self::System, Self::Light, Self::Dark];

    pub fn dark(self, system_dark: bool) -> bool {
        match self {
            Self::System => system_dark,
            Self::Light => false,
            Self::Dark => true,
        }
    }

    #[cfg(any(windows, test))]
    pub fn from_code(value: u32) -> Self {
        match value {
            1 => Self::Light,
            2 => Self::Dark,
            _ => Self::System,
        }
    }

    #[cfg(any(windows, test))]
    pub fn code(self) -> u32 {
        match self {
            Self::System => 0,
            Self::Light => 1,
            Self::Dark => 2,
        }
    }
}

impl fmt::Display for Appearance {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::System => "Système",
            Self::Light => "Clair",
            Self::Dark => "Sombre",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        app::{App, Message, Page},
        model::Job,
    };

    #[test]
    fn overrides_follow_only_the_selected_mode() {
        for mode in Appearance::ALL {
            assert_eq!(Appearance::from_code(mode.code()), mode);
        }
        assert_eq!(Appearance::from_code(u32::MAX), Appearance::System);
        for system in [false, true] {
            assert_eq!(Appearance::System.dark(system), system);
            assert!(!Appearance::Light.dark(system));
            assert!(Appearance::Dark.dark(system));
        }
    }

    #[test]
    fn appearance_is_available_during_work_without_triggering_a_job() {
        let mut app = App::default();
        app.page = Page::Devices;
        app.busy = Some(Job::Inventory);
        app.step = "Inventaire".into();
        for (msg, dark) in [
            (Message::SystemDark(true), true),
            (Message::Appearance(Appearance::Light), false),
            (Message::SystemDark(false), false),
            (Message::Appearance(Appearance::Dark), true),
            (Message::Appearance(Appearance::System), false),
        ] {
            assert_eq!(app.update(msg).units(), 0);
            assert_eq!(app.theme().extended_palette().is_dark, dark);
            assert_eq!(app.page, Page::Devices);
            assert_eq!(app.busy, Some(Job::Inventory));
            assert_eq!(app.step, "Inventaire");
            assert!(app.notice.is_none() && app.entries.is_empty() && app.admin.is_none());
        }
    }
}
