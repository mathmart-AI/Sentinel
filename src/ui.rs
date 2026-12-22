use crate::{
    Destination,
    app::{App, Category, Message, Page},
    cleanup::TARGETS,
    history::Entry,
    model::{AdminTask, Advice, Finding, FollowUp, Job, Level, Scan, bytes},
    profiles::{LABELS, Profile},
};
use iced::{
    Alignment::Center,
    Border, Color, Element, Fill, Font, Length, Theme, color, font,
    widget::{button, checkbox, column, container, row, scrollable, space, svg, text, text_input},
};
type View<'a> = Element<'a, Message>;

const BG: Color = color!(0xf2f5f9);
const PAPER: Color = Color::WHITE;
const INK: Color = color!(0x152840);
const MUTED: Color = color!(0x50647b);
const LINE: Color = color!(0xdce5ee);
const NAV: Color = color!(0x0d2038);
const TEAL: Color = color!(0x007367);
const MINT: Color = color!(0x71f0d7);
const PALE: Color = color!(0xb6cadd);
const WARM: Color = color!(0x965411);
const RED: Color = color!(0xad2f3e);
const BLUE: Color = color!(0x245891);
#[cfg(windows)]
pub const BODY: Font = Font::with_name("Segoe UI");
#[cfg(not(windows))]
pub const BODY: Font = Font::DEFAULT;
const MEDIUM: Font = Font {
    weight: font::Weight::Semibold,
    ..BODY
};
const BOLD: Font = Font {
    weight: font::Weight::Bold,
    ..BODY
};
const PER_PAGE: usize = 25;

pub fn theme() -> Theme {
    Theme::custom(
        "Sentinel",
        iced::theme::Palette {
            background: BG,
            text: INK,
            primary: TEAL,
            success: TEAL,
            warning: WARM,
            danger: RED,
        },
    )
}

fn color_for(level: Level) -> Color {
    match level {
        Level::Info => BLUE,
        Level::Ok => TEAL,
        Level::Warning => WARM,
        Level::Error | Level::Critical => RED,
    }
}

fn edge(c: Color, r: f32) -> Border {
    Border {
        radius: r.into(),
        width: 1.,
        color: c,
    }
}

fn surface(fill: Color, stroke: Color, r: f32) -> container::Style {
    container::Style::default()
        .background(fill)
        .border(edge(stroke, r))
}

fn card<'a>(content: impl Into<View<'a>>) -> View<'a> {
    container(content)
        .width(Fill)
        .padding(18)
        .style(|_| surface(PAPER, LINE, 14.))
        .into()
}

fn label<'a>(s: impl text::IntoFragment<'a>) -> View<'a> {
    text(s).size(16).font(MEDIUM).color(INK).into()
}
fn note<'a>(s: impl text::IntoFragment<'a>) -> View<'a> {
    text(s).size(14).color(MUTED).into()
}
fn badge<'a>(s: impl text::IntoFragment<'a>, tone: Color) -> View<'a> {
    container(text(s).size(12).font(MEDIUM).color(tone))
        .padding([4, 9])
        .style(move |_| surface(tone.scale_alpha(0.085), Color::TRANSPARENT, 7.))
        .into()
}

fn action<'a>(s: impl text::IntoFragment<'a>, msg: Option<Message>, primary: bool) -> View<'a> {
    button(text(s).size(14).font(MEDIUM))
        .padding([10, 15])
        .on_press_maybe(msg)
        .style(move |_, status| {
            let (bg, fg, stroke) = match (primary, status) {
                (_, button::Status::Disabled) => (color!(0xe6ecf2), color!(0x728299), LINE),
                (true, button::Status::Active) => (TEAL, PAPER, TEAL),
                (true, _) => (color!(0x035b54), PAPER, color!(0x035b54)),
                (false, button::Status::Active) => (PAPER, INK, LINE),
                (false, _) => (color!(0xe5f6f2), TEAL, TEAL),
            };
            button::Style {
                background: Some(bg.into()),
                text_color: fg,
                border: edge(stroke, 9.),
                ..Default::default()
            }
        })
        .into()
}
fn go<'a>(s: impl text::IntoFragment<'a>, msg: Message) -> View<'a> {
    action(s, Some(msg), true)
}
fn light<'a>(s: impl text::IntoFragment<'a>, msg: Message) -> View<'a> {
    action(s, Some(msg), false)
}

#[derive(Copy, Clone)]
enum Icon {
    Home,
    Pulse,
    Chip,
    Download,
    Shield,
    Sliders,
    Tool,
    Clock,
    Arrow,
    Check,
    Lightning,
}

fn icon<'a>(kind: Icon, tone: Color, size: u16) -> View<'a> {
    let path = match kind {
        Icon::Pulse => "M2 12h5l3-8 4 16 3-8h5",
        Icon::Home => "M3 3h7v7H3z M14 3h7v7h-7z M3 14h7v7H3z M14 14h7v7h-7z",
        Icon::Chip => {
            "M5 5h14v14H5z M9 9h6v6H9z M9 2v3 M15 2v3 M9 19v3 M15 19v3 M2 9h3 M2 15h3 M19 9h3 M19 15h3"
        }
        Icon::Download => "M12 3v12 M7 10l5 5 5-5 M4 15v4a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-4",
        Icon::Shield => "M12 2l8 3v6q0 7-8 11-8-4-8-11V5z M8.5 11.5l2.5 2.5 4.5-5",
        Icon::Sliders => {
            "M3 5h7m4 0h7 M3 12h12m4 0h2 M3 19h2m4 0h12 M10 3v4h4V3z M15 10v4h4v-4z M5 17v4h4v-4z"
        }
        Icon::Tool => {
            "M20 6l-4 4-3-3 4-4a6 6 0 0 0-7.5 7.5L3 17q-2 2 0 4t4 0l6.5-6.5A6 6 0 0 0 20 6z"
        }
        Icon::Clock => "M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0 M12 7v5l4 2",
        Icon::Arrow => "M5 12h14 M13 6l6 6-6 6",
        Icon::Check => "M5 12l5 5 9-10",
        Icon::Lightning => "M13 2L4 14h7l-1 8 10-12h-8z",
    };
    let data = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="{path}" fill="none" stroke="black" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>"#
    );
    svg(svg::Handle::from_memory(data.into_bytes()))
        .width(f32::from(size))
        .height(f32::from(size))
        .style(move |_, _| svg::Style { color: Some(tone) })
        .into()
}

