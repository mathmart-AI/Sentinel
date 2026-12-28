use super::{
    App, Center, Fill, Icon, MUTED, Message, Page, TEAL, View, WARM, action, badge, bytes, card,
    checkbox, column, icon, label, light, meter, note, row, space,
};
use crate::watch::{Event, Threshold};

fn setting<'a>(app: &App, on: bool, title: &'static str, event: fn(bool) -> Event) -> View<'a> {
    checkbox(on)
        .label(title)
        .text_size(14)
        .on_toggle_maybe(
            app.idle()
                .then_some(move |state| Message::Watch(event(state))),
        )
        .into()
}

pub(super) fn settings(app: &App) -> View<'_> {
    let watch = &app.watch;
    let s = watch.settings;
    let enabled = s.periodic || s.space || s.tray;
    let mut body = column![
        row![icon(Icon::Clock, TEAL, 21), label("Veille et alertes"), space::horizontal(),
             badge(if enabled { "Active" } else { "Désactivée" }, if enabled { TEAL } else { MUTED })]
            .align_y(Center).spacing(10),
        note("La veille continue quand vous réduisez Sentinel et s’arrête quand vous le quittez. Elle n’installe et ne supprime rien."),
        setting(app, s.periodic, "Vérifier la version de Sentinel toutes les 6 h", Event::Periodic),
        setting(app, s.tray, "Afficher l’icône et les avis près de l’horloge", Event::Tray),
    ].spacing(11);
    if s.tray {
        body = body.push(match watch.tray_ready {
            Some(true) => note("Un clic restaure Sentinel. Clic droit pour les raccourcis. Windows peut masquer l’icône ou les avis."),
            Some(false) => note("Icône indisponible. Utilisez la barre des tâches ou désactivez puis réactivez l’option."),
            None => note("Ajout de l’icône à la zone de notification…"),
        });
    }
    body = body.push(setting(
        app,
        s.space,
        "M’avertir si un disque fixe manque d’espace",
        Event::Space,
    ));
    if s.space {
        let mut thresholds = row![note("Espace libre sous")].align_y(Center).spacing(6);
        for threshold in Threshold::ALL {
            thresholds = thresholds.push(action(
                threshold.to_string(),
                app.idle()
                    .then_some(Message::Watch(Event::Threshold(threshold))),
                threshold == s.threshold,
            ));
        }
        let busy = watch.space.busy();
        body = body.push(thresholds.push(space::horizontal()).push(action(
            if busy { "Lecture…" } else { "Mesurer" },
            (app.idle() && !busy).then_some(Message::Watch(Event::Refresh)),
            false,
        )));
        body = body.push(note(format!("Mesure toutes les 15 min, sans lire les fichiers. Après « Masquer », le disque doit repasser à {} % libres avant une nouvelle alerte.", s.threshold.percent() + 2)));
        if let Some(at) = watch.space.last_at {
            body = body.push(note(format!(
                "Dernière mesure à {}",
                crate::dates::clock(at)
            )));
        }
        if let Some(scan) = &watch.space.last {
            for r in &scan.readings {
                let pct = (r.free as u128 * 100 / r.total as u128) as u8;
                let tone = if pct < s.threshold.percent() {
                    WARM
                } else {
                    TEAL
                };
                body = body.push(
                    row![
                        label(format!("{}:", r.letter)),
                        meter(f32::from(pct), tone),
                        note(format!("{} libres sur {}", bytes(r.free), bytes(r.total))),
                        badge(format!("{pct} % libres"), tone)
                    ]
                    .align_y(Center)
                    .spacing(10),
                );
            }
            if scan.unavailable != 0 || scan.readings.is_empty() {
                body = body.push(note("Mesure absente ou incomplète. Les volumes indisponibles ne comptent pas comme pleins."));
            }
        }
    }
    if watch.unsaved || watch.reminder_unsaved {
        body = body.push(note("Windows n’a pas enregistré une préférence ou un rappel. Le changement reste actif pour cette session."));
    }
    card(body)
}

pub(super) fn alert(app: &App) -> Option<View<'_>> {
    if !matches!(app.page, Page::Home | Page::Storage)
        || app.confirmation.is_some()
        || app.storage.previewing()
        || !app.watch.settings.space
        || app.support.is_some()
    {
        return None;
    }
    let s = app.watch.settings;
    let r = app.watch.space.alerts(s.threshold).next()?;
    let heading = format!("Peu d’espace sur {}:", r.letter);
    let detail = format!(
        "{} libres sur {} · seuil {}",
        bytes(r.free),
        bytes(r.total),
        s.threshold
    );
    Some(card(
        row![
            icon(Icon::Storage, WARM, 22),
            column![label(heading), note(detail)].width(Fill).spacing(4),
            (app.page == Page::Home).then(|| light("Stockage", Message::Go(Page::Storage))),
            light("Masquer", Message::Watch(Event::Dismiss(r.letter))),
        ]
        .spacing(10)
        .align_y(Center),
    ))
}
