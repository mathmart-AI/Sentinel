use super::*;
use crate::startup::{Filter, Item, State};
use iced::widget::column;

fn item<'a>(i: &'a Item, idle: bool) -> View<'a> {
    let tone = match i.state {
        State::Enabled => TEAL,
        State::Disabled => BLUE,
        State::Unknown => MUTED,
    };
    let mut name = column![
        row![icon(Icon::Startup, tone, 17), label(&*i.name)]
            .spacing(8)
            .align_y(Center),
        note(i.source.label())
    ]
    .spacing(4)
    .width(Fill);
    if let Some(org) = &i.publisher {
        name = name.push(
            text(format!("Signature · {org}"))
                .style(TEAL.text())
                .size(12),
        );
    }
    let mut actions = column![badge(i.state.label(), tone)]
        .spacing(6)
        .align_x(iced::Alignment::End);
    if !crate::store::ENABLED
        && let Some(change) = &i.change
    {
        actions = actions.push(action(
            if change.restore {
                "Restaurer"
            } else {
                "Désactiver"
            },
            idle.then(|| Message::Request(Job::ChangeStartup(change.clone()))),
            false,
        ));
    } else {
        actions = actions.push(text("Lecture seule").size(12).style(MUTED.text()));
    }
    let impact = i
        .metrics
        .boot_ms
        .map_or("Non mesuré".into(), |ms| format!("{ms} ms"));
    let memory = i.metrics.memory.map_or("—".into(), bytes);
    let mut body = column![
        row![
            name,
            column![
                text("Démarrage").size(12).style(MUTED.text()),
                label(impact),
                text(format!("RAM · {memory}")).size(13).style(MUTED.text())
            ]
            .spacing(3)
            .width(138),
            container(actions).align_right(135)
        ]
        .spacing(12)
        .align_y(Center),
        text(if i.target.is_empty() {
            "Chemin non déterminé"
        } else {
            &i.target
        })
        .size(13)
        .style(MUTED.text())
    ]
    .spacing(8);
    if let Some(detail) = i.detail {
        body = body.push(note(detail));
    }
    if let Some(reason) = i.review {
        body = body.push(
            text(format!("À examiner · {reason}"))
                .size(14)
                .style(
                    if reason == crate::startup::ACTIVE {
                        RED
                    } else {
                        WARM
                    }
                    .text(),
                )
                .font(MEDIUM),
        );
    }
    card(body)
}

pub(super) fn view(app: &App) -> View<'_> {
    let idle = app.idle();
    let mut body = column![
        row![
            text("Démarrage").size(28).font(BOLD),
            space::horizontal(),
            light("Sécurité", Message::Go(Page::Protection)),
            action(
                "Actualiser",
                idle.then_some(Message::Request(Job::Startup)),
                true
            )
        ]
        .align_y(Center)
        .spacing(10)
    ]
    .spacing(13);
    if let Some(last) = app.last.get(&Page::Startup)
        && (last.task != Job::Startup.title()
            || app.startup_report.is_none()
            || last.status >= Level::Warning)
    {
        body = body.push(report(last));
    }
    let Some(data) = &app.startup_report else {
        return body.push(card(note(if idle {
            "Actualisez pour consulter les lancements de votre compte, les tâches et les services."
        }else{
            "Une autre opération est en cours. Actualisez le démarrage lorsqu’elle sera terminée."
        }))).into();
    };
    let mut about=column![
        label("Ouverture de session et démarrage du PC"),
        note("Temps relevé par Windows lors d’un ralentissement sur 7 jours. RAM actuelle des processus du même chemin, pas un coût de démarrage. Les valeurs ne s’additionnent pas."),
        note(if crate::store::ENABLED { "« À examiner » est un indice, pas un diagnostic de virus. Aucune entrée n’est modifiée." } else { "« À examiner » est un indice, pas un diagnostic de virus. Seules certaines applications signées de votre compte sont modifiables." })
    ].spacing(6);
    for msg in &data.notes {
        about = about.push(text(*msg).size(13).style(WARM.text()));
    }
    let tab = |label: &str, filter| {
        let n = data.items.iter().filter(|i| i.matches(filter, "")).count();
        action(
            format!("{label} · {n}"),
            Some(Message::StartupFilter(filter)),
            app.startup_filter == filter,
        )
    };
    body = body
        .push(card(about))
        .push(
            row![
                tab("Tout", Filter::All),
                tab("À examiner", Filter::Review),
                (!crate::store::ENABLED).then(|| tab("Gérables", Filter::Compatible)),
                tab("Mesures", Filter::Measured)
            ]
            .spacing(8),
        )
        .push(
            text_input("Nom, chemin, éditeur ou source…", &app.startup_query)
                .size(14)
                .padding(10)
                .on_input(Message::SearchStartup),
        );
    let filtered = data
        .items
        .iter()
        .filter(|i| i.matches(app.startup_filter, &app.startup_query))
        .collect::<Vec<_>>();
    if filtered.is_empty() {
        return body.push(note("Aucune entrée pour ce filtre.")).into();
    }
    let pages = filtered.len().div_ceil(PER_PAGE);
    let index = app.startup_page.min(pages - 1);
    let page_bar = || {
        row![
            note(format!(
                "{} résultat(s)  ·  Page {} / {pages}",
                filtered.len(),
                index + 1
            )),
            space::horizontal(),
            action(
                "Précédente",
                index.checked_sub(1).map(Message::StartupPage),
                false
            ),
            action(
                "Suivante",
                (index + 1 < pages).then_some(Message::StartupPage(index + 1)),
                false
            )
        ]
        .align_y(Center)
        .spacing(8)
    };
    if pages > 1 {
        body = body.push(page_bar());
    }
    for i in filtered.iter().skip(index * PER_PAGE).take(PER_PAGE) {
        body = body.push(item(i, idle));
    }
    if pages > 1 {
        body = body.push(page_bar());
    }
    body.into()
}
