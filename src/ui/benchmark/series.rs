use super::*;
use crate::benchmark::{Analysis, Choice, Event, ReturnState};
use iced::widget::column;

pub(super) fn tabs(active: Choice, idle: bool) -> View<'static> {
    let tab = |name: &'static str, view| {
        action(
            name,
            idle.then_some(Message::Series(Event::View(view))),
            active == view,
        )
    };
    row![
        tab("Mesures", Choice::Pair),
        tab("Séries et CSV", Choice::Groups)
    ]
    .spacing(8)
    .into()
}

pub(super) fn restored(book: &Journal, idle: bool) -> Option<View<'_>> {
    let r = book.recovery.as_ref()?;
    let (name, reason, tone) = match r.state {
        ReturnState::Ready if r.third.is_some() => (
            "C  ·  Après restauration",
            "Les réglages contrôlés correspondent à A. Le contexte matériel et la charge restent à comparer.",
            TEAL,
        ),
        ReturnState::Ready => (
            "Retour à A vérifié",
            "Vous pouvez confirmer un essai C. A et B restent conservées.",
            TEAL,
        ),
        ReturnState::Different => (
            "Sauvegarde restaurée",
            "Les réglages restaurés diffèrent de A. Pas de mesure C.",
            WARM,
        ),
        ReturnState::Unknown => (
            "Sauvegarde restaurée",
            "La paire A/B ne prouve pas un changement vérifié. Pas de mesure C.",
            MUTED,
        ),
        ReturnState::Partial => (
            "Restauration partielle",
            "Certains réglages ont été retrouvés, sans confirmation complète. Vérifiez Profils avant tout essai.",
            WARM,
        ),
        ReturnState::Failed => (
            "Restauration non confirmée",
            "Échec ou relecture impossible. Vérifiez Profils avant tout essai.",
            WARM,
        ),
    };
    let mut body = column![
        row![badge(name, tone), note(r.when.display())]
            .spacing(10)
            .align_y(Center),
        note(reason)
    ]
    .spacing(8);
    if let Some(b) = book.after.filter(|_| book.awaiting_c()) {
        body = body.push(edit("Ignorer C", Select::SkipReturn(b), idle));
    }
    let labels = LABELS
        .into_iter()
        .chain(["Alimentation"])
        .zip(r.restored)
        .filter_map(|(s, on)| on.then_some(s))
        .collect::<Vec<_>>();
    if !labels.is_empty() {
        body = body.push(note(format!(
            "Réglages rétablis et relus : {}.",
            labels.join(", ")
        )))
    }
    if let (Some(a), Some(c)) = (book.find(book.reference), book.find(r.third)) {
        body = body.push(label(format!(
            "C du {} · Écart C − A",
            c.report.when.display()
        )));
        for (i, name) in METRICS.into_iter().enumerate() {
            let delta = if let Some(why) = a.context.reason(&c.context, i) {
                note(why)
            } else if let (Some(x), Some(y)) = (a.report.scores[i], c.report.scores[i]) {
                badge(x.delta(y), BLUE)
            } else {
                note("—")
            };
            body = body.push(
                row![
                    container(note(name)).width(Fill),
                    container(label(metric(c.report.scores[i]))).width(65),
                    container(delta).width(Fill)
                ]
                .align_y(Center),
            )
        }
    }
    Some(card(body))
}

