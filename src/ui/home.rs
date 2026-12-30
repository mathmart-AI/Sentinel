//! Overview. Reuse completed measurements only; opening this page never
//! starts a provider or enables the optional activity journal.
use super::*;
use iced::widget::column;

fn hex(c: Color) -> String {
    let [r, g, b, _] = c.into_rgba8();
    format!("#{r:02x}{g:02x}{b:02x}")
}
fn gauge(score: u8, t: &iced::Theme) -> View<'static> {
    let tint = hex(match score {
        0..=69 => RED,
        70..=89 => WARM,
        _ => TEAL,
    }
    .get(t));
    let track = hex(if contrast_mode(t) {
        BG.get(t)
    } else {
        LINE.get(t)
    });
    // A radius of 100 / 2π gives the trail a circumference of 100 units.
    let ring = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="154" height="154" viewBox="0 0 40 40">
      <circle cx="20" cy="20" r="15.9155" fill="none" stroke="{track}" stroke-width="2.1"/>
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
                    .style(INK.text()),
                text("sur 100").size(14).style(MUTED.text()),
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
    let t = app.theme();
    let visual: View<'a> = if let Some(value) = score {
        gauge(value, &t)
    } else if graphite(&t) || contrast_mode(&t) {
        // No score before a complete assessment: this is not a data plot.
        let line = hex(TEAL.get(&t));
        let rim = hex(if contrast_mode(&t) { INK } else { FIELD_LINE }.get(&t));
        let screen = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="210" height="140" viewBox="0 0 210 140" fill="none" stroke-linecap="round" stroke-linejoin="round">
            <g stroke="{rim}" stroke-width="2.5">
              <rect x="28" y="17" width="154" height="95" rx="10"/>
              <path d="M28 94H182M96 113L92 125M114 113L118 125M82 126H128"/>
            </g>
            <path stroke="{line}" stroke-width="3.5" d="M47 60H74L84 44L98 76L114 34L128 60H162"/>
            <circle cx="105" cy="103" r="2" fill="{line}"/>
        </svg>"##
        );
        svg(svg::Handle::from_memory(screen.into_bytes()))
            .width(Fill)
            .height(140)
            .into()
    } else {
        svg(svg::Handle::from_memory(
            include_bytes!("../../assets/diagnostic.svg").as_slice(),
        ))
        .width(Fill)
        .height(140)
        .into()
    };
    let start = launch(
        app,
        if history.is_some() {
            "Actualiser le bilan"
        } else {
            "Lancer le bilan"
        },
        Job::Overview,
        true,
    );
    let hero = row![
        column![
            row![
                icon(Icon::Shield, TEAL, 17),
                text(status).style(TEAL.text()).size(13).font(MEDIUM)
            ]
            .align_y(Center)
            .spacing(8),
            text(title).size(30).style(INK.text()).font(BOLD),
            text(description).size(15).style(MUTED.text()),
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
        .padding([18, 22])
        .style(|t| {
            if glass(t) {
                panel_style(t).background(
                    iced::gradient::Linear::new(1.35)
                        .add_stop(0., color!(0x373431))
                        .add_stop(0.74, color!(0x474440))
                        .add_stop(1., color!(0x302e2b)),
                )
            } else if graphite(t) || contrast_mode(t) {
                panel_style(t)
            } else {
                panel_style(t).background(
                    iced::gradient::Linear::new(1.82)
                        .add_stop(0., PAPER.get(t))
                        .add_stop(1., HIGHLIGHT.get(t)),
                )
            }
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
    button(
        row![
            icon(Icon::Monitor, TEAL, 18),
            text("Températures et applications")
                .size(14)
                .font(MEDIUM)
                .style(INK.text()),
            space::horizontal(),
            note(caption),
            icon(Icon::Arrow, MUTED, 16)
        ]
        .align_y(Center)
        .spacing(10),
    )
    .padding([9, 16])
    .width(Fill)
    .style(|t, state| button::Style {
        background: Some(PAPER.get(t).into()),
        text_color: INK.get(t),
        border: edge(
            if matches!(state, button::Status::Active) {
                LINE.get(t)
            } else {
                TEAL.get(t)
            },
            13.,
        ),
        ..Default::default()
    })
    .on_press(target)
    .into()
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
            light(
                if app.workspace.editor.is_some() {
                    "Terminé"
                } else {
                    "Personnaliser"
                },
                Message::Workspace(crate::app::workspace::Action::Configure)
            ),
            (!crate::store::ENABLED).then(|| action(
                "Tout corriger",
                app.idle().then_some(Message::Repair),
                true
            ))
        ]
        .align_y(Center)
        .spacing(9),
        app.workspace
            .editor
            .map(|focus| widgets::configure(app, focus)),
        overview(app, history)
    ]
    .spacing(12);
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
    }
    #[cfg(not(feature = "store"))]
    {
        page = page.push(activity_link(app));
    }
    if let Some(dashboard) = widgets::dashboard(app) {
        page = page.push(dashboard);
    }
    if app.workspace.hints {
        let chart = app
            .workspace
            .visible(crate::app::workspace::Widget::Monitor);
        page = page.push(note(if chart {
            "F6 : navigation · F7 : personnaliser · Tab : parcourir · Entrée : ouvrir · Échap : quitter · Flèches : courbe · Maj + flèches : période"
        } else {
            "F6 : navigation · F7 : personnaliser · Tab : parcourir · Entrée : ouvrir · Échap : quitter"
        }));
    }
    if let Some(out) = history {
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
            (!app.workspace.visible(crate::app::workspace::Widget::Volume))
                .then(|| light("Stockage", Message::Go(Page::Storage))),
            light("Diagnostics avancés", Message::Go(Page::Diagnostics))
        ]
        .spacing(8)
        .align_y(Center),
    );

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
