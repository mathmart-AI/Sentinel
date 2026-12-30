//! Before / after comparisons for the full GitHub edition.
use super::*;
use crate::benchmark::{Journal, MAX_RUNS, METRICS, Report, Run, Score, Select};
use iced::widget::column;
mod series;

fn metric(score: Option<Score>) -> String {
    score.map(Score::display).unwrap_or_else(|| "—".into())
}

fn summary(run: &Run) -> String {
    let c = &run.context;
    let load = c.load.map_or_else(|| "—".into(), |n| format!("{n} %"));
    let profile = run.profile.map_or("non identifié", Profile::name);
    format!(
        "Profil : {profile} · CPU : {load}\n{} · Build {}",
        c.power(),
        c.build.as_deref().unwrap_or("inconnu")
    )
}

fn tile<'a>(title: &'static str, run: Option<&'a Run>, accent: Tone) -> View<'a> {
    let mut body = column![badge(title, accent)].spacing(7);
    if let Some(r) = run {
        body = body
            .push(label(r.report.when.display()))
            .push(note(summary(r)));
    } else {
        body = body.push(label("En attente")).push(note(
            "Appliquez un profil si vous le souhaitez, puis cliquez sur « Mesurer B ».",
        ));
    }
    container(body)
        .padding(13)
        .width(Fill)
        .style(move |t| {
            surface(
                accent.get(t).scale_alpha(0.045),
                accent.get(t).scale_alpha(0.2),
                12.,
            )
        })
        .into()
}

fn comparison<'a>(a: &'a Run, b: Option<&'a Run>) -> View<'a> {
    let mut rows = column![
        row![
            tile("A  ·  Référence", Some(a), BLUE),
            tile("B  ·  Après", b, TEAL)
        ]
        .spacing(10),
        row![
            container(note("Composant")).width(Fill),
            container(note("A")).width(70),
            container(note("B")).width(70),
            container(note("B − A")).width(112)
        ]
        .align_y(Center)
    ]
    .spacing(10);
    let mut reasons = Vec::new();
    for (i, name) in METRICS.into_iter().enumerate() {
        let x = a.report.scores[i];
        let y = b.and_then(|r| r.report.scores[i]);
        let reason = b.and_then(|r| a.context.reason(&r.context, i));
        let delta = match (x, y, reason) {
            (Some(x), Some(y), None) => {
                let value = x.delta(y);
                let tone = if y > x {
                    TEAL
                } else if x == y {
                    MUTED
                } else {
                    WARM
                };
                badge(value, tone)
            }
            (_, _, Some(why)) => {
                if !reasons.contains(&why) {
                    reasons.push(why);
                }
                note("Écart masqué")
            }
            _ => note("—"),
        };
        rows = rows.push(
            row![
                container(if i == 0 { label(name) } else { note(name) }).width(Fill),
                container(label(metric(x))).width(70),
                container(label(metric(y))).width(70),
                container(delta).width(112),
            ]
            .align_y(Center),
        );
    }
    if let Some(b) = b {
        if a.context.scheme.is_some()
            && b.context.scheme.is_some()
            && a.context.scheme != b.context.scheme
        {
            rows = rows.push(note(
                "Le plan d’alimentation a changé entre A et B. Il peut influencer les résultats.",
            ));
        }
        for reason in reasons {
            rows = rows.push(
                text(format!("Écart masqué · {reason}"))
                    .size(14)
                    .style(WARM.text()),
            );
        }
    }
    rows=rows.push(note("Points WinSAT sur 9,9. Un écart ne mesure pas un pourcentage de gain ni l’effet certain d’un profil."));
    card(rows)
}

fn latest(r: &Report) -> View<'_> {
    let mut body = column![
        row![
            badge("Windows · lecture seule", BLUE),
            note(r.when.display())
        ]
        .align_y(Center)
        .spacing(10),
    ]
    .spacing(7);
    for (name, score) in METRICS.into_iter().zip(r.scores) {
        body = body
            .push(row![container(note(name)).width(Fill), label(metric(score))].align_y(Center));
    }
    card(body)
}

fn edit<'a>(name: &'static str, selection: Select, allowed: bool) -> View<'a> {
    action(
        name,
        allowed.then_some(Message::Request(Job::EditBenchmark(selection))),
        false,
    )
}

fn history<'a>(book: &'a Journal, idle: bool) -> View<'a> {
    let mut body = column![
        row![
            container(label("Historique local")).width(Fill),
            badge(format!("{} / {MAX_RUNS}", book.runs.len()), BLUE)
        ].align_y(Center),
        note("Choisissez A, puis une mesure B plus récente. À la limite de 30 essais, le plus ancien est remplacé, sauf la référence A."),
    ].spacing(12);
    for run in book.runs.iter().rev() {
        let id = run.report.when;
        let a = book.reference == Some(id);
        let b = book.after == Some(id);
        let title = match (a, b) {
            (true, _) => "A · ",
            (_, true) => "B · ",
            _ if book.return_id() == Some(id) => "C · ",
            _ => "",
        };
        let description = format!("{} · {}", metric(run.report.scores[0]), run.context.power());
        let row = row![
            container(
                column![label(format!("{title}{}", id.display())), note(description)].spacing(3)
            )
            .width(Fill),
            edit("Choisir A", Select::Pin(id), idle && !a),
            edit(
                "Choisir B",
                Select::Compare(id),
                idle && !b && book.reference.is_some_and(|t| t < id)
            ),
            edit("Retirer", Select::Remove(id), idle),
        ]
        .spacing(6)
        .align_y(Center);
        body = body.push(row);
    }
    card(body)
}

