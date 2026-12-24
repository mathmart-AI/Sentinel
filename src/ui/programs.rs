use super::*;
use crate::apps::{Action, Event, PAGE, Product, Size, Source, Work};
use iced::widget::column;
fn send(event: Event) -> Message {
    Message::Programs(event)
}

pub(super) fn progress(app: &App) -> View<'_> {
    let p = &app.programs;
    card(
        row![
            column![label("Applications"), note(p.step.as_str())]
                .spacing(4)
                .width(Fill),
            (app.page != Page::Programs).then(|| light("Suivi", Message::Go(Page::Programs))),
            (p.work == Some(Work::Apply)).then(|| action(
                if p.stopping() {
                    "Arrêt demandé"
                } else {
                    "Arrêter après celle-ci"
                },
                (!p.stopping()).then_some(send(Event::Stop)),
                false
            )),
            light("Réduire", Message::Minimize)
        ]
        .spacing(8)
        .align_y(Center),
    )
}
fn known(s: &str) -> &str {
    if s.is_empty() { "Non renseigné" } else { s }
}
fn size(p: &Product) -> String {
    match p.size {
        Size::Estimated(v) => format!("{} estimés", bytes(v)),
        Size::File(v) => format!("{} · fichier", bytes(v)),
        Size::Folder {
            bytes: len,
            allocated,
            partial,
        } => format!(
            "{} · {} alloués{}",
            bytes(len),
            bytes(allocated),
            if partial { " · partiel" } else { "" }
        ),
        Size::Unknown => "Taille inconnue".into(),
    }
}
fn location(p: &Product) -> String {
    p.location
        .as_ref()
        .map(|dir| dir.display().to_string())
        .unwrap_or("Emplacement non déclaré".into())
}

fn detail(p: &Product) -> View<'_> {
    let mut body = column![
        note(format!(
            "{} · {} · {}",
            known(&p.publisher),
            known(&p.arch),
            p.scope()
        )),
        note(location(p)),
        note(p.reason)
    ]
    .spacing(6);
    if let Some(id) = &p.winget {
        body = body.push(note(format!("WinGet · {id}")));
    }
    if p.uncertain {
        body = body.push(badge("Version ou rapprochement incertain", WARM));
    }
    body.into()
}

fn summary(app: &App) -> View<'_> {
    let panel = &app.programs;
    let mut body = column![label("Dernier lot")].spacing(8);
    if let Some(report) = &panel.report {
        for line in &report.lines {
            body = body.push(
                row![
                    icon(
                        if line.success {
                            Icon::Check
                        } else {
                            Icon::Pulse
                        },
                        if line.success { TEAL } else { WARM },
                        18
                    ),
                    note(format!("{} · {}", line.name, line.message))
                ]
                .spacing(8),
            );
        }
        if report.skipped > 0 {
            body = body.push(note(format!(
                "{} opération(s) non lancée(s).",
                report.skipped
            )));
        }
        let remains = report
            .lines
            .iter()
            .filter_map(|line| line.remainder.as_ref())
            .collect::<Vec<_>>();
        if !remains.is_empty() {
            body=body.push(label("Dossiers encore présents")).push(note("Peut contenir des données personnelles ou partagées. Aucun effacement automatique."));
            for dir in remains {
                body = body.push(note(dir.display().to_string()));
            }
        }
    }
    card(body)
}

