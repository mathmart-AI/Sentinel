//! Overview. Reuse completed measurements only; opening this page never
//! starts a provider or enables the optional activity journal.
use super::*;
use iced::widget::column;

fn gauge(score: u8) -> View<'static> {
    let tint = match score {
        0..=69 => "#ff9ca7",
        70..=89 => "#ffcc8f",
        _ => "#70efd3",
    };
    // A radius of 100 / 2π gives the trail a circumference of 100 units.
    let ring = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="154" height="154" viewBox="0 0 40 40">
      <circle cx="20" cy="20" r="15.9155" fill="none" stroke="#315064" stroke-width="2.1"/>
      <circle cx="20" cy="20" r="15.9155" fill="none" stroke="{tint}" stroke-width="2.1" stroke-dasharray="{score} 100" transform="rotate(-90 20 20)"/>
    </svg>"##
    );
    iced::widget::stack![
        svg(svg::Handle::from_memory(ring.into_bytes()))
            .width(154)
            .height(154),
        container(
            column![
                text(score.to_string())
                    .size(36)
                    .font(BOLD)
                    .color(Color::WHITE),
                text("sur 100").size(14).color(PALE),
            ]
            .align_x(Center)
        )
        .center_x(154)
        .center_y(154)
    ]
    .into()
}

fn overview<'a>(app: &'a App, history: Option<&Entry>) -> View<'a> {
    let status = history
        .map(|r| format!("Dernier bilan · {}", crate::dates::timestamp(r.when)))
        .unwrap_or_else(|| "Diagnostic local · sans modification".into());
    let score = history.and_then(|out| out.health.as_ref()?.total());
    let (title, description) = match history {
        None => (
            "Santé du PC",
            "Vérifiez la sécurité, la fiabilité, le stockage et les performances.",
        ),
        Some(_) if score.is_none() => (
            "Bilan incomplet",
            "Certains contrôles sont indisponibles. Consultez le détail du bilan avant toute action.",
        ),
        Some(_) => (
            "Indice de santé",
            "Sécurité, fiabilité, stockage et performance du PC d’après le dernier bilan.",
        ),
    };
    let visual: View<'a> = if let Some(value) = score {
        gauge(value)
    } else {
        svg(svg::Handle::from_memory(
            include_bytes!("../../assets/diagnostic.svg").as_slice(),
        ))
        .width(Fill)
        .height(154)
        .into()
    };
    let start = button(
        row![
            text(if history.is_some() {
                "Actualiser le bilan"
            } else {
                "Lancer le bilan"
            })
            .size(15)
            .font(BOLD),
            icon(Icon::Arrow, NAV, 18)
        ]
        .align_y(Center)
        .spacing(13),
    )
    .style(|_, state| button::Style {
        background: Some(
            match state {
                button::Status::Active => MINT,
                button::Status::Disabled => PALE,
                _ => Color::WHITE,
            }
            .into(),
        ),
        text_color: NAV,
        border: edge(Color::TRANSPARENT, 11.),
        ..Default::default()
    })
    .padding([11, 17])
    .on_press_maybe(app.idle().then_some(Message::Request(Job::Overview)));
    let hero = row![
        column![
            row![
                icon(Icon::Pulse, MINT, 17),
                text(status).color(MINT).size(13).font(MEDIUM)
            ]
            .align_y(Center)
            .spacing(8),
            text(title).size(32).color(Color::WHITE).font(BOLD),
            text(description).size(15).color(PALE),
            space().height(3),
            start,
        ]
        .spacing(9)
        .width(Length::FillPortion(3)),
        container(visual).center_x(Length::FillPortion(2))
    ]
    .spacing(12)
    .align_y(Center);
    container(hero)
        .padding([20, 25])
        .style(|_| {
            let gradient = iced::gradient::Linear::new(1.95)
                .add_stop(0., color!(0x0f2942))
                .add_stop(0.65, color!(0x12334b))
                .add_stop(1., color!(0x114447));
            container::Style::default()
                .background(gradient)
                .border(edge(color!(0x20435a), 19.))
        })
        .into()
}

fn tile<'a>(
    name: &'static str,
    desc: &'static str,
    symbol: Icon,
    tone: Tone,
    msg: Message,
) -> View<'a> {
    button(
        row![
            container(icon(symbol, tone, 22))
                .padding(10)
                .style(move |t| surface(tone.get(t).scale_alpha(0.10), Color::TRANSPARENT, 13.)),
            column![label(name), note(desc)].spacing(4).width(Fill),
            icon(Icon::Arrow, MUTED, 16)
        ]
        .spacing(12)
        .align_y(Center),
    )
    .width(Fill)
    .padding([16, 15])
    .style(move |t, status| {
        let lifted = !matches!(status, button::Status::Active);
        button::Style {
            background: Some(PAPER.get(t).into()),
            text_color: INK.get(t),
            border: edge(if lifted { tone.get(t) } else { LINE.get(t) }, 15.),
            shadow: elevation(t, lifted),
            ..Default::default()
        }
    })
    .on_press(msg)
    .into()
}