const NAVIGATION: [(Page, &str, Icon); 8] = [
    (Page::Home, "Vue d’ensemble", Icon::Home),
    (Page::Diagnostics, "Diagnostics", Icon::Pulse),
    (Page::Devices, "Matériel", Icon::Chip),
    (Page::Updates, "Mises à jour", Icon::Download),
    (Page::Protection, "Sécurité", Icon::Shield),
    (Page::Profiles, "Profils", Icon::Sliders),
    (Page::Maintenance, "Entretien", Icon::Tool),
    (Page::History, "Historique", Icon::Clock),
];

fn sidebar(app: &App) -> View<'_> {
    let logo = svg(svg::Handle::from_memory(
        include_bytes!("../assets/sentinel.svg").as_slice(),
    ))
    .width(39)
    .height(39);
    let brand = row![logo, text("Sentinel").color(PAPER).size(25).font(BOLD)]
        .spacing(10)
        .align_y(Center);
    let mut list = column![container(brand).padding([8, 10]), space().height(15)].spacing(4);
    for (page, name, symbol) in NAVIGATION {
        if page == Page::History {
            list = list.push(space().height(9));
        }
        let active = app.page == page;
        let tint = if active { MINT } else { PALE };
        let nav = button(
            row![
                icon(symbol, tint, 19),
                text(name).font(MEDIUM).size(15).color(tint)
            ]
            .spacing(12)
            .align_y(Center),
        )
        .width(Fill)
        .padding([11, 14])
        .style(move |_, status| button::Style {
            background: Some(
                if active {
                    color!(0x174354)
                } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                    color!(0x172f4a)
                } else {
                    NAV
                }
                .into(),
            ),
            border: edge(Color::TRANSPARENT, 10.),
            ..Default::default()
        })
        .on_press_maybe(
            (app.busy.is_none() && app.confirmation.is_none()).then_some(Message::Go(page)),
        );
        list = list.push(nav);
    }
    let footer = column![
        row![
            icon(Icon::Shield, MINT, 16),
            text("Session locale").color(PALE).size(13)
        ]
        .spacing(8)
        .align_y(Center),
        text(concat!("Sentinel   ·   v", env!("CARGO_PKG_VERSION")))
            .size(12)
            .color(color!(0x91acc7))
    ]
    .spacing(8);
    container(
        list.push(space::vertical())
            .push(container(footer).padding([9, 12])),
    )
    .height(Fill)
    .width(212)
    .padding([18, 14])
    .style(|_| container::Style::default().background(NAV))
    .into()
}

fn heading<'a>(title: &'a str, subtitle: &'a str) -> View<'a> {
    column![text(title).font(BOLD).size(29).color(INK), note(subtitle)]
        .spacing(6)
        .into()
}
fn finding(item: &Finding) -> View<'_> {
    let mut details = column![label(item.title.as_str()), note(item.detail.as_str())]
        .spacing(4)
        .width(Fill);
    if let Some(next) = item.follow_up {
        let (name, msg) = match next {
            FollowUp::Security => ("Vérifier la protection", Message::Go(Page::Protection)),
            FollowUp::Updates => ("Mises à jour", Message::Go(Page::Updates)),
            FollowUp::Maintenance => ("Entretien", Message::Go(Page::Maintenance)),
            FollowUp::Profiles => ("Comparer les profils", Message::Go(Page::Profiles)),
            FollowUp::Reliability => (
                "Historique de fiabilité",
                Message::Open(Destination::Reliability),
            ),
            FollowUp::Logs => (
                "Observateur d’événements",
                Message::Open(Destination::EventViewer),
            ),
            FollowUp::Diagnostics => ("Diagnostics", Message::Go(Page::Diagnostics)),
            FollowUp::Startup => ("Gérer le démarrage", Message::Open(Destination::Startup)),
        };
        details = details.push(
            button(text(name).size(13).font(MEDIUM).color(TEAL))
                .padding([4, 0])
                .style(button::text)
                .on_press(msg),
        );
    }
    row![
        container(badge(item.level.label(), color_for(item.level))).width(98),
        details
    ]
    .spacing(7)
    .align_y(Center)
    .into()
}
fn report(entry: &Entry) -> View<'_> {
    let mut content = column![
        row![
            label(&*entry.task),
            space::horizontal(),
            note(crate::dates::timestamp(entry.when))
        ]
        .align_y(Center)
    ]
    .spacing(14);
    if let Some(health) = &entry.health {
        content = content.push(health_strip(health));
    }
    if let Some(trace) = &entry.trace {
        content = content.push(note(format!(
            "Sentinel {} · {trace}",
            entry.version.as_deref().unwrap_or_default()
        )));
    }
    for item in &entry.details {
        content = content.push(finding(item));
    }
    if entry.restart {
        content = content.push(badge("Redémarrage demandé par Windows", WARM));
    }
    card(content)
}

fn health_strip(health: &crate::health::Health) -> View<'static> {
    let metric = |name: &'static str, score: Option<u8>| {
        let tone = match score {
            Some(0..=69) => RED,
            Some(70..=89) => WARM,
            Some(90..=100) => TEAL,
            _ => MUTED,
        };
        column![
            text(name).size(13).color(MUTED),
            text(crate::health::display(score))
                .size(16)
                .font(MEDIUM)
                .color(tone)
        ]
        .width(Fill)
        .spacing(5)
    };
    let mut scores = row![metric("Global", health.total())].spacing(8);
    for (area, name, _) in crate::health::AREAS {
        scores = scores.push(metric(name, health.score(area)));
    }
    column![container(scores).padding(12).width(Fill).style(|_|surface(BG,LINE,9.)),
        note("Indices indicatifs sur les contrôles du bilan. Ils ne remplacent pas une analyse antivirus.")].spacing(9).into()
}

