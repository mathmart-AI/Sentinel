use super::*;
use iced::widget::column;

pub(super) fn view(app: &App) -> View<'_> {
    let mut body = column![
        heading("Centre de restauration", "Ce compte · choisissez une seule sauvegarde. Relisez l’aperçu puis confirmez. Les réglages sont revérifiés avant et après modification."),
        row![action("Retour aux profils",app.idle().then_some(Message::Backups),false),
            launch(app,"Actualiser les sauvegardes", Job::ReadBackups,false)].spacing(8)
    ].spacing(12);
    if let Some(last) = app.last.get(&Page::Profiles)
        && app.idle()
        && (last.task == Job::ReadBackups.title() || last.task.starts_with("Restaurer"))
    {
        let mut results = column![].spacing(6);
        for f in &last.details {
            if f.level >= Level::Warning || (f.level == Level::Ok && f.title == last.task) {
                results = results
                    .push(
                        row![badge(f.level.label(), color_for(f.level)), label(&*f.title)]
                            .spacing(7),
                    )
                    .push(note(&*f.detail));
            }
        }
        if last
            .details
            .iter()
            .any(|f| f.level >= Level::Warning || (f.level == Level::Ok && f.title == last.task))
        {
            body = body.push(card(results));
        }
    }
    let mut profiles = column![label("Profil et alimentation")].spacing(8);
    if let Some(env) = app.environment.as_ref() {
        if let Some(backup) = env.backup.as_ref() {
            profiles = profiles.push(badge(
                if backup.temporary {
                    "Session interrompue"
                } else if backup.pending.is_some() {
                    "Changement interrompu"
                } else {
                    "Sauvegarde du profil initial"
                },
                TEAL,
            ));
            match env.plan(Profile::Restore) {
                Ok(plan) => {
                    let changes = plan.changes();
                    if changes.is_empty() {
                        profiles=profiles.push(note("Aucun réglage à réécrire. La confirmation clôturera cette sauvegarde après vérification."));
                    }
                    for text in changes {
                        profiles = profiles.push(note(text));
                    }
                    if let Some(msg) = &plan.note {
                        profiles = profiles.push(note(msg.clone()));
                    }
                    profiles = profiles.push(launch(
                        app,
                        "Aperçu du profil",
                        Job::Apply(Box::new(plan)),
                        true,
                    ));
                }
                Err(e) => {
                    profiles = profiles
                        .push(badge("Restauration suspendue", WARM))
                        .push(note(e))
                }
            }
        } else {
            profiles = profiles.push(note("Aucun profil sauvegardé sur ce compte."));
        }
    } else {
        profiles = profiles.push(note(
            "État du profil indisponible. Actualisez les sauvegardes.",
        ));
    }
    body = body.push(card(profiles));
    let mut prefs = column![label("Préférences de l’Explorateur")].spacing(10);
    let mut shown = false;
    for change in app.preferences.iter().filter(|c| c.before.backup.is_some()) {
        if change.before.plan(change.setting).ok().flatten() != Some(*change) {
            continue;
        }
        shown = true;
        prefs = prefs.push(
            row![
                column![
                    label(change.title()),
                    note(format!(
                        "{} → {}",
                        change.setting.describe(change.before.current),
                        change.setting.describe(change.after)
                    ))
                ]
                .width(Fill)
                .spacing(4),
                launch(app, "Aperçu", Job::Preference(*change), false)
            ]
            .spacing(8)
            .align_y(Center),
        );
    }
    if !shown {
        prefs = prefs.push(note("Aucune préférence restaurable identifiée."));
    }
    body = body.push(card(prefs));
    let mut startup = column![label("Applications au démarrage")].spacing(10);
    if let Some(report) = &app.startup_report {
        let mut count = 0;
        for (item, change) in report.restorable() {
            count += 1;
            startup = startup.push(
                row![
                    column![
                        label(&*item.name),
                        note(format!(
                            "{} · désactivé → activé à la connexion",
                            item.publisher.as_deref().unwrap_or("Éditeur indisponible")
                        ))
                    ]
                    .width(Fill)
                    .spacing(4),
                    launch(
                        app,
                        "Voir l’aperçu",
                        Job::ChangeStartup(change.clone()),
                        false
                    )
                ]
                .spacing(8)
                .align_y(Center),
            );
        }
        if count == 0 {
            startup = startup.push(note("Aucun lancement compatible à restaurer."));
        }
        for detail in &report.notes {
            startup = startup.push(note(*detail));
        }
    } else {
        startup = startup.push(note("Démarrage non vérifié. Actualisez les sauvegardes."));
    }
    body.push(card(startup)).push(card(column![
        label("Ce qui se récupère autrement"),
        note("Parties de jeu : comparez une copie dans Stockage puis restaurez-la dans un dossier séparé. Pour un élément mis à la corbeille, utilisez la Corbeille de Windows s’il y est encore."),
        light("Ouvrir Stockage",Message::Go(Page::Storage)),
        label("Sans annulation directe dans Sentinel"),
        note("Le nettoyage définitif des caches et composants ne crée pas de copie. Une désinstallation, une mise à jour ou un pilote ne sont pas annulés par la restauration d’un profil. Consultez les options de Windows ou de l’éditeur.")
    ].spacing(9))).into()
}
