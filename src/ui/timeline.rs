use super::*;
use crate::timeline::{Action, Origin, PAGE, Row, Span, Topic, local};
use iced::widget::column;

fn msg(a: Action) -> Message {
    Message::Timeline(a)
}

fn item<'a>(r: Row<'a>) -> View<'a> {
    let source = match r.origin {
        Origin::Report(..) => "Sentinel",
        Origin::Event(e) => e.log.label(),
        Origin::Space(_) => "Cette session",
    };
    let title = match r.origin {
        Origin::Report(_, e) => e.task.clone(),
        Origin::Event(e) => format!("{} · événement {}", e.provider, e.id),
        Origin::Space(m) => format!(
            "{} fichiers · {}{}{}",
            m.files,
            bytes(m.size),
            m.before
                .map(|v| format!(" (précédemment {})", bytes(v)))
                .unwrap_or_default(),
            if m.partial { " · partiel" } else { "" }
        ),
    };
    let level = match r.origin {
        Origin::Event(_) => match r.level {
            Level::Critical => "Critique",
            Level::Error => "Erreur",
            Level::Warning => "Avertissement",
            _ => "Info",
        },
        _ => r.level.label(),
    };
    let mut line = row![
        column![
            row![
                badge(r.topic.label(), BLUE),
                badge(level, color_for(r.level)),
                note(source)
            ]
            .align_y(Center)
            .spacing(8),
            label(title),
            note(local(r.when))
        ]
        .spacing(6)
        .width(Fill)
    ]
    .spacing(6)
    .align_y(Center);
    if let Origin::Report(index, _) = r.origin {
        line = line.push(light("Détails", Message::Detail(Some(index))));
    }
    if matches!(r.origin, Origin::Event(_)) && r.level >= Level::Warning {
        line = line.push(light(
            "Autour de l’incident",
            msg(Action::Around(Some(r.when))),
        ));
    }
    card(line)
}

pub(super) fn view(app: &App) -> View<'_> {
    let t = &app.timeline;
    let w = t.window(&app.entries, time::OffsetDateTime::now_utc());
    let mut choices = row![].spacing(6).align_y(Center);
    for span in Span::ALL {
        choices = choices.push(action(
            span.label(),
            Some(msg(Action::Span(span))),
            span == t.span,
        ));
    }
    let warn = checkbox(t.warnings)
        .size(17)
        .text_size(14)
        .label("Avertissements et erreurs")
        .on_toggle(|v| msg(Action::Warnings(v)));
    let mut filters = row![action(
        "Tout",
        Some(msg(Action::Filter(None))),
        t.filter.is_none()
    )]
    .spacing(6);
    for topic in Topic::ALL {
        filters = filters.push(action(
            topic.label(),
            Some(msg(Action::Filter(Some(topic)))),
            t.filter == Some(topic),
        ));
    }
    let mut controls = column![
        row![choices, space::horizontal(), warn]
            .align_y(Center)
            .spacing(8),
        filters.wrap(),
        row![
            action(
                if t.reading {
                    "Lecture…"
                } else if t.loaded.is_some() {
                    "Actualiser les journaux"
                } else {
                    "Lire les journaux Windows"
                },
                (!t.reading).then(|| msg(Action::Fetch)),
                t.loaded.is_none()
            ),
            action(
                "Aperçu du ZIP",
                (!w.rows.is_empty() && !t.reading && app.idle()).then(|| msg(Action::Preview)),
                false
            )
        ]
        .spacing(10)
        .align_y(Center)
    ]
    .spacing(12);
    if let Some(at) = t.around {
        controls = controls
            .push(note(format!(
                "Contexte de {} · ± 30 min dans la période choisie.",
                local(at)
            )))
            .push(light("Toute la période", msg(Action::Around(None))));
    }
    if let Some(at) = t.read_at
        && let Some(data) = &t.loaded
    {
        controls = controls.push(note(format!(
            "Journaux lus le {} · 256 événements au plus par source.",
            local(at)
        )));
        for (caption, logs) in [
            ("Indisponibles", &data.missing),
            ("Limite atteinte", &data.truncated),
        ] {
            if !logs.is_empty() {
                controls = controls.push(note(format!(
                    "{caption} : {}",
                    logs.iter()
                        .map(|l| l.label())
                        .collect::<Vec<_>>()
                        .join(", ")
                )));
            }
        }
        if data.ignored > 0 {
            controls = controls.push(note(format!(
                "Hors période à la lecture : {}.",
                data.ignored
            )));
        }
    } else if t.failed {
        controls = controls.push(note(
            "Lecture indisponible. Les rapports locaux restent consultables.",
        ));
    } else if !t.reading {
        controls = controls.push(note(
            "Journaux non chargés. Leur lecture est facultative et ne les modifie pas.",
        ));
    }
    let pages = w.rows.len().div_ceil(PAGE).max(1);
    let mut body = column![
        row![label("Chronologie locale"),space::horizontal(),light("Liste des rapports",msg(Action::Toggle))].align_y(Center),
        note("Les 30 derniers rapports, les mesures de stockage de cette session et, sur demande, les événements Windows. Des dates proches ne prouvent pas de lien de cause à effet."),
        card(controls),
        row![
            label(format!("{} résultat(s) · {}/{}",w.rows.len(),w.page+1,pages)),
            space::horizontal(),
            action("Précédent", w.page.checked_sub(1).map(|p|msg(Action::Page(p))),false),
            action("Suivant",(w.page+1 < pages).then(||msg(Action::Page(w.page+1))),false)
        ].spacing(8).align_y(Center)
    ].spacing(12);
    if w.rows.is_empty() {
        body = body.push(card(note(
            "Aucune observation pour ces filtres dans les sources consultées.",
        )));
    }
    for r in w.rows.into_iter().skip(w.page * PAGE).take(PAGE) {
        body = body.push(item(r));
    }
    body.into()
}