pub fn view(app: &App) -> View<'_> {
    let mut body = column![].spacing(16).width(Fill);
    if let Some(item) = &app.notice {
        body = body.push(card(finding(item)));
    }
    if !cfg!(windows) && !cfg!(test) {
        body = body.push(badge(
            "Aperçu de l’interface · opérations réservées à Windows",
            WARM,
        ));
    }
    if app.restart {
        body = body.push(badge(
            "Redémarrage demandé par Windows · enregistrez votre travail",
            WARM,
        ));
    }
    if let Some(job) = &app.confirmation {
        body = body.push(confirm(app, job));
    } else if let Some(job) = &app.busy {
        let mut progress = column![
            row![icon(Icon::Clock, TEAL, 29), label(app.elapsed())]
                .spacing(11)
                .align_y(Center),
            label(&*app.step),
            note(
                "Gardez Sentinel ouvert. Les résultats s’afficheront dès que Windows aura terminé."
            ),
        ]
        .spacing(16);
        if !app.previous_steps.is_empty() {
            progress = progress.push(label("Étapes précédentes"));
            for step in app.previous_steps.iter().rev() {
                progress = progress.push(
                    row![icon(Icon::Arrow, MUTED, 16), note(step.as_str())]
                        .spacing(9)
                        .align_y(Center),
                );
            }
        }
        body = body
            .push(heading(job.title(), "Opération en cours"))
            .push(card(progress));
    } else {
        let page = match app.page {
            Page::Home => home(app),
            Page::Devices => devices(app),
            Page::Updates => updates(app),
            Page::Protection => protection(app),
            Page::Diagnostics => diagnostics(app),
            Page::Profiles => profiles(app),
            Page::Maintenance => maintenance(app),
            Page::History => history(app),
        };
        body = body.push(page);
    }
    let body = container(body).padding([26, 30]).max_width(1160);
    row![
        sidebar(app),
        scrollable(container(body).center_x(Fill))
            .id("page")
            .height(Fill)
            .width(Fill)
    ]
    .into()
}

fn home(app: &App) -> View<'_> {
    let history = app.last.get(&Page::Home);
    let status = history
        .map(|r| format!("Dernier bilan à {}", crate::dates::clock(r.when)))
        .unwrap_or_else(|| "Diagnostic local  ·  sans modification".into());
    let hero = row![
        column![
            text(status).color(MINT).size(13).font(MEDIUM),
            text("Santé du PC").size(31).color(PAPER).font(BOLD),
            text("Vérifiez le matériel, le stockage et la protection de votre ordinateur.")
                .size(15)
                .color(PALE),
            space().height(2),
            button(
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
                .spacing(13)
            )
            .style(|_, state| button::Style {
                background: Some(
                    if state == button::Status::Active {
                        MINT
                    } else {
                        PAPER
                    }
                    .into()
                ),
                text_color: NAV,
                border: edge(Color::TRANSPARENT, 9.),
                ..Default::default()
            })
            .padding([11, 17])
            .on_press(Message::Request(Job::Overview))
        ]
        .spacing(9)
        .width(Length::FillPortion(6)),
        svg(svg::Handle::from_memory(
            include_bytes!("../assets/diagnostic.svg").as_slice()
        ))
        .width(Length::FillPortion(5))
        .height(163)
    ]
    .spacing(5)
    .align_y(Center);
    let mut page = column![
        row![
            heading("Vue d’ensemble", "Bilan et entretien du PC."),
            space::horizontal(),
            go("Tout corriger", Message::Request(Job::PlanRepairs))
        ]
        .align_y(Center),
        container(hero).padding([23, 26]).style(|_| surface(
            color!(0x12304d),
            color!(0x153753),
            18.
        )),
    ]
    .spacing(17);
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
                    Advice::Storage => Some(("Entretien", Message::Go(Page::Maintenance))),
                    Advice::Startup => Some(("Démarrage", Message::Open(Destination::Startup))),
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
    let tile = |name: &'static str, desc: &'static str, symbol, tone, dest| {
        button(
            column![
                row![
                    container(icon(symbol, tone, 22))
                        .padding(9)
                        .style(move |_| surface(tone.scale_alpha(0.09), Color::TRANSPARENT, 10.)),
                    space::horizontal(),
                    icon(Icon::Arrow, MUTED, 19)
                ]
                .align_y(Center),
                label(name),
                note(desc),
            ]
            .spacing(9),
        )
        .width(Fill)
        .padding(18)
        .style(move |_, status| button::Style {
            background: Some(PAPER.into()),
            text_color: INK,
            border: edge(
                if status == button::Status::Active {
                    LINE
                } else {
                    tone
                },
                14.,
            ),
            ..Default::default()
        })
        .on_press(Message::Go(dest))
    };
    page = page
        .push(
            row![
                text("Accès rapide").size(19).font(BOLD),
                space::horizontal(),
                light("Diagnostics avancés", Message::Go(Page::Diagnostics))
            ]
            .align_y(Center),
        )
        .push(
            row![
                tile(
                    "Tout mettre à jour",
                    "Pilotes, Windows et applications WinGet.",
                    Icon::Download,
                    BLUE,
                    Page::Updates
                ),
                tile(
                    "Analyse antivirus",
                    "Examiner les menaces avec Microsoft Defender.",
                    Icon::Shield,
                    TEAL,
                    Page::Protection
                )
            ]
            .spacing(14),
        )
        .push(
            row![
                tile(
                    "Profils d’optimisation",
                    "Choisir entre jeu, équilibre et autonomie.",
                    Icon::Lightning,
                    color!(0x7351ab),
                    Page::Profiles
                ),
                tile(
                    "Entretien du PC",
                    "Libérer de l’espace ou vérifier les fichiers système.",
                    Icon::Tool,
                    WARM,
                    Page::Maintenance
                )
            ]
            .spacing(14),
        );
    page.into()
}