fn changes(book: &Journal) -> Option<View<'_>> {
    let a = book.reference?;
    let mut list = column![label("Réglages vérifiés depuis A")].spacing(8);
    let mut any = false;
    for change in book.changes.iter().rev().filter(|c| c.when > a) {
        let labels = LABELS
            .into_iter()
            .chain(["Alimentation"])
            .zip(change.changed)
            .filter_map(|(name, on)| on.then_some(name))
            .collect::<Vec<_>>()
            .join(", ");
        let period = if book.after.is_some_and(|b| change.when >= b) {
            "Après B"
        } else if book.after.is_some() {
            "Entre A et B"
        } else {
            "Depuis A"
        };
        list = list
            .push(
                row![
                    badge(period, TEAL),
                    label(change.profile.name()),
                    note(change.when.display())
                ]
                .spacing(8)
                .align_y(Center),
            )
            .push(note(labels));
        any = true;
    }
    any.then(|| card(list))
}

fn hardware<'a>(a: &'a Run, b: Option<&'a Run>) -> View<'a> {
    let mut body = column![label("Configuration des essais")].spacing(8);
    let fields = |r: &'a Run| {
        let c = &r.context;
        [&c.cpu, &c.memory, &c.disk, &c.graphics, &c.drivers]
    };
    for (i, name) in ["Processeur", "Mémoire", "Disque", "Graphisme", "Pilotes"]
        .into_iter()
        .enumerate()
    {
        let x = fields(a)[i].as_deref().unwrap_or("Inconnu");
        let y = b.map(|r| fields(r)[i].as_deref().unwrap_or("Inconnu"));
        let value = match y {
            Some(y) if x != y => format!("A : {x}\nB : {y}"),
            _ => x.to_owned(),
        };
        body = body.push(
            row![
                container(note(name)).width(125),
                container(note(value)).width(Fill)
            ]
            .spacing(10),
        );
    }
    card(body)
}

pub(super) fn view(app: &App) -> View<'_> {
    let panel = &app.benchmark;
    if panel.selection.view == crate::benchmark::Choice::Groups {
        return series::view(app);
    }
    let book = &panel.book;
    let a = book.find(book.reference);
    let b = book.find(book.after);
    let idle = app.idle() && app.benchmark_available();
    let ready = idle && !app.restart && !app.monitor.recording();
    let title = if a.is_none() {
        "Mesurer A"
    } else if book.awaiting_c() {
        "Mesurer C"
    } else {
        "Mesurer B"
    };
    let mut body = column![
        heading(
            "Benchmark",
            "Comparez votre PC avant et après un changement, avec l’évaluation Windows WinSAT."
        ),
        series::tabs(panel.selection.view, idle),
        row![
            if app.admin.is_some() {
                action(
                    title,
                    ready.then_some(Message::Request(Job::Admin(AdminTask::Benchmark))),
                    true,
                )
            } else {
                action(
                    "Activer les droits",
                    ready.then_some(Message::Request(Job::Connect)),
                    true,
                )
            },
            launch(app, "Consulter le dernier bilan", Job::ReadBenchmark, false),
            light("Profils", Message::Go(Page::Profiles))
        ]
        .spacing(10)
        .align_y(Center)
    ]
    .spacing(14);
    if !app.benchmark_available() {
        body = body.push(note(
            "Historique inaccessible. Vérifiez benchmark-v2.json (ou v1 avant migration), puis rouvrez Sentinel. La consultation du bilan Windows reste disponible.",
        ));
    } else if app.restart {
        body = body.push(note(
            "Terminez le redémarrage demandé par Windows avant de mesurer.",
        ));
    } else if app.monitor.recording() {
        body = body.push(note("Terminez d’abord votre essai dans le Moniteur."));
    }
    if let Some(entry) = app.last.get(&Page::Benchmark) {
        for item in &entry.details {
            body = body.push(finding(item));
        }
    }
    if let Some(report) = &panel.recent {
        body = body.push(latest(report));
    }
    if let Some(a) = a {
        if let Some(view) = series::restored(book, idle) {
            body = body.push(view)
        }
        body = body.push(comparison(a, b));
        if let Some(view) = changes(book) {
            body = body.push(view);
        }
        body = body.push(hardware(a, b));
    } else {
        body = body.push(card(column![
            badge("Avant / après", TEAL),
            label("1   Mesurez le PC au repos"),
            note("Branchez le PC et fermez les applications lourdes. Le test complet sollicite le matériel pendant plusieurs minutes et requiert les droits administrateur."),
            label("2   Changez un seul réglage"),
            note("Appliquez par exemple un profil. La référence A est conservée après fermeture ou redémarrage."),
            label("3   Relancez le test pour obtenir B"),
            note("Comparez les scores à charge similaire. Consulter un ancien bilan n’exécute aucun test et ne remplace jamais A."),
        ].spacing(10)));
    }
    if !book.runs.is_empty() {
        body = body.push(history(book, idle));
    }
    body = body.push(card(column![
        label("Et les jeux ?"),
        note("Le graphisme du bureau n’indique pas les FPS en jeu. Utilisez une capture PresentMon dans le Moniteur. Ces mesures ne changent pas le score de santé sur 100."),
        light("Ouvrir le Moniteur", Message::Go(Page::Monitor)),
    ].spacing(7)));
    body.into()
}
