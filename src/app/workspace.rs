//! In-memory layout and keyboard choices. No background collection.
use super::{App, Message, Page};
use crate::monitor::{Metric, Span};
use iced::{
    Subscription, Task, event,
    keyboard::{Key, key::Named},
};
use std::time::{Duration, Instant};
#[cfg(test)]
pub(crate) mod tests;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Widget {
    Monitor,
    Volume,
    #[cfg(feature = "store")]
    Applications,
    #[cfg(not(feature = "store"))]
    Benchmark,
}
impl Widget {
    pub const ALL: &'static [Self] = &[
        Self::Monitor,
        Self::Volume,
        #[cfg(feature = "store")]
        Self::Applications,
        #[cfg(not(feature = "store"))]
        Self::Benchmark,
    ];
    pub fn title(self) -> &'static str {
        match self {
            Self::Monitor => "Courbe du Moniteur",
            Self::Volume => "Espace disque",
            #[cfg(feature = "store")]
            Self::Applications => "Applications recensées",
            #[cfg(not(feature = "store"))]
            Self::Benchmark => "Dernier WinSAT",
        }
    }
}
/// The editor contains only presentation preferences, never maintenance jobs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Simple,
    Detailed,
    Card(Widget),
    Hints,
    Reset,
    Close,
}

impl Control {
    fn adjacent(self, simple: bool, back: bool) -> Self {
        use Control::*;
        let controls = [Simple, Detailed]
            .into_iter()
            .chain(Widget::ALL.iter().copied().filter(|_| !simple).map(Card))
            .chain([Hints, Reset, Close]);
        let items: Vec<_> = controls.collect();
        let n = items.len();
        let i = items.iter().position(|&c| c == self).unwrap_or_default();
        items[(i + if back { n - 1 } else { 1 }) % n]
    }

    fn activate(self, layout: &Workspace) -> Action {
        match self {
            Self::Simple => Action::Simple(true),
            Self::Detailed => Action::Simple(false),
            Self::Card(widget) => Action::Show(widget, !layout.visible(widget)),
            Self::Hints => Action::Hints(!layout.hints),
            Self::Reset => Action::Reset,
            Self::Close => Action::Escape,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Configure,
    Simple(bool),
    Show(Widget, bool),
    Select(Metric),
    Period(Span),
    Hints(bool),
    Reset,
    Focus,
    Next(bool),
    Enter,
    Escape,
    ChartKey(bool, bool),
    Frame(Instant),
}

pub const TRACKS: [(Metric, &str); 4] = [
    (Metric::Cpu, "CPU"),
    (Metric::Memory, "RAM"),
    (Metric::Engine, "GPU"),
    (Metric::Read, "Disque"),
];
pub const FADE: Duration = Duration::from_millis(280);
#[derive(Debug)]
pub struct Workspace {
    pub editor: Option<Control>,
    pub simple: bool,
    pub hints: bool,
    pub hidden: Vec<Widget>,
    pub metric: Metric,
    pub span: Span,
    pub focus: Option<usize>,
    pub slide: Option<(Instant, f32)>,
}
impl Default for Workspace {
    fn default() -> Self {
        Self {
            editor: None,
            simple: false,
            hints: true,
            hidden: vec![],
            metric: Metric::Cpu,
            span: Span::default(),
            focus: None,
            slide: None,
        }
    }
}
impl Workspace {
    pub fn visible(&self, widget: Widget) -> bool {
        !self.simple && !self.hidden.contains(&widget)
    }
    pub fn offset(&self) -> f32 {
        self.slide.map_or(0., |(_, pos)| pos)
    }
    pub fn frame(&mut self, at: Instant) {
        let Some((start, _)) = self.slide else { return };
        let t = at.saturating_duration_since(start).as_secs_f32() / FADE.as_secs_f32();
        self.slide = (t < 1.).then(|| (start, 8. * (1. - t).powi(3)));
    }
    pub fn begin(&mut self, animate: bool) {
        self.focus = None;
        self.editor = None;
        self.slide = animate.then(|| (Instant::now(), 8.));
    }
}

pub fn keys() -> Subscription<Message> {
    event::listen_with(|event, status, _| {
        let iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
            key: Key::Named(key),
            modifiers,
            repeat: false,
            ..
        }) = event
        else {
            return None;
        };
        if status == event::Status::Captured
            || modifiers.control()
            || modifiers.alt()
            || modifiers.logo()
        {
            return None;
        }
        Some(Message::Workspace(match key {
            Named::F6 => Action::Focus,
            Named::F7 => Action::Configure,
            Named::Tab => Action::Next(modifiers.shift()),
            Named::Enter => Action::Enter,
            Named::Escape => Action::Escape,
            Named::ArrowLeft => Action::ChartKey(true, modifiers.shift()),
            Named::ArrowRight => Action::ChartKey(false, modifiers.shift()),
            _ => return None,
        }))
    })
}