fn devices(app: &App) -> View<'_> {
    let mut body = column![
        heading(
            "Matériel et pilotes",
            "Versions, fournisseurs et état des périphériques détectés par Windows."
        ),
        row![
            go("Actualiser", Message::Request(Job::Inventory)),
            light("Mises à jour", Message::Go(Page::Updates)),
            light(
                "Gestionnaire de périphériques",
                Message::Open(Destination::DeviceManager)
            )
        ]
        .spacing(10)
    ]
    .spacing(15);
    if let Some(report_data) = app.last.get(&Page::Devices) {
        body = body.push(report(report_data));
    }
    if let Some(devices) = &app.devices {
        let filtered: Vec<_> = devices
            .iter()
            .filter(|d| (!app.issues_only || d.needs_attention()) && d.matches(&app.filter))
            .collect();
        let pages = filtered.len().div_ceil(PER_PAGE).max(1);
        let index = app.device_page.min(pages - 1);
        body = body
            .push(
                row![
                    text_input("Composant, fabricant, version, INF ou code…", &app.filter)
                        .padding(10)
                        .size(14)
                        .on_input(Message::Filter),
                    checkbox(app.issues_only)
                        .label("À vérifier")
                        .text_size(14)
                        .on_toggle(Message::OnlyIssues)
                ]
                .spacing(16)
                .align_y(Center),
            )
            .push(
                row![
                    note(format!(
                        "Résultats · {}    Page {} / {pages}",
                        filtered.len(),
                        index + 1
                    )),
                    space::horizontal(),
                    action(
                        "Précédent",
                        (index > 0).then_some(Message::DevicePage(index.saturating_sub(1))),
                        false
                    ),
                    action(
                        "Suivant",
                        (index + 1 < pages).then_some(Message::DevicePage(index + 1)),
                        false
                    )
                ]
                .spacing(8)
                .align_y(Center),
            );
        for device in filtered.into_iter().skip(index * PER_PAGE).take(PER_PAGE) {
            let details = [
                &device.class,
                &device.provider,
                &device.version,
                &device.date,
                &device.inf,
            ]
            .into_iter()
            .map(|s| s.as_str())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("   ·   ");
            let mut description = column![label(&*device.name), note(details)]
                .spacing(6)
                .width(Fill);
            if let Some(guidance) = device.guidance() {
                description = description.push(note(guidance));
            }
            body = body.push(card(
                row![
                    description,
                    badge(
                        device.status(),
                        if device.needs_attention() {
                            WARM
                        } else if device.signed == Some(true) && device.problem == Some(0) {
                            TEAL
                        } else {
                            MUTED
                        }
                    )
                ]
                .align_y(Center)
                .spacing(10),
            ));
        }
    }
    body.into()
}

