use super::*;
use crate::cleanup::{Age, Totals};
use iced::widget::column;

pub(super) fn diagnostic(app: &App) -> View<'_> {
    let mut body = column![heading(
        "Caches et temporaires",
        "Diagnostic en lecture seule · aucune suppression. Seuls les totaux restent en mémoire.",
    )]
    .spacing(14);
    if let Some(entry) = app.last.get(&Page::Caches) {
        body = body.push(report(entry));
    }
    body.push(summary(app)).into()
}

pub(super) fn summary(app: &App) -> View<'_> {
    let mut body = column![
        label("Fichiers temporaires et caches"),
        note("Compte actuel · Temp, Edge, Chrome, Brave, Vivaldi et Firefox. Sessions, cookies, identifiants, téléchargements et caches de shaders exclus."),
        launch(app, if app.cleanup.is_some() { "Actualiser l’estimation" } else { "Estimer l’espace" }, Job::PreviewCleanup, false)
    ].spacing(12);
    let Some(preview) = &app.cleanup else {
        return card(body.push(note("Une estimation affiche les volumes à partir de 7, 30 et 90 jours, sans modifier les fichiers.")));
    };
    let age = preview.age;
    let total = preview.total(age);
    let mut filters = row![].spacing(8);
    for threshold in Age::ALL {
        filters = filters.push(action(
            format!(
                "{} j · {}",
                threshold.days(),
                bytes(preview.total(threshold).bytes)
            ),
            app.idle().then_some(Message::CleanupAge(threshold)),
            age == threshold,
        ));
    }
    body = body
        .push(note(
            "Âge minimal depuis la dernière modification · seuils non cumulables",
        ))
        .push(filters)
        .push(label(format!(
            "{} fichier(s) · {} de données · {} sur le disque",
            total.count,
            bytes(total.bytes),
            bytes(total.allocated)
        )));
    let writable = !crate::store::ENABLED && app.page == Page::Maintenance;
    if writable && total.count != 0 {
        body = body.push(note("Un changement de seuil décoche la sélection. Fermez les navigateurs avant de nettoyer."))
            .push(row![
                action("Tout sélectionner", app.idle().then_some(Message::CleanupAll(true)), false),
                action("Tout désélectionner", app.idle().then_some(Message::CleanupAll(false)), false)
            ].spacing(8));
    }
    let mut selected = Totals::default();
    let mut order: [usize; TARGETS.len()] = std::array::from_fn(|i| i);
    order.sort_by_key(|&i| std::cmp::Reverse(preview.stats[i].totals(age).allocated));
    for i in order {
        let name = TARGETS[i].1;
        let stats = &preview.stats[i];
        let size = stats.totals(age);
        let name = if writable {
            let enabled = app.cleanup_enabled[i];
            if enabled {
                selected.add(size);
            }
            checkbox(enabled)
                .label(name)
                .text_size(14)
                .on_toggle_maybe(
                    (app.idle() && size.count > 0)
                        .then_some(move |enabled| Message::CleanupTarget(i, enabled)),
                )
                .into()
        } else {
            label(name)
        };
        let mut line = column![
            row![
                name,
                space::horizontal(),
                note(format!("{} fichier(s) · {}", size.count, bytes(size.bytes)))
            ]
            .spacing(8)
            .align_y(Center)
        ]
        .spacing(5);
        if size.count > 0 {
            let share = size.allocated as f64 / total.allocated.max(1) as f64;
            line = line
                .push(
                    iced::widget::progress_bar(0.0..=1., share as f32)
                        .girth(4)
                        .style(primary_meter),
                )
                .push(note(format!(
                    "{} sur le disque · plus ancien : {} j",
                    bytes(size.allocated),
                    stats.oldest_days
                )));
        }
        let profiles = if i == 0 {
            String::new()
        } else {
            format!("{} profil(s) · ", stats.profiles)
        };
        body = body.push(line.push(note(format!(
            "{profiles}{} plus récents · {} exclus",
            stats.newer(age),
            stats.excluded
        ))));
    }
    if writable && total.count != 0 {
        body = body.push(action(
            format!("Nettoyer · {}", bytes(selected.bytes)),
            (app.idle() && selected.count > 0).then_some(Message::RequestCleanup),
            true,
        ));
    }
    card(body)
}