impl App {
    pub(super) fn layout_action(&mut self, action: Action) -> Task<Message> {
        use Action::*;
        if let Frame(at) = action {
            self.workspace.frame(at);
            return Task::none();
        }
        if self.confirmation.is_some()
            || self.storage.previewing()
            || self.programs.plan.is_some()
            || self.support.is_some()
        {
            self.workspace.focus = None;
            return Task::none();
        }
        let home = self.page == Page::Home
            && !(self
                .busy
                .as_ref()
                .is_some_and(|job| *job != super::Job::Connect)
                && self.operation_page() == Page::Home);
        let w = &mut self.workspace;
        // Keep page navigation available during a job, but never change a
        // setting behind a progress view or send Enter to another control.
        if !home {
            w.editor = None;
        }
        let action = match (action, w.editor) {
            (Enter, Some(control)) => control.activate(w),
            (Next(back), Some(control)) => {
                w.editor = Some(control.adjacent(w.simple, back));
                return super::top();
            }
            (ChartKey(..), Some(_)) => return Task::none(),
            _ => action,
        };
        match action {
            Escape => {
                w.editor = None;
                w.focus = None;
            }
            Focus => {
                w.editor = None;
                w.focus = Some(crate::ui::nav_index(self.page));
            }
            Next(back) if w.focus.is_some() || self.page == Page::Home => {
                let count = crate::ui::nav_count();
                let next = w
                    .focus
                    .map(|idx| (idx + if back { count - 1 } else { 1 }) % count)
                    .unwrap_or(if back { count - 1 } else { 0 });
                w.focus = Some(next);
            }
            Next(back) => {
                return if back {
                    iced::widget::operation::focus_previous()
                } else {
                    iced::widget::operation::focus_next()
                };
            }
            Enter => {
                if let Some(index) = w.focus.take()
                    && let Some(page) = crate::ui::nav_page(index)
                {
                    return self.handle(Message::Go(page));
                }
            }
            _ if !home => {}
            ChartKey(back, time) if w.visible(Widget::Monitor) && w.focus.is_none() => {
                let adjacent = |n: usize, idx: usize| (idx + if back { n - 1 } else { 1 }) % n;
                if time {
                    let i = Span::ALL.iter().position(|&s| s == w.span).unwrap_or(0);
                    w.span = Span::ALL[adjacent(Span::ALL.len(), i)];
                } else {
                    let i = TRACKS.iter().position(|(m, _)| *m == w.metric).unwrap_or(0);
                    w.metric = TRACKS[adjacent(TRACKS.len(), i)].0;
                }
            }
            Configure => {
                w.editor = w.editor.is_none().then_some(if w.simple {
                    Control::Simple
                } else {
                    Control::Detailed
                });
                w.focus = None;
                return super::top();
            }
            Select(metric)
                if w.visible(Widget::Monitor) && TRACKS.iter().any(|(m, _)| *m == metric) =>
            {
                w.focus = None;
                w.metric = metric;
            }
            Period(span) if w.visible(Widget::Monitor) => {
                w.focus = None;
                w.span = span;
            }
            Simple(on) if w.editor.is_some() => {
                w.simple = on;
                w.editor = Some(if on {
                    Control::Simple
                } else {
                    Control::Detailed
                });
            }
            Hints(on) if w.editor.is_some() => {
                w.hints = on;
                w.editor = Some(Control::Hints);
            }
            Show(widget, on) if w.editor.is_some() && !w.simple => {
                w.editor = Some(Control::Card(widget));
                w.hidden.retain(|v| *v != widget);
                if !on {
                    w.hidden.push(widget)
                }
            }
            Reset if w.editor.is_some() => *w = Workspace::default(),
            _ => {}
        }
        if matches!(action, Focus | Next(_))
            && let Some(i) = w.focus
        {
            let last = crate::ui::nav_count().saturating_sub(1).max(1);
            return iced::widget::operation::snap_to(
                "navigation",
                iced::widget::operation::RelativeOffset {
                    x: 0.,
                    y: i as f32 / last as f32,
                },
            );
        }
        Task::none()
    }
}
