use super::{App, Message, Page, Startup, Task, window};
#[cfg(all(windows, not(test)))]
use crate::watch::Snapshot;
use crate::watch::{Event, Later, Probe, Shortcut};
use std::time::Instant;

impl App {
    #[cfg(all(windows, not(test)))]
    pub(super) fn load_watch(&mut self) -> Task<Message> {
        let (settings, reminder) = crate::windows::watch_settings();
        self.watch.settings = settings;
        self.watch.schedule.later = reminder;
        Task::batch([self.update_icon(), self.read_space(false)])
    }

    pub(super) fn defer_offer(&mut self) {
        let Some(release) = self.startup_offer() else {
            return;
        };
        let later = Later::new(
            &release.version,
            time::OffsetDateTime::now_utc().unix_timestamp(),
        );
        #[cfg(all(windows, not(test)))]
        {
            self.watch.reminder_unsaved = crate::windows::save_reminder(&later).is_err();
        }
        self.watch.schedule.later = Some(later);
    }

    pub(super) fn respect_reminder(&mut self, version: &str) {
        if self.watch.schedule.deferred(version) {
            self.startup = Startup::Idle;
        }
    }

    fn watch_clear(&self) -> bool {
        self.confirmation.is_none()
            && self.support.is_none()
            && !self.storage.previewing()
            && self.programs.plan.is_none()
    }

    pub(crate) fn periodic_due(&self, now: Instant) -> bool {
        self.watch.settings.periodic
            && self.idle()
            && self.watch_clear()
            && !self.monitor.recording()
            && self.watch.schedule.due(now)
    }

    pub(super) fn watch_tick(&mut self, tick: bool) -> Task<Message> {
        // Never start a network request on every UI frame. Coalesce missed
        // deadlines after sleep; do not interleave with a pending decision.
        if self.watch.settings.tray
            && self.watch.tray_ready == Some(true)
            && let Some(release) = self.startup_offer()
            && self.watch.notified.as_ref() != Some(&release.version)
        {
            let version = release.version.clone();
            self.tip(
                format!("Sentinel {version} est disponible."),
                Shortcut::Updates,
            );
            self.watch.notified = Some(version);
        }
        if tick {
            #[cfg(all(windows, not(test)))]
            if self.periodic_due(Instant::now()) {
                let check = self.check_on_open(crate::windows::latest_release);
                if self.watch.schedule.probing.is_some() {
                    self.watch.schedule.probing = Some(Probe::Periodic);
                }
                return Task::batch([check, self.read_space(false)]);
            }
            return self.read_space(false);
        }
        Task::none()
    }

    fn read_space(&mut self, force: bool) -> Task<Message> {
        if !self.watch.settings.space {
            return Task::none();
        }
        #[cfg(all(windows, not(test)))]
        if let Some(id) = self.watch.space.start(Instant::now(), force) {
            let (send, receive) = iced::futures::channel::oneshot::channel();
            let _ = std::thread::Builder::new()
                .name("sentinel-space".into())
                .spawn(move || {
                    let _ = send.send(crate::windows::storage::watch_space());
                });
            return Task::perform(
                async move {
                    receive.await.unwrap_or_else(|_| Snapshot {
                        unavailable: 1,
                        ..Snapshot::default()
                    })
                },
                move |snapshot| Message::Watch(Event::Measured(id, snapshot)),
            );
        }
        #[cfg(not(all(windows, not(test))))]
        let _ = force;
        Task::none()
    }

    fn update_icon(&mut self) -> Task<Message> {
        self.watch.tray_generation = self.watch.tray_generation.wrapping_add(1);
        self.watch.tray_ready = None;
        #[cfg(windows)]
        {
            self.watch.tray.take();
            if self.watch.settings.tray {
                match crate::windows::tray::start(self.watch.tray_generation) {
                    Ok((icon, events)) => {
                        self.watch.tray = Some(icon);
                        return Task::stream(events).map(Message::Watch);
                    }
                    Err(_) => self.watch.tray_ready = Some(false),
                }
            }
        }
        #[cfg(not(windows))]
        if self.watch.settings.tray {
            self.watch.tray_ready = Some(false);
        }
        Task::none()
    }