fn groups<'a>(data: &Analysis<'_>) -> View<'a> {
    let mut body=column![label("Variations par profil"),note("Médiane · minimum – maximum en points. Au moins deux essais compatibles par profil. L’écart entre médianes ne prouve pas un gain.")].spacing(9);
    for (k, g) in data.0.iter().enumerate() {
        let title = g.profile.map_or("Profil non identifié", Profile::name);
        body = body.push(
            row![
                badge(
                    format!("{title} · {}", counted(g.rows.len(), "essai")),
                    if k == 0 { BLUE } else { TEAL }
                ),
                note(if k == 0 {
                    "Première série"
                } else {
                    "Comparaison avec la première série"
                })
            ]
            .spacing(8)
            .align_y(Center),
        );
        if g.rows.len() < 2 {
            body = body.push(note(
                "Série incomplète : ajoutez une autre mesure de ce profil.",
            ));
            continue;
        }
        for (i, name) in METRICS.into_iter().enumerate() {
            let stats = match &g.metrics[i] {
                Ok(d) => d.summary(),
                Err(e) => e.to_string(),
            };
            let mut line = row![
                container(note(name)).width(145),
                container(note(stats)).width(Fill)
            ]
            .spacing(8)
            .align_y(Center);
            if k != 0 {
                let delta = match data.comparison(k, i) {
                    Ok(s) => s,
                    Err(e) => format!("Masqué · {e}"),
                };
                line = line.push(container(note(delta)).width(Fill));
            }
            body = body.push(line)
        }
    }
    card(body)
}

pub(super) fn view(app: &App) -> View<'_> {
    let idle = app.idle() && app.benchmark_available();
    let p = &app.benchmark;
    let s = &p.selection;
    let rows = s.rows(&p.book);
    let mut body = column![
        heading("Benchmark", "Séries de mesures · Édition complète"),
        tabs(s.view, idle)
    ]
    .spacing(14);
    if let Some(csv) = &s.preview {
        return body.push(card(column![
            label("Aperçu du CSV"),
            note(format!("{} · {} · dossier local des rapports. Aucun envoi.",counted(rows.len(),"mesure"),csv.filename())),
            row![action("Enregistrer le CSV",idle.then_some(Message::Series(Event::Save)),true),light("Annuler",Message::Series(Event::Cancel))].spacing(8),
            note("Le fichier ne contient ni nom de compte, ni chemin, ni identifiant matériel. Séparateur : point-virgule."),
            text(csv.text.as_str()).size(13).font(Font::MONOSPACE)
        ].spacing(10))).into();
    }
    let count = rows.len();
    let control = |title: &'static str, event, primary| {
        action(
            title,
            (idle && count != 0).then_some(Message::Series(event)),
            primary,
        )
    };
    body = body.push(
        row![
            if s.summary {
                control("Modifier le choix", Event::Summarize(false), false)
            } else {
                control("Comparer", Event::Summarize(true), true)
            },
            control("Aperçu CSV", Event::Preview, s.summary),
            if s.summary {
                light("Dossier des rapports", Message::Open(Destination::Reports))
            } else {
                control("Tout décocher", Event::Clear, false)
            }
        ]
        .spacing(8),
    );
    if count > 0 && s.summary {
        return body.push(groups(&Analysis::from_rows(&rows))).into();
    }
    let mut list=column![label(format!("Mesures sélectionnées · {count} / {}",p.book.runs.len())),
        note("Cochez les essais à comparer ou à exporter. Les groupes suivent la date de la première mesure sélectionnée. Les essais 6.5 restent exportables, sans déduire leurs réglages.")].spacing(10);
    if p.book.runs.is_empty() {
        list = list.push(note(
            "Aucune mesure enregistrée. Utilisez l’onglet Mesures pour démarrer.",
        ))
    }
    for r in p.book.runs.iter().rev() {
        let id = r.report.when;
        let toggle = checkbox(s.marked.contains(&id))
            .label(format!(
                "{} · {}",
                id.display(),
                r.profile.map_or("Non identifié", Profile::name)
            ))
            .size(19)
            .text_size(15)
            .on_toggle_maybe(idle.then_some(move |on| Message::Series(Event::Select(id, on))));
        list = list.push(
            row![
                container(toggle).width(Fill),
                note(r.context.power()),
                badge(metric(r.report.scores[0]), BLUE)
            ]
            .spacing(10)
            .align_y(Center),
        )
    }
    body.push(card(list))
        .push(light(
            "Ouvrir le dossier des rapports",
            Message::Open(Destination::Reports),
        ))
        .into()
}

fn counted(n: usize, label: &str) -> String {
    format!("{n} {label}{}", if n > 1 { "s" } else { "" })
}