fn updates(app: &App) -> View<'_> {
    let offers = app.offers.as_deref().unwrap_or_default();
    let n = offers.iter().filter(|o| o.driver.is_some()).count();
    let automatic = app.automatic_keys().len();
    let ready = !app.restart && (automatic > 0 || app.can_upgrade_apps());
    let mut body = column![
        heading(
            "Mises à jour",
            "Pilotes et Windows via Windows Update · applications via WinGet."
        ),
        row![
            light("Actualiser", Message::Request(Job::Search)),
            space::horizontal(),
            action(
                "Tout mettre à jour",
                ready.then_some(Message::UpdateAll),
                true
            )
        ]
        .spacing(10)
        .align_y(Center),
    ]
    .spacing(14);
    if let Some(entry) = app.last.get(&Page::Updates) {
        if entry.task != Job::Search.title() {
            body = body.push(report(entry));
        } else {
            for item in entry.details.iter().filter(|f| {
                f.level >= Level::Warning
                    && f.title != "Périphériques"
                    && (f.title != "Applications · WinGet" || app.applications.is_none())
            }) {
                body = body.push(finding(item));
            }
        }
    }
    if app.offers.is_none() && app.applications.is_none() {
        return body.push(card(column![
            label("Pilotes, système et applications"),
            note("Actualisez la liste, puis utilisez « Tout mettre à jour ». Vous pourrez vérifier le lot avant l’installation."),
            light("Voir mon matériel",Message::Go(Page::Devices))
        ].spacing(12))).into();
    }
    let apps_summary = match &app.applications {
        Some(p) if p.can_upgrade && !p.packages.is_empty() => {
            format!("WinGet · aperçu : {}", p.packages.len())
        }
        Some(p) if p.can_upgrade => "WinGet · à vérifier".into(),
        Some(_) => "WinGet · hors lot".into(),
        None => "WinGet indisponible".into(),
    };
    body = body.push(note(format!(
        "Lot automatique : {automatic} sur {} offres Windows et pilotes · {apps_summary}",
        offers.len()
    )));
    let drivers = app.category == Category::Drivers;
    body = body.push(
        row![
            action(
                format!("Pilotes  ·  {n}"),
                Some(Message::Category(Category::Drivers)),
                drivers
            ),
            action(
                format!("Windows  ·  {}", offers.len() - n),
                Some(Message::Category(Category::Windows)),
                app.category == Category::Windows
            ),
            action(
                "Applications",
                Some(Message::Category(Category::Apps)),
                app.category == Category::Apps
            ),
        ]
        .spacing(8),
    );
    if app.category == Category::Apps {
        let Some(preview) = &app.applications else {
            return body.push(note("WinGet indisponible. Vérifiez le programme d’installation d’application de Microsoft dans le Store.")).into();
        };
        let mut pane = column![row![
            label(format!("WinGet · {}",preview.version)), space::horizontal(),
            action("Mettre à jour les applications", (!app.restart && preview.can_upgrade).then_some(Message::AppsOnly),true)
        ].align_y(Center), finding(&preview.status),
        note("Aperçu de 50 lignes maximum. Le lot est recalculé par WinGet au démarrage et peut inclure d’autres applications.")].spacing(12);
        for package in &preview.packages {
            pane = pane.push(note(package.as_str()));
        }
        return body.push(card(pane)).into();
    }
    if app.offers.is_none() {
        return body
            .push(note(
                "Windows Update n’a pas pu être interrogé. Les applications restent indépendantes.",
            ))
            .into();
    }
    let keys = app.keys();
    let selected_drivers = app
        .selection()
        .iter()
        .filter(|o| o.driver.is_some())
        .count();
    let count = if drivers { n } else { offers.len() - n };
    if count > 0 || !keys.is_empty() {
        body = body.push(card(
            column![
                row![
                    light(
                        if drivers {
                            "Tous les pilotes"
                        } else {
                            "Tout sélectionner"
                        },
                        Message::SelectAll
                    ),
                    light("Recommandés", Message::SelectRecommended),
                    light("Effacer", Message::Clear)
                ]
                .spacing(8),
                row![
                    note(format!(
                        "Sélection · Pilotes : {selected_drivers} · Windows : {}",
                        keys.len() - selected_drivers
                    )),
                    space::horizontal(),
                    action(
                        "Installer la sélection",
                        (!keys.is_empty() && !app.restart)
                            .then_some(Message::Request(Job::Admin(AdminTask::Install(keys)))),
                        true
                    )
                ]
                .spacing(8)
                .align_y(Center)
            ]
            .spacing(12),
        ));
    }
    let mut empty = true;
    let reasons = crate::catalog::exclusions(offers, app.devices.as_deref().unwrap_or_default());
    for (offer, reason) in offers
        .iter()
        .zip(reasons)
        .filter(|(o, _)| o.driver.is_some() == drivers)
    {
        empty = false;
        let key = offer.key();
        let checked = app.selected.contains(&key);
        let tag = match reason {
            Some(reason) => badge(reason, WARM),
            None if offer.optional => badge("Facultative", BLUE),
            _ => badge("Recommandée", TEAL),
        };
        let mut details = column![label(&*offer.title), tag].spacing(7).width(Fill);
        if let Some(d) = &offer.driver {
            let model = [&d.class, &d.vendor, &d.model, &d.date]
                .iter()
                .map(|s| s.as_str())
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" · ");
            if !model.is_empty() {
                details = details.push(note(model));
            }
            let devices = app.devices.as_deref().unwrap_or_default();
            let current = offer
                .related(devices)
                .take(3)
                .map(|dev| {
                    [
                        dev.name.as_str(),
                        if dev.version.is_empty() {
                            "version inconnue"
                        } else {
                            &dev.version
                        },
                        &dev.date,
                    ]
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(" · ")
                })
                .collect::<Vec<_>>();
            details = details.push(note(if current.is_empty() {
                "Version locale non associée avec certitude.".into()
            } else {
                format!("Actuellement · {}", current.join(", "))
            }));
        }
        let toggle = checkbox(checked).size(21).on_toggle_maybe(
            offer
                .blocked()
                .is_none()
                .then_some(move |value| Message::Select(key.clone(), value)),
        );
        body = body.push(card(row![toggle, details].spacing(14).align_y(Center)));
    }
    if empty {
        body = body.push(note(
            "Aucune proposition dans cette catégorie pour cette recherche.",
        ));
    }
    body.into()
}

fn protection(app: &App) -> View<'_> {
    let mut body = column![
        heading(
            "Sécurité",
            "Vérifiez les protections Windows et lancez une analyse antivirus à la demande."
        ),
        row![
            go("Vérifier la protection", Message::Request(Job::Protection)),
            light(
                "Audit avancé",
                Message::Request(Job::Admin(AdminTask::SecurityAudit))
            ),
            light("Sécurité Windows", Message::Open(Destination::Defender))
        ]
        .spacing(9)
    ]
    .spacing(15);
    if let Some(entry) = app.last.get(&Page::Protection)
        && entry.status == Level::Critical
    {
        body = body.push(report(entry));
    }
    let scan = |name: &'static str, desc: &'static str, kind| {
        card(
            column![
                icon(Icon::Shield, TEAL, 26),
                label(name),
                note(desc),
                go(
                    match kind {
                        Scan::Quick => "Lancer l’analyse rapide",
                        Scan::Full => "Lancer l’analyse complète",
                    },
                    Message::Request(Job::Admin(AdminTask::Antivirus(kind)))
                )
            ]
            .spacing(12),
        )
    };
    body = body
        .push(
            row![
                scan(
                    "Analyse rapide",
                    "Examine les zones les plus exposées de Windows.",
                    Scan::Quick
                ),
                scan(
                    "Analyse complète",
                    "Parcourt les fichiers du PC. Peut durer plusieurs heures.",
                    Scan::Full
                )
            ]
            .spacing(13),
        )
        .push(light(
            "Actualiser les signatures",
            Message::Request(Job::Admin(AdminTask::Signatures)),
        ));
    if let Some(entry) = app.last.get(&Page::Protection)
        && entry.status != Level::Critical
    {
        body = body.push(report(entry));
    }
    body.push(note("Un bilan de protection ne remplace pas une analyse. Aucune analyse ne garantit l’absence de logiciels malveillants.")).into()
}