#[cfg(not(feature = "store"))]
fn activity_link(app: &App) -> View<'_> {
    let (caption, target) = if app.monitor.recording() {
        ("Essai en cours · voir le suivi", Message::Go(Page::Monitor))
    } else if app.monitor.background() {
        ("Suivi 7 j actif · voir les mesures", Message::OpenActivity)
    } else {
        ("En direct ou sur 7 jours", Message::OpenActivity)
    };
    tile(
        "Températures et applications",
        caption,
        Icon::Monitor,
        TEAL,
        target,
    )
}

pub(super) fn view(app: &App) -> View<'_> {
    let history = app.last.get(&Page::Home);
    let mut page = column![
        row![
            heading(
                "Vue d’ensemble",
                if crate::store::ENABLED {
                    "Diagnostic local · résultats conservés jusqu’à la fermeture."
                } else {
                    "Bilan et entretien du PC."
                }
            ),
            space::horizontal(),
            (!crate::store::ENABLED).then(|| action(
                "Tout corriger",
                app.idle().then_some(Message::Repair),
                true
            ))
        ]
        .align_y(Center),
        overview(app, history)
    ]
    .spacing(16);
    if let Some(out) = history {
        let issues = out
            .details
            .iter()
            .filter(|f| f.level >= Level::Warning)
            .count();
        if !app.advice.is_empty() {
            let mut advice = column![
                row![
                    label("Priorités du bilan"),
                    space::horizontal(),
                    badge(format!("À vérifier · {issues}"), color_for(out.status))
                ]
                .align_y(Center)
            ]
            .spacing(14);
            for item in &app.advice {
                let target = match item {
                    Advice::Threat => {
                        Some(("Sécurité Windows", Message::Open(Destination::Defender)))
                    }
                    Advice::Security => Some(("Sécurité", Message::Go(Page::Protection))),
                    Advice::Drivers => Some(("Matériel", Message::Go(Page::Devices))),
                    Advice::Storage => Some(("Stockage", Message::Go(Page::Storage))),
                    Advice::Startup => Some(("Démarrage", Message::Go(Page::Startup))),
                    Advice::Memory | Advice::Backup | Advice::Restart => None,
                };
                let mut line = row![container(note(item.detail())).width(Fill)]
                    .spacing(12)
                    .align_y(Center);
                if let Some((name, msg)) = target {
                    line = line.push(light(name, msg));
                }
                advice = advice.push(line);
            }
            page = page.push(card(advice));
        } else if issues > 0 {
            page = page.push(badge(
                format!("Points à vérifier dans le bilan · {issues}"),
                color_for(out.status),
            ));
        }
        page = page.push(report(out));
    }
    if crate::store::ENABLED {
        return page
            .push(row![
                tile("Stockage", "Explorez les dossiers volumineux et repérez les doublons.", Icon::Storage, TEAL, Message::Go(Page::Storage)),
                tile("Applications", "Comparez les versions et les tailles sur le disque.", Icon::Programs, BLUE, Message::Go(Page::Programs))
            ].spacing(14))
            .push(row![
                tile("Caches", "Estimez l’espace occupé par les fichiers anciens.", Icon::Tool, TEAL, Message::Go(Page::Caches)),
                tile("Moniteur", "Mesurez et comparez la charge du PC.", Icon::Monitor, BLUE, Message::Go(Page::Monitor))
            ].spacing(14))
            .push(card(column![
                label("À propos du diagnostic"),
                note("Aucun réglage n’est modifié. Les résultats restent sur ce PC. Certaines données peuvent être indisponibles avec les droits de votre compte."),
                row![
                    light("Confidentialité", Message::Open(Destination::Privacy)),
                    light("Assistance", Message::Open(Destination::Support)),
                    note("Liens externes · GitHub")
                ].spacing(10).align_y(Center)
            ].spacing(10))).into();
    }
    page = page.push(
        row![
            text("Accès rapide").size(19).font(BOLD).style(INK.text()),
            space::horizontal(),
            light("Diagnostics avancés", Message::Go(Page::Diagnostics))
        ]
        .align_y(Center),
    );
    #[cfg(not(feature = "store"))]
    {
        page = page.push(
            row![
                activity_link(app),
                tile(
                    "Stockage",
                    "Dossiers, doublons et sauvegardes",
                    Icon::Storage,
                    BLUE,
                    Message::Go(Page::Storage)
                )
            ]
            .spacing(13),
        );
    }
    page.push(
        row![
            tile(
                "Centre de mises à jour",
                "Pilotes, Windows et applications",
                Icon::Download,
                BLUE,
                Message::Go(Page::Updates)
            ),
            tile(
                "Analyse antivirus",
                "Microsoft Defender",
                Icon::Shield,
                TEAL,
                Message::Go(Page::Protection)
            )
        ]
        .spacing(13),
    )
    .push(
        row![
            tile(
                "Profils d’optimisation",
                "Jeu, équilibre et autonomie",
                Icon::Lightning,
                VIOLET,
                Message::Go(Page::Profiles)
            ),
            tile(
                "Entretien du PC",
                "Nettoyage et vérifications",
                Icon::Tool,
                WARM,
                Message::Go(Page::Maintenance)
            )
        ]
        .spacing(13),
    )
    .into()
}
