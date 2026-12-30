//! Overview widgets reuse completed measurements. Opening a card, changing
//! its period or applying a theme must never subscribe to a new provider.
use super::*;
use crate::app::workspace::{Action, Control, TRACKS, Widget};
use crate::monitor::Span;
use iced::widget::column;

fn event(a: Action) -> Message {
    Message::Workspace(a)
}

fn editor_item(control: Control, focus: Control, child: impl Into<View<'static>>) -> View<'static> {
    container(child)
        .padding(4)
        .style(move |theme| container::Style {
            border: edge(
                if focus == control {
                    INK.get(theme)
                } else {
                    Color::TRANSPARENT
                },
                12.,
            )
            .width(2.),
            ..Default::default()
        })
        .into()
}

pub(super) fn configure(app: &App, focus: Control) -> View<'_> {
    let w = &app.workspace;
    let mut body = column![
        row![
            label("Personnaliser l’accueil"),
            space::horizontal(),
            editor_item(
                Control::Close,
                focus,
                light("Fermer", event(Action::Escape))
            )
        ]
        .align_y(Center),
        row![
            editor_item(
                Control::Simple,
                focus,
                action("Simple", Some(event(Action::Simple(true))), w.simple)
            ),
            editor_item(
                Control::Detailed,
                focus,
                action("Détaillé", Some(event(Action::Simple(false))), !w.simple)
            )
        ]
        .spacing(8),
        note("Pour cette session. Le mode simple garde le bilan, les alertes et les raccourcis."),
    ]
    .spacing(6);
    if !w.simple {
        for &widget in Widget::ALL {
            body = body.push(editor_item(
                Control::Card(widget),
                focus,
                checkbox(w.visible(widget))
                    .label(widget.title())
                    .on_toggle(move |on| event(Action::Show(widget, on))),
            ));
        }
    }
    card(
        body.push(editor_item(
            Control::Hints,
            focus,
            checkbox(w.hints)
                .label("Afficher les astuces de navigation")
                .on_toggle(|on| event(Action::Hints(on))),
        ))
        .push(editor_item(
            Control::Reset,
            focus,
            light("Réinitialiser l’accueil", event(Action::Reset)),
        ))
        .push(note(
            "Tab ou Maj + Tab : choisir · Entrée : modifier · Échap : fermer",
        )),
    )
}
fn chip(name: &'static str, active: bool, action: Action) -> View<'static> {
    button(text(name).size(13).font(MEDIUM))
        .padding([6, 10])
        .style(move |t, _| button::Style {
            background: Some(if active { TEAL.get(t) } else { PAPER.get(t) }.into()),
            text_color: if active { PAPER.get(t) } else { INK.get(t) },
            border: edge(if active { TEAL.get(t) } else { LINE.get(t) }, 12.),
            ..Default::default()
        })
        .on_press(event(action))
        .into()
}

fn chart(app: &App) -> View<'_> {
    let w = &app.workspace;
    let panel = &app.monitor;
    let metric = w.metric;
    let controls =
        row(TRACKS.map(|(m, name)| chip(name, w.metric == m, Action::Select(m)))).spacing(5);
    let times = row(Span::ALL.map(|span| chip(span.label(), w.span == span, Action::Period(span))))
        .spacing(5);
    let mut body = column![
        row![label("Performances"), space::horizontal(), times].align_y(Center),
        controls,
    ]
    .spacing(12);
    let sample = panel
        .charts
        .values()
        .find_map(|c| c.tracks.get(&metric).map(|s| (c, s)));
    if let (Some((chart, series)), Some(stamp)) = (sample, panel.last) {
        let label_at = if stamp.at.elapsed() > crate::monitor::GAP {
            "Archive de session"
        } else {
            "Capture"
        };
        body = body
            .push(
                row![
                    container(note(&*chart.name)).width(Fill),
                    badge(format!("{label_at} · {}", stamp.label()), BLUE)
                ]
                .spacing(6)
                .align_y(Center),
            )
            .push(monitor::plot(
                metric,
                series,
                chart.capacity,
                stamp.at,
                w.span,
            ))
            .push(note(
                "Dernière capture en mémoire. Ouvrez le Moniteur pour une mesure actuelle.",
            ));
    } else {
        let message = if panel.last.is_some() {
            "Compteur indisponible"
        } else {
            "Aucun relevé"
        };
        body = body.push(space().height(4))
            .push(badge(message, BLUE))
            .push(note("Ouvrez le Moniteur pour mesurer le PC. Revenez ici pour comparer les courbes de la session."));
    }
    card(body.push(light("Ouvrir le Moniteur", Message::Go(Page::Monitor))))
}