    fn tip(&self, body: String, link: Shortcut) {
        #[cfg(windows)]
        if let Some(icon) = &self.watch.tray {
            icon.notify(body, link);
        }
        #[cfg(not(windows))]
        let _ = (body, link);
    }

    fn shortcut(&mut self, action: Shortcut) -> Task<Message> {
        // Restoring never accepts a dialog or starts a search. In particular,
        // visiting Updates from a balloon must not queue a WinGet operation.
        let restore = window::oldest()
            .and_then(|id| window::minimize(id, false).chain(window::gain_focus(id)));
        if !self.watch_clear() {
            return restore;
        }
        let page = match action {
            Shortcut::Open => return restore,
            Shortcut::Quit => return Task::batch([restore, self.handle(Message::Close)]),
            Shortcut::Updates => Page::Updates,
            Shortcut::Monitor => Page::Monitor,
            Shortcut::Storage => Page::Storage,
        };
        if page == Page::Updates && self.idle() {
            self.page = page;
            self.completed_page = None;
            self.detail = None;
            return Task::batch([restore, super::top()]);
        }
        Task::batch([restore, self.handle(Message::Go(page))])
    }

    pub(super) fn watch_event(&mut self, event: Event) -> Task<Message> {
        let before = self.watch.settings;
        let mut next = before;
        match event {
            Event::Measured(id, scan) => {
                let fresh = self
                    .watch
                    .space
                    .received(id, scan, before.threshold, Instant::now());
                if !fresh.is_empty() && before.space && before.tray {
                    let names = fresh
                        .iter()
                        .map(|l| format!("{l}:"))
                        .collect::<Vec<_>>()
                        .join(", ");
                    self.tip(
                        format!("Moins de {} libres sur {names}", before.threshold),
                        Shortcut::Storage,
                    );
                }
                return Task::none();
            }
            Event::TrayStatus(generation, ok) => {
                if before.tray && generation == self.watch.tray_generation {
                    self.watch.tray_ready = Some(ok);
                }
                return Task::none();
            }
            Event::Shortcut(generation, action) => {
                if before.tray && generation == self.watch.tray_generation {
                    return self.shortcut(action);
                }
                return Task::none();
            }
            _ if !self.watch_clear() => return Task::none(),
            Event::Dismiss(letter) => {
                self.watch.space.dismiss(letter);
                return Task::none();
            }
            _ if self.page != Page::Profiles || self.in_backups() || !self.idle() => {
                return Task::none();
            }
            Event::TogglePanel => {
                self.watch.expanded = !self.watch.expanded;
                return Task::none();
            }
            _ if !self.watch.expanded => return Task::none(),
            Event::Refresh => return self.read_space(true),
            Event::Periodic(on) => next.periodic = on,
            Event::Space(on) => next.space = on,
            Event::Threshold(t) => next.threshold = t,
            Event::Tray(on) => next.tray = on,
        }
        if before == next {
            return Task::none();
        }
        self.watch.settings = next;
        // A disabled periodic probe may still finish in WinHTTP. Keep its
        // worker slot occupied but discard its reply, not the opening check.
        if !next.periodic
            && self.watch.schedule.probing == Some(Probe::Periodic)
            && self.startup.checking()
        {
            self.startup = if self.startup.offered() {
                Startup::Offered
            } else {
                Startup::Idle
            };
            self.watch.schedule.checked(Instant::now(), true);
        }
        #[cfg(all(windows, not(test)))]
        {
            self.watch.unsaved = crate::windows::save_watch(next).is_err();
        }
        if before.tray != next.tray {
            return self.update_icon();
        }
        if before.space != next.space || before.threshold != next.threshold {
            self.watch.space.reset();
            return self.read_space(false);
        }
        Task::none()
    }
}
