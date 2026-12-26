use super::{Capture, Selection, csv};
use crate::{app::Message, monitor::Event};
use iced::{Task, futures::channel::oneshot};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    A,
    B,
}

impl Slot {
    pub fn letter(self) -> &'static str {
        match self {
            Self::A => "A",
            Self::B => "B",
        }
    }
}

type Loaded = Result<Option<Arc<Capture>>, &'static str>;

#[derive(Debug, Clone)]
pub enum Action {
    Toggle,
    Pick(Slot),
    Select(Slot, usize),
    Loaded(u64, Loaded),
    Cancel,
    Clear,
}

#[derive(Default)]
pub struct Imports {
    pub expanded: bool,
    pub first: Option<Selection>,
    pub second: Option<Selection>,
    pub notice: Option<&'static str>,
    pending: Option<(Slot, Arc<AtomicBool>)>,
    generation: u64,
}

impl Drop for Imports {
    fn drop(&mut self) {
        if let Some((_, cancel)) = &self.pending {
            cancel.store(true, Ordering::Relaxed);
        }
    }
}

fn choose(cancel: &AtomicBool) -> Loaded {
    #[cfg(windows)]
    let path = if cfg!(test) {
        None
    } else {
        crate::windows::storage::pick_capture()
            .map_err(|_| "Impossible d’ouvrir le sélecteur Windows.")?
    };
    #[cfg(not(windows))]
    let path: Option<std::path::PathBuf> = None;
    if cancel.load(Ordering::Relaxed) {
        return Err("Import annulé.");
    }
    path.as_deref()
        .map(|path| csv::load(path, cancel).map(Arc::new))
        .transpose()
}

impl Imports {
    pub fn pending(&self) -> Option<Slot> {
        self.pending.as_ref().map(|(slot, _)| *slot)
    }

    fn selection(&mut self, slot: Slot) -> &mut Option<Selection> {
        match slot {
            Slot::A => &mut self.first,
            Slot::B => &mut self.second,
        }
    }

    fn finished(&mut self, generation: u64, result: Loaded) {
        if generation != self.generation {
            return;
        }
        let Some((slot, cancel)) = self.pending.take() else {
            return;
        };
        if cancel.load(Ordering::Relaxed) {
            self.notice = Some("Import annulé. Captures précédentes conservées.");
            return;
        }
        match result {
            Ok(Some(capture)) if !capture.streams.is_empty() => {
                *self.selection(slot) = Some(Selection { capture, index: 0 });
                if slot == Slot::A {
                    self.second = None;
                }
                self.notice = None;
            }
            Ok(Some(_)) => self.notice = Some("Capture sans intervalle."),
            Ok(None) => self.notice = None,
            Err(e) => self.notice = Some(e),
        }
    }

    pub(crate) fn update(&mut self, event: Action) -> Task<Message> {
        match event {
            Action::Loaded(id, result) => self.finished(id, result),
            Action::Cancel => {
                if let Some((_, cancel)) = &self.pending {
                    cancel.store(true, Ordering::Relaxed);
                    self.notice =
                        Some("Annulation en cours. Si le sélecteur est ouvert, fermez-le.");
                }
            }
            Action::Toggle => self.expanded = !self.expanded,
            _ if !self.expanded || self.pending.is_some() => {}
            Action::Clear => {
                self.first = None;
                self.second = None;
                self.notice = None;
            }
            Action::Select(slot, index) => {
                if let Some(selected) = self.selection(slot)
                    && index < selected.capture.streams.len()
                {
                    selected.index = index;
                }
            }
            Action::Pick(Slot::B) if self.first.is_none() => {}
            Action::Pick(slot) => {
                let cancel = Arc::new(AtomicBool::new(false));
                let (send, receive) = oneshot::channel();
                self.generation = self.generation.wrapping_add(1);
                let id = self.generation;
                self.notice = None;
                self.pending = Some((slot, cancel.clone()));
                if std::thread::Builder::new()
                    .name("presentmon-csv".into())
                    .spawn(move || {
                        let _ = send.send(choose(&cancel));
                    })
                    .is_err()
                {
                    self.finished(id, Err("Impossible de lancer la lecture."));
                } else {
                    return Task::perform(receive, move |result| {
                        Message::Monitor(Event::Frames(Action::Loaded(
                            id,
                            result.unwrap_or(Err("Lecture interrompue.")),
                        )))
                    });
                }
            }
        }
        Task::none()
    }
}