pub(super) fn view(app: &App) -> View<'_> {
    let p = &app.programs;
    let idle = app.idle();
    let authorized = app.admin == Some(true) && !app.restart;
    if let Some(plan) = &p.plan {
        let mut review=column![
            heading("Vérifiez votre sélection",plan.action.effect()),
            badge(format!("{} · {} produit(s)", plan.action.label(),plan.rows.len()),if plan.action==Action::Remove{RED}else{TEAL}),
            note("Fermez les applications concernées. Les produits modifiés ou occupés détectés seront ignorés. Si un redémarrage est demandé, les opérations restantes ne seront pas lancées.")
        ].spacing(14);
        for item in &plan.rows {
            review = review.push(card(
                column![
                    label(format!("{} · {}", item.name, item.version)),
                    detail(item)
                ]
                .spacing(8),
            ));
        }
        return review
            .push(
                row![
                    light("Annuler", send(Event::Cancel)),
                    action(
                        format!("Confirmer · {}", plan.action.label()),
                        (authorized && idle).then_some(send(Event::Confirm)),
                        true
                    )
                ]
                .spacing(10),
            )
            .into();
    }
    let mut body = column![heading(
        "Applications",
        if crate::store::ENABLED { "Inventaire local, versions et espace occupé. Les fichiers portables ajoutés ne sont pas exécutés." } else { "Logiciels installés et fichiers portables. Les mises à jour restent dans Mises à jour." }
    )]
    .spacing(14);
    if p.running() {
        body = body.push(progress(app));
    } else {
        body = body.push(
            row![
                action("Actualiser", idle.then_some(send(Event::Refresh)), true),
                action(
                    "Ajouter un portable",
                    idle.then_some(send(Event::Pick)),
                    false
                ),
                (!crate::store::ENABLED).then(|| light("Mises à jour", Message::Go(Page::Updates)))
            ]
            .spacing(8),
        );
    }
    if let Some(e) = &p.error {
        body = body.push(badge(e.as_str(), WARM));
    }
    if p.report.is_some() {
        body = body.push(summary(app));
    }
    if !p.loaded && p.data.rows.is_empty() {
        if !p.running() {
            body=body.push(note("Actualisez la liste ou choisissez un fichier .exe local à afficher pour cette session. Il ne sera pas lancé."));
        }
        return body.into();
    }
    let rows = p.matching();
    let count = rows.len();
    let mut filters = row![action(
        "Tout",
        idle.then_some(send(Event::Filter(None))),
        p.source.is_none()
    )]
    .spacing(6);
    for source in [
        Source::Desktop,
        Source::Store,
        Source::Winget,
        Source::Portable,
    ] {
        if crate::store::ENABLED && source == Source::Winget {
            continue;
        }
        filters = filters.push(action(
            source.label(),
            idle.then_some(send(Event::Filter(Some(source)))),
            p.source == Some(source),
        ));
    }
    let mut tools = column![
        text_input(
            "Nom, éditeur, version, architecture ou identifiant",
            &p.query
        )
        .on_input_maybe(idle.then_some(|q| send(Event::Query(q))))
        .size(14)
        .padding(10),
        filters,
        row![
            (!crate::store::ENABLED).then(|| checkbox(p.compatible)
                .label("Modifiables")
                .text_size(14)
                .on_toggle_maybe(idle.then_some(|v| send(Event::Compatible(v))))),
            checkbox(p.by_size)
                .label("Taille décroissante")
                .text_size(14)
                .on_toggle_maybe(idle.then_some(|v| send(Event::BySize(v)))),
            (!crate::store::ENABLED).then(|| checkbox(p.selected_only)
                .label("Ma sélection")
                .text_size(14)
                .on_toggle_maybe(
                    (idle && !p.selected.is_empty()).then_some(|v| send(Event::SelectedOnly(v)))
                ))
        ]
        .spacing(14),
        note(if crate::store::ENABLED {
            format!("{count} résultat(s) sur {} entrées", p.data.rows.len())
        } else {
            format!(
                "{} résultat(s) sur {} entrées · {} sélectionnée(s)",
                count,
                p.data.rows.len(),
                p.selected.len()
            )
        })
    ]
    .spacing(10);
    if !crate::store::ENABLED && !authorized {
        tools = tools.push(note(if app.restart {
            "Redémarrez avant toute modification."
        } else {
            "Pour modifier des produits, activez les droits administrateur du même compte."
        }));
    }
    if !crate::store::ENABLED && !p.selected.is_empty() {
        let review = |action| {
            (authorized && idle && p.permitted(action)).then_some(send(Event::Review(action)))
        };
        tools = tools.push(
            row![
                action("Réparer…", review(Action::Repair), false),
                action("Désinstaller…", review(Action::Remove), false),
                action("Désélectionner", idle.then_some(send(Event::Clear)), false)
            ]
            .spacing(8),
        );
    }
    for msg in &p.data.notes {
        tools = tools.push(note(msg.as_str()));
    }
    body = body.push(card(tools));
    if count == 0 {
        return body
            .push(note("Aucune correspondance. Essayez un autre filtre."))
            .into();
    }
    for &i in rows.iter().skip(p.page * PAGE).take(PAGE) {
        let row = &p.data.rows[i];
        let open = p.details == Some(i);
        let editable =
            row.request(Action::Repair).is_some() || row.request(Action::Remove).is_some();
        let mut line = column![
            row![
                (!crate::store::ENABLED)
                    .then(|| checkbox(p.selected.contains(&row.id)).on_toggle_maybe(
                        (idle && editable).then_some(move |v| send(Event::Toggle(i, v)))
                    )),
                column![
                    label(row.name.as_str()),
                    note(format!(
                        "{}{} · {} · {}",
                        known(&row.version),
                        if row.uncertain { " (?)" } else { "" },
                        row.source().label(),
                        size(row)
                    )),
                    note(format!(
                        "{} · {} · {}",
                        known(&row.publisher),
                        row.scope(),
                        known(&row.arch)
                    ))
                ]
                .width(Fill)
                .spacing(4),
                action(
                    if open { "Réduire" } else { "Détails" },
                    idle.then_some(send(Event::Details(i))),
                    false
                )
            ]
            .spacing(10)
            .align_y(Center)
        ]
        .spacing(9);
        if open {
            line = line.push(detail(row));
            if row.location.is_some() && row.source() != Source::Portable {
                line=line.push(action("Mesurer le dossier",idle.then_some(send(Event::Measure(i))),false))
                    .push(note("Peut inclure des fichiers partagés. La mesure ne prédit pas l’espace récupérable."));
            }
            if row.source() == Source::Portable {
                line = line.push(action(
                    "Retirer de la liste uniquement",
                    idle.then_some(send(Event::Forget(i))),
                    false,
                ));
            }
        }
        body = body.push(card(line));
    }
    if count > PAGE {
        body = body.push(
            row![
                action(
                    "Précédente",
                    (idle && p.page > 0).then(|| send(Event::Page(p.page - 1))),
                    false
                ),
                note(format!("{} / {}", p.page + 1, count.div_ceil(PAGE))),
                action(
                    "Suivante",
                    (idle && (p.page + 1) * PAGE < count).then_some(send(Event::Page(p.page + 1))),
                    false
                )
            ]
            .spacing(12)
            .align_y(Center),
        );
    }
    body.into()
}