fn profiles(app: &App) -> View<'_> {
    let mut body = column![
        heading(
            "Profils d’optimisation",
            "Les réglages s’appliquent à votre compte. Une sauvegarde conserve votre état initial."
        ),
        light("Relire les réglages", Message::Request(Job::ReadProfiles)),
    ]
    .spacing(14);
    if let Some(entry) = app.last.get(&Page::Profiles) {
        body = body.push(report(entry));
    }
    let Some(env) = &app.environment else {
        return body.into();
    };
    let selected = app.selected_profile();
    let tab = |p: Profile| action(p.name(), Some(Message::SetProfile(p)), selected == p);
    body = body.push(
        row![
            tab(Profile::Gaming),
            tab(Profile::Recording),
            tab(Profile::Balanced),
            tab(Profile::Battery),
            tab(Profile::Restore)
        ]
        .spacing(8),
    );
    let mut content = column![label(selected.name()), note(selected.description())].spacing(14);
    match env.plan(selected) {
        Ok(plan) => {
            if let Some(msg) = &plan.note {
                content = content.push(note(msg.clone()));
            }
            content = content.push(
                row![
                    container(label("Réglage")).width(Length::FillPortion(3)),
                    container(note("Actuel")).align_right(Length::FillPortion(3)),
                    space().width(16),
                    container(note("Après")).width(Length::FillPortion(3))
                ]
                .spacing(12)
                .align_y(Center),
            );
            for (i, key) in LABELS.iter().copied().chain(["Alimentation"]).enumerate() {
                let current = env.current.describe(i);
                let target = plan.target.describe(i);
                let tone = if current == target { MUTED } else { TEAL };
                content = content.push(
                    row![
                        container(note(key)).width(Length::FillPortion(3)),
                        container(
                            text(current)
                                .size(14)
                                .align_x(iced::alignment::Horizontal::Right)
                        )
                        .align_right(Length::FillPortion(3)),
                        icon(
                            if tone == TEAL {
                                Icon::Arrow
                            } else {
                                Icon::Check
                            },
                            tone,
                            16
                        ),
                        text(target)
                            .size(14)
                            .color(tone)
                            .width(Length::FillPortion(3))
                    ]
                    .spacing(12)
                    .align_y(Center),
                );
            }
            if plan.target != env.current || selected == Profile::Restore {
                content = content.push(go(
                    if selected == Profile::Restore {
                        "Restaurer les réglages"
                    } else {
                        "Appliquer ce profil"
                    },
                    Message::Request(Job::Apply(Box::new(plan))),
                ));
            } else {
                content = content.push(badge("Déjà configuré", TEAL));
            }
        }
        Err(e) => content = content.push(note(e)),
    }
    body.push(card(content)).push(note("Les stratégies d’entreprise peuvent primer sur ces réglages. Les performances dépendent du jeu et du matériel.")).into()
}

fn diagnostics(app: &App) -> View<'_> {
    if let Some(entry) = app.last.get(&Page::Diagnostics) {
        return diagnostic_results(app, entry);
    }
    let panel = |title: &'static str, desc: String, btn: &'static str, job| {
        container(card(
            column![label(title), note(desc), light(btn, Message::Request(job))].spacing(10),
        ))
        .width(Fill)
    };
    column![
        heading(
            "Diagnostics",
            "Examiner le PC, comprendre les alertes et choisir la suite."
        ),
        row![
            go(
                "Diagnostic complet",
                Message::Request(Job::Admin(AdminTask::Diagnostics))
            ),
            note("Lecture seule · aucune réparation. L’analyse antivirus reste séparée.")
        ]
        .spacing(14)
        .align_y(Center),
        row![
            panel(
                "Registre et sécurité",
                format!(
                    "{} réglages du PC et du compte. Corrections réversibles sur demande.",
                    crate::checks::SECURITY.len()
                ),
                "Vérifier le registre",
                Job::Registry
            ),
            panel(
                "Journaux Windows",
                "Cinq journaux sur sept jours. Erreurs récurrentes et pistes de résolution.".into(),
                "Lire les journaux",
                Job::Admin(AdminTask::Logs)
            ),
        ]
        .spacing(12),
        row![
            panel(
                "Performances",
                format!(
                    "Charge, mémoire, alimentation et {} réglages, dont le jeu et les captures.",
                    crate::checks::TUNING.len()
                ),
                "Analyser les performances",
                Job::Tuning
            ),
            panel(
                "Fragmentation",
                "Analyse des volumes fixes, sans défragmentation ni TRIM.".into(),
                "Analyser les disques",
                Job::Admin(AdminTask::DiskAnalysis)
            ),
        ]
        .spacing(12),
    ]
    .spacing(14)
    .into()
}

fn diagnostic_results<'a>(app: &'a App, entry: &'a Entry) -> View<'a> {
    let count = |level| {
        entry
            .details
            .iter()
            .filter(|item| item.level == level)
            .count()
    };
    let mut summary = row![note(format!("{} résultats", entry.details.len()))]
        .spacing(8)
        .align_y(Center);
    for (level, name) in [
        (Level::Critical, "Alertes"),
        (Level::Warning, "À vérifier"),
        (Level::Error, "Échecs"),
    ] {
        if count(level) > 0 {
            summary = summary.push(badge(
                format!("{name} · {}", count(level)),
                color_for(level),
            ));
        }
    }
    let mut actions = row![
        go("Tout corriger", Message::Request(Job::PlanRepairs)),
        light("Nouveau diagnostic", Message::DiagnosticsMenu)
    ]
    .spacing(10);
    if !app.preferences.is_empty() {
        actions = actions.push(light(
            if app.show_preferences {
                "Masquer les préférences".into()
            } else {
                format!("Préférences du compte · {}", app.preferences.len())
            },
            Message::TogglePreferences,
        ));
    }
    let mut body = column![
        row![
            text(&*entry.task).font(BOLD).size(25).color(INK),
            space::horizontal(),
            note(crate::dates::timestamp(entry.when))
        ]
        .align_y(Center),
        summary,
        actions,
    ]
    .spacing(13);
    if app.show_preferences && !app.preferences.is_empty() {
        let mut prefs = column![label("Préférences du compte"),
                note("Chaque changement demande confirmation. Une valeur absente suit les réglages Windows.")].spacing(10);
        for change in &app.preferences {
            prefs = prefs.push(
                row![
                    container(note(change.setting.describe(change.before.current))).width(Fill),
                    light(change.title(), Message::Request(Job::Preference(*change)))
                ]
                .spacing(8)
                .align_y(Center),
            );
        }
        body = body.push(card(prefs));
    }
    let mut results = column![
        row![
            text_input(
                "Rechercher un réglage, une source, un numéro…",
                &app.diagnostics_filter
            )
            .padding(9)
            .size(14)
            .on_input(Message::DiagnosticsFilter),
            checkbox(app.diagnostics_issues)
                .label("À examiner")
                .text_size(14)
                .on_toggle(Message::DiagnosticsIssues)
        ]
        .spacing(12)
        .align_y(Center),
    ]
    .spacing(14);
    let filter = app.diagnostics_filter.trim().to_lowercase();
    let mut shown = 0;
    for item in &entry.details {
        if app.diagnostics_issues && item.level < Level::Warning {
            continue;
        }
        if !filter.is_empty()
            && !item.title.to_lowercase().contains(&filter)
            && !item.detail.to_lowercase().contains(&filter)
        {
            continue;
        }
        shown += 1;
        results = results.push(finding(item));
    }
    if shown == 0 {
        results = results.push(note(if app.diagnostics_issues {
                "Aucun point à examiner pour ce filtre. Décochez « À examiner » pour voir les autres résultats."
            } else {
                "Aucun résultat pour ce filtre."
            }));
    }
    body.push(card(results)).into()
}

