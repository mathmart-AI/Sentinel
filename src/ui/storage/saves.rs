use super::*;
use crate::storage::saves::{FORMATS, Mode, Plan};
use iced::widget::column;

pub(super) fn view(app: &App) -> View<'_> {
    let p = &app.storage;
    let mut body=column![
        heading("Sauvegardes de jeux", "Gardez une copie locale de vos parties. La restauration crée un autre dossier, sans remplacer vos fichiers.")
    ].spacing(14);
    if p.running() {
        return body.push(progress(app)).into();
    }
    if let Some(plan) = &p.save_plan {
        return body.push(preview(plan, app.idle())).into();
    }
    let idle = app.idle();
    let selected = idle && !p.save_input.trim().is_empty();
    body = body.push(
        row![
            light("Retour au stockage", send(Event::BrowseDisk)),
            space::horizontal(),
            action(
                "Actualiser les copies",
                idle.then_some(send(Event::Saves)),
                false
            )
        ]
        .spacing(6),
    );
    if let Some(error) = &p.error {
        body = body.push(text(error).size(15).style(RED.text()))
    }
    if let Some(result) = &p.result {
        body = body.push(card(label(result.as_str())))
    }
    if p.last_copy.is_some() {
        body = body.push(action(
            "Localiser la dernière copie",
            idle.then_some(send(Event::RevealCopy)),
            false,
        ));
    }
    body=body.push(card(column![
        label("Dossier du jeu"),
        note(r"Choisissez un sous-dossier de Saved Games, Documents\My Games ou LocalAppData\<jeu>\Saved\SaveGames."),
        row![
            text_input("Dossier contenant les parties",&p.save_input).on_input(|s|send(Event::Path(s))).padding(10).size(15),
            action("Parcourir…",idle.then_some(send(Event::Pick)),false)
        ].spacing(8).align_y(Center),
        note(format!("Fichiers directs uniquement : {FORMATS}. Fermez le jeu et suspendez la synchronisation cloud.")),
        action("Préparer une copie",selected.then_some(send(Event::PreviewBackup)),true)
    ].spacing(10)));

    let mut list = column![
        row![
            label("Mes copies locales"),
            space::horizontal(),
            badge(p.copies.len().to_string(), TEAL)
        ]
        .align_y(Center)
    ]
    .spacing(12);
    if p.copies.is_empty() {
        list = list.push(note(
            "Aucune copie affichée. Créez une copie ou actualisez la liste.",
        ));
    } else {
        list=list.push(note("« Aperçu » vérifie les fichiers. « Comparer » ajoute les différences avec le dossier du jeu choisi ci-dessus."));
        for (i, copy) in p.copies.iter().enumerate() {
            list = list.push(
                row![
                    column![
                        label(crate::storage::saves::copy_name(&copy.path).unwrap_or("Partie")),
                        note(date(copy.created))
                    ]
                    .width(Fill)
                    .spacing(4),
                    action(
                        "Comparer",
                        selected.then_some(send(Event::PreviewRestore(i, true))),
                        false
                    ),
                    action(
                        "Aperçu",
                        idle.then_some(send(Event::PreviewRestore(i, false))),
                        false
                    )
                ]
                .spacing(6)
                .align_y(Center),
            );
        }
    }
    body.push(card(list)).into()
}

fn preview(plan: &Plan, ready: bool) -> View<'_> {
    let backup = plan.mode == Mode::Backup;
    let mut body = column![
        row![
            label(if backup {
                "Aperçu de la copie"
            } else {
                "Aperçu de la restauration"
            }),
            space::horizontal(),
            badge(
                format!(
                    "{} · {}",
                    files(plan.files().len() as u32),
                    bytes(plan.bytes())
                ),
                TEAL
            )
        ]
        .align_y(Center),
        note(format!("Source · {}", plan.game)),
        label(plan.source.display().to_string()),
        note("Nouveau dossier créé dans"),
        label(plan.target.display().to_string()),
    ]
    .spacing(9);
    if backup {
        body=body.push(note(format!("{} autres éléments ignorés, sous-dossiers compris. Pas de chiffrement ni de copie hors du PC.",plan.ignored())));
    } else if let Some(path) = plan.comparison() {
        body = body.push(note(format!(
            "Comparaison locale : {} · {} autres parties laissées en place.",
            path.display(),
            plan.extra()
        )));
    } else {
        body = body.push(note(
            "Empreintes vérifiées. Pas de comparaison avec votre jeu actuel.",
        ));
    }
    body=body.push(text("Fermez le jeu et suspendez la synchronisation. Sentinel ne connaît pas la version dans le cloud.").size(14).style(WARM.text()));
    body = body.push(
        row![
            light("Annuler", send(Event::Cancel)),
            action(
                if backup {
                    "Créer la copie"
                } else {
                    "Restaurer à part"
                },
                ready.then_some(send(Event::Confirm)),
                true
            ),
        ]
        .spacing(8),
    );
    let mut list = column![label(if backup {
        "Fichiers à copier"
    } else {
        "Fichiers à restaurer"
    })]
    .spacing(10);
    for (name, item) in plan.files() {
        let mut line = row![
            column![
                label(name.as_str()),
                note(format!("{} · {}", bytes(item.bytes), date(item.modified)))
            ]
            .width(Fill)
            .spacing(4),
        ]
        .align_y(Center)
        .spacing(8);
        if let Some(status) = plan.status(name) {
            line = line.push(badge(
                status,
                if status == "Identique" { TEAL } else { WARM },
            ));
        }
        list = list.push(line)
    }
    column![card(body), card(list)].spacing(14).into()
}