fn volume(app: &App) -> View<'_> {
    let mut body = column![
        row![icon(Icon::Storage, BLUE, 18), label("Espace disque")]
            .spacing(9)
            .align_y(Center)
    ]
    .spacing(9);
    let most = app
        .storage
        .volumes
        .iter()
        .filter(|v| v.total > 0 && v.total >= v.free)
        .min_by(|a, b| {
            (u128::from(a.free) * u128::from(b.total))
                .cmp(&(u128::from(b.free) * u128::from(a.total)))
        });
    if let Some(v) = most {
        let share = (v.total - v.free) as f32 / v.total as f32;
        body = body
            .push(label(format!("{:.0} % occupés", share * 100.)))
            .push(meter(share * 100., if share > 0.90 { WARM } else { BLUE }))
            .push(note(format!(
                "{} · {} libres sur {} · dernier inventaire",
                v.root.display(),
                bytes(v.free),
                bytes(v.total)
            )));
    } else {
        body = body.push(note("Aucun volume consulté."));
    }
    card(body.push(light("Voir le stockage", Message::Go(Page::Storage))))
}

#[cfg(feature = "store")]
fn applications(app: &App) -> View<'_> {
    let info = &app.programs;
    let status = if info.loaded {
        format!("Dernier inventaire : {} entrées", info.data.rows.len())
    } else if info.running() {
        "Inventaire en cours…".to_owned()
    } else if info.error.is_some() {
        "Inventaire indisponible.".to_owned()
    } else {
        "Aucun inventaire consulté.".to_owned()
    };
    card(
        column![
            row![icon(Icon::Programs, TEAL, 18), label("Applications")]
                .spacing(9)
                .align_y(Center),
            note(status),
            light("Voir les applications", Message::Go(Page::Programs))
        ]
        .spacing(9),
    )
}

#[cfg(not(feature = "store"))]
fn benchmark(app: &App) -> View<'_> {
    let book = &app.benchmark.book;
    let mut body = column![
        row![icon(Icon::Gauge, TEAL, 18), label("Dernier WinSAT")]
            .spacing(9)
            .align_y(Center)
    ]
    .spacing(9);
    if app.benchmark.blocked {
        body = body.push(note("Historique inaccessible."));
    } else if let Some(run) = book.runs.last() {
        body = body
            .push(label(run.report.scores[0].map_or_else(
                || "Indice absent".into(),
                |v| format!("{} pts", v.display()),
            )))
            .push(note(run.report.when.display()));
    } else {
        body = body.push(note("Aucune mesure"));
    }
    card(body.push(light("Voir le benchmark", Message::Go(Page::Benchmark))))
}

pub(super) fn dashboard(app: &App) -> Option<View<'_>> {
    let w = &app.workspace;
    if !Widget::ALL.iter().any(|&widget| w.visible(widget)) {
        return None;
    }
    Some(
        iced::widget::responsive(move |bounds| {
            let show_chart = w.visible(Widget::Monitor);
            let slots = || {
                let mut blocks = Vec::new();
                if w.visible(Widget::Volume) {
                    blocks.push(volume(app));
                }
                #[cfg(feature = "store")]
                if w.visible(Widget::Applications) {
                    blocks.push(applications(app));
                }
                #[cfg(not(feature = "store"))]
                if w.visible(Widget::Benchmark) {
                    blocks.push(benchmark(app));
                }
                blocks
            };
            let cards = slots();
            if !show_chart {
                return row(cards).spacing(12).into();
            }
            if cards.is_empty() {
                return chart(app);
            }
            if bounds.width < 735. {
                column![chart(app), row(cards).spacing(12)]
                    .spacing(12)
                    .into()
            } else {
                row![
                    container(chart(app)).width(Length::FillPortion(2)),
                    column(cards).width(Length::FillPortion(1)).spacing(12)
                ]
                .spacing(12)
                .into()
            }
        })
        .into(),
    )
}