fn maintenance(app: &App) -> View<'_> {
    let mut body = column![
        row![
            heading("Entretien", "Windows, fichiers temporaires et stockage."),
            space::horizontal(),
            go("Tout corriger", Message::Request(Job::PlanRepairs))
        ]
        .align_y(Center)
    ]
    .spacing(14);
    if let Some(entry) = app.last.get(&Page::Maintenance) {
        body = body.push(report(entry));
    }
    let mut clean=column![
        label("Fichiers temporaires et caches"),
        note("Fichiers de plus de 7 jours du compte actuel. Fermez Edge et Chrome avant le nettoyage. Cookies, téléchargements et mots de passe exclus."),
        light("Estimer l’espace",Message::Request(Job::PreviewCleanup)),
    ].spacing(12);
    if let Some(preview) = &app.cleanup {
        let mut total_selected = 0;
        let mut selected_count = 0;
        for (i, (_, name)) in TARGETS.iter().enumerate() {
            let (n, total) = preview.counts[i];
            let enabled = app.cleanup_enabled[i];
            if enabled {
                total_selected += total;
                selected_count += n;
            }
            let toggle = checkbox(enabled)
                .label(*name)
                .text_size(14)
                .on_toggle_maybe(
                    (n > 0).then_some(move |enabled| Message::CleanupTarget(i, enabled)),
                );
            clean = clean.push(
                row![
                    toggle,
                    space::horizontal(),
                    note(format!("Fichiers · {n}     {}", bytes(total)))
                ]
                .spacing(8)
                .align_y(Center),
            );
        }
        if preview.count() != 0 {
            clean = clean.push(action(
                format!("Nettoyer · {}", bytes(total_selected)),
                (selected_count > 0).then_some(Message::RequestCleanup),
                true,
            ));
        }
    }
    let admin = |task| Message::Request(Job::Admin(task));
    let mut store=column![
        label("Composants Windows"),
        note("DISM vérifie si Windows recommande de retirer des composants remplacés. Aucune suppression pendant l’analyse."),
        light("Analyser les composants",admin(AdminTask::InspectStore))
    ].spacing(12);
    if let Some(preview) = app.store
        && !app.restart
    {
        store = store.push(note(preview.describe())).push(light(
            "Nettoyer après vérification",
            admin(AdminTask::CleanStore(preview)),
        ));
    }
    body.push(card(clean))
        .push(card(store))
        .push(card(column![
            label("Intégrité de Windows"),note("DISM vérifie les composants Windows. SFC contrôle les fichiers système protégés."),
            row![light("Vérifier sans réparer",admin(AdminTask::CheckSystem)),light("Réparer Windows",admin(AdminTask::RepairSystem))].spacing(10)
        ].spacing(12)))
        .push(card(column![
            label("Stockage et démarrage"),note("Vérifiez le volume système avant de l’optimiser. L’analyse seule ne défragmente pas les disques."),
            row![light("Analyser la fragmentation",admin(AdminTask::DiskAnalysis)),light("Vérifier le volume",admin(AdminTask::FileSystem))].spacing(10),
            row![light("Optimiser le disque",admin(AdminTask::OptimizeDisk)),light("Gérer le démarrage",Message::Open(Destination::Startup))].spacing(10)
        ].spacing(12))).into()
}

fn history(app: &App) -> View<'_> {
    let mut body = column![
        heading(
            "Historique",
            "Les 30 derniers rapports et journaux restent sur ce PC."
        ),
        row![
            light("Ouvrir le dossier", Message::Open(Destination::Reports)),
            note(r"%LOCALAPPDATA%\SentinelMaintenance")
        ]
        .spacing(12)
        .align_y(Center)
    ]
    .spacing(14);
    if let Some(i) = app.detail
        && let Some(entry) = app.entries.get(i)
    {
        return body
            .push(
                row![
                    light("Retour à la liste", Message::Detail(None)),
                    light("Copier le rapport", Message::Copy(i))
                ]
                .spacing(12),
            )
            .push(report(entry))
            .into();
    }
    if app.entries.is_empty() {
        return body
            .push(card(
                column![
                    label("Aucun rapport pour le moment"),
                    note("Lancez un premier bilan pour le retrouver ici."),
                    go("Vue d’ensemble", Message::Go(Page::Home))
                ]
                .spacing(12),
            ))
            .into();
    }
    for (i, entry) in app.entries.iter().enumerate() {
        body = body.push(card(
            row![
                badge(entry.status.label(), color_for(entry.status)),
                column![
                    label(entry.task.as_str()),
                    note(crate::dates::timestamp(entry.when))
                ]
                .width(Fill)
                .spacing(4),
                light("Détails", Message::Detail(Some(i)))
            ]
            .align_y(Center)
            .spacing(14),
        ));
    }
    body.into()
}

fn confirm<'a>(app: &'a App, job: &'a Job) -> View<'a> {
    let body = column![
        heading("Confirmation", job.title()),
        light("Retour", Message::Cancel)
    ]
    .spacing(16);
    let mut details = column![].spacing(12);
    match job {
        Job::Preference(change) => {
            let setting = change.setting;
            let (path, name) = setting.key();
            details = details.push(badge("Compte actuel uniquement", BLUE))
                .push(label(format!("{}  →  {}",setting.describe(change.before.current),setting.describe(change.after))))
                .push(note(format!("HKCU\\{path} · {name}")))
                .push(note(if change.before.backup.is_some() {
                    "La valeur d’origine sera rétablie. Si elle était absente, seule la valeur créée par Sentinel sera retirée."
                } else {
                    "L’état d’origine sera sauvegardé et vérifié avant l’écriture. Vous pourrez le rétablir dans Diagnostics → Registre."
                }))
                .push(note("La préférence peut nécessiter de rouvrir votre session. Une stratégie d’entreprise peut primer."));
        }
        Job::Admin(task) => {
            details = details
                .push(badge("Autorisation administrateur", BLUE))
                .push(note(task.explanation()));
            if let AdminTask::CleanStore(preview) = task {
                details = details
                    .push(badge("Suppression définitive", WARM))
                    .push(label(preview.describe()));
            }
        }
        Job::RepairAll {
            quick_scan,
            preferences,
        } => {
            details = details
                .push(badge("Autorisation administrateur", BLUE))
                .push(note(
                    AdminTask::RepairAll {
                        quick_scan: *quick_scan,
                    }
                    .explanation(),
                ))
                .push(
                    checkbox(*quick_scan)
                        .label("Ajouter l’analyse rapide Microsoft Defender")
                        .text_size(15)
                        .on_toggle(Message::QuickScan),
                )
                .push(note(
                    "Defender peut mettre des éléments en quarantaine selon vos règles Windows.",
                ));
            if !app.repair_options.is_empty() {
                details = details.push(
                    checkbox(!preferences.is_empty())
                        .label("Appliquer les préférences réversibles de ce compte")
                        .text_size(15)
                        .on_toggle(Message::RepairPreferences),
                );
                for change in &app.repair_options {
                    details = details.push(note(format!(
                        "{} → {}",
                        change.setting.describe(change.before.current),
                        change.setting.describe(change.after)
                    )));
                }
                details = details.push(note(
                    "Sauvegarde avant écriture. Restauration dans Diagnostics → Registre.",
                ));
            }
            details = details.push(note("Ce lot ne supprime pas de caches, ne modifie ni le BIOS ni les stratégies de sécurité et ne répare pas les pannes matérielles. Les mises à jour ont leur propre bouton."));
        }
        Job::UpdateAll { keys, apps } => {
            if !keys.is_empty() {
                let drivers = app
                    .selection()
                    .iter()
                    .filter(|o| o.driver.is_some())
                    .count();
                details = details.push(label(format!("Pilotes : {drivers} · Windows : {}",keys.len()-drivers)))
                    .push(note(AdminTask::InstallAll(Vec::new()).explanation()))
                    .push(note("Les pilotes sans point de restauration seront différés. En cas d’échec ou de redémarrage demandé, contrôlez le bilan avant de reprendre."));
                if app.can_upgrade_apps() {
                    details = details.push(
                        checkbox(apps.is_some())
                            .label("Mettre aussi les applications à jour avec WinGet")
                            .text_size(15)
                            .on_toggle(Message::IncludeApps),
                    );
                }
            }
            if let Some(options) = apps {
                details = details.push(label("Applications · WinGet"))
                    .push(note("Toutes les mises à jour applicables des sources configurées, y compris les nouvelles offres depuis la recherche. Fermez vos applications. Des installateurs peuvent demander votre autorisation."))
                    .push(checkbox(options.unknown).label("Versions inconnues · réinstallation possible").text_size(14).on_toggle(Message::Unknown))
                    .push(checkbox(options.pinned).label("Applications épinglées hors blocages stricts").text_size(14).on_toggle(Message::Pinned));
            }
        }
        Job::Apply(plan) => {
            details = details.push(note(plan.profile.description()));
            for change in plan.changes() {
                details = details.push(label(change));
            }
            if let Some(msg) = &plan.note {
                details = details.push(note(&**msg));
            }
        }
        Job::Cleanup(preview) => {
            details = details
                .push(badge("Suppression définitive", WARM))
                .push(label(format!(
                    "Fichiers · {}     {}",
                    preview.count(),
                    bytes(preview.size())
                )));
            for (i, (n, size)) in preview
                .counts
                .iter()
                .enumerate()
                .filter(|(_, pair)| pair.0 > 0)
            {
                details = details.push(note(format!("{} · {}  ({n})", TARGETS[i].1, bytes(*size))));
            }
            details=details.push(note("Les fichiers modifiés depuis l’estimation sont ignorés. Les autres seront supprimés sans passer par la corbeille."));
        }
        _ => (),
    }
    if matches!(
        job,
        Job::Admin(AdminTask::Install(_)) | Job::UpdateAll { .. }
    ) {
        for o in app.selection() {
            details = details.push(label(&*o.title));
            if o.older_than_installed(app.devices.as_deref().unwrap_or_default()) {
                details = details.push(badge("Pilote plus ancien que la version locale", WARM));
            }
            if let Some(license) = &o.license {
                details = details.push(scrollable(note(license.as_str())).height(145));
            }
        }
        if app.needs_license() {
            let consent = if matches!(job, Job::UpdateAll { apps: Some(_), .. }) {
                "J’accepte les accords des sources et paquets WinGet du lot et les licences Windows affichées."
            } else {
                "J’accepte les licences affichées pour cette sélection."
            };
            details = details.push(
                checkbox(app.consent)
                    .label(consent)
                    .text_size(14)
                    .on_toggle(Message::Consent),
            );
        }
    }
    let enabled = !app.needs_license() || app.consent;
    body.push(card(details))
        .push(
            row![
                action("Confirmer", enabled.then_some(Message::Confirm), true),
                light("Annuler", Message::Cancel)
            ]
            .spacing(11),
        )
        .into()
}
