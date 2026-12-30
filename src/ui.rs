#[cfg(not(feature = "store"))]
mod activity;
#[cfg(not(feature = "store"))]
mod benchmark;
mod caches;
mod frames;
mod home;
mod monitor;
mod programs;
#[cfg(not(feature = "store"))]
mod restore;
mod startup;
mod storage;
#[cfg(not(feature = "store"))]
mod timeline;
#[cfg(not(feature = "store"))]
mod watch;
mod widgets;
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
    Border, Color, Element, Fill, Font, Length, color, font,
    widget::{button, column, container, row, scrollable, space, svg, text},
};
type View<'a> = Element<'a, Message>;

pub(crate) mod palette;
use palette::*;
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

#[cfg(test)]
pub fn theme() -> iced::Theme {
    palette::theme(false)
}

fn color_for(level: Level) -> Tone {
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

fn elevation(theme: &iced::Theme, raised: bool) -> iced::Shadow {
    if contrast_mode(theme) || (graphite(theme) && !glass(theme)) {
        return iced::Shadow::default();
    }
    let alpha = if theme.extended_palette().is_dark {
        0.18
    } else {
        0.055
    };
    iced::Shadow {
        color: if glass(theme) {
            Color::BLACK.scale_alpha(0.24)
        } else {
            NAV.scale_alpha(alpha)
        },
        offset: iced::Vector::new(0., if raised { 4. } else { 2. }),
        blur_radius: if raised { 12. } else { 6. },
    }
}

fn panel_style(t: &iced::Theme) -> container::Style {
    let mut style = surface(
        PAPER.get(t),
        LINE.get(t),
        if graphite(t) { 20. } else { 16. },
    );
    if glass(t) {
        style = style.background(
            iced::gradient::Linear::new(2.45)
                .add_stop(0., color!(0x474440))
                .add_stop(0.54, PAPER.get(t))
                .add_stop(1., color!(0x35322f)),
        );
    }
    style.shadow(elevation(t, false))
}

fn card<'a>(content: impl Into<View<'a>>) -> View<'a> {
    container(content)
        .width(Fill)
        .padding(18)
        .style(panel_style)
        .into()
}

fn label<'a>(s: impl text::IntoFragment<'a>) -> View<'a> {
    text(s).size(16).font(MEDIUM).style(INK.text()).into()
}
fn note<'a>(s: impl text::IntoFragment<'a>) -> View<'a> {
    text(s).size(14).style(MUTED.text()).into()
}

fn text_input<'a>(placeholder: &str, value: &str) -> iced::widget::TextInput<'a, Message> {
    use iced::widget::text_input::{Status, Style};
    iced::widget::text_input(placeholder, value).style(|t, status| {
        let (bg, fg, outline) = match status {
            Status::Disabled => (DISABLED, DIM, LINE),
            Status::Focused { .. } => (PAPER, INK, TEAL),
            Status::Hovered => (PAPER, INK, MUTED),
            Status::Active => (PAPER, INK, FIELD_LINE),
        };
        Style {
            background: bg.get(t).into(),
            border: edge(outline.get(t), 10.).width(if matches!(status, Status::Focused { .. }) {
                2.
            } else {
                1.
            }),
            icon: MUTED.get(t),
            placeholder: MUTED.get(t),
            value: fg.get(t),
            selection: TEAL.get(t).scale_alpha(0.23),
        }
    })
}

fn checkbox<'a>(checked: bool) -> iced::widget::Checkbox<'a, Message> {
    use iced::widget::checkbox::{Status, Style};
    iced::widget::checkbox(checked).style(|t, status| {
        let (bg, outline, label) = match status {
            Status::Disabled { is_checked } => (if is_checked { DIM } else { DISABLED }, LINE, DIM),
            Status::Hovered { is_checked } => {
                (if is_checked { HOVER } else { HIGHLIGHT }, HOVER, INK)
            }
            Status::Active { is_checked: true } => (TEAL, TEAL, INK),
            Status::Active { is_checked: false } => (PAPER, FIELD_LINE, INK),
        };
        Style {
            background: bg.get(t).into(),
            border: edge(outline.get(t), 5.),
            icon_color: PAPER.get(t),
            text_color: Some(label.get(t)),
        }
    })
}

fn badge<'a>(s: impl text::IntoFragment<'a>, tone: Tone) -> View<'a> {
    container(text(s).size(12).font(MEDIUM).style(tone.text()))
        .padding([4, 9])
        .style(move |t| {
            surface(
                tone.get(t).scale_alpha(0.085),
                tone.get(t).scale_alpha(0.15),
                24.,
            )
        })
        .into()
}

fn action<'a>(s: impl text::IntoFragment<'a>, msg: Option<Message>, primary: bool) -> View<'a> {
    button(text(s).size(14).font(MEDIUM))
        .padding([10, 15])
        .on_press_maybe(msg)
        .style(move |t, status| {
            let (bg, fg, stroke) = match (primary, status) {
                (_, button::Status::Disabled) => (DISABLED, DIM, LINE),
                (true, button::Status::Active) => (TEAL, PAPER, TEAL),
                (true, _) => (HOVER, PAPER, HOVER),
                (false, button::Status::Active) => (PAPER, INK, LINE),
                (false, _) => (HIGHLIGHT, TEAL, TEAL),
            };
            button::Style {
                background: Some(bg.get(t).into()),
                text_color: fg.get(t),
                border: edge(stroke.get(t), 11.),
                shadow: if primary && matches!(status, button::Status::Hovered) {
                    elevation(t, true)
                } else {
                    iced::Shadow::default()
                },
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

// Cached pages remain usable during long operations. Disable controls
// that would request a second operation, but keep navigation and filters.
fn launch<'a>(app: &App, s: impl text::IntoFragment<'a>, job: Job, primary: bool) -> View<'a> {
    action(s, app.idle().then_some(Message::Request(job)), primary)
}

#[derive(Copy, Clone)]
enum Icon {
    Home,
    Monitor,
    #[cfg(not(feature = "store"))]
    Gauge,
    Storage,
    Programs,
    Startup,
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

fn icon<'a>(kind: Icon, tone: impl Into<Tone>, size: u16) -> View<'a> {
    let tone = tone.into();
    let path = match kind {
        Icon::Monitor => "M3 4h18v13H3z M8 21h8 M12 17v4 M6 13l4-5 4 4 4-5",
        Icon::Programs => "M3 4h18v16H3z M3 9h18 M7 6.5h.3 M10 6.5h.3 M8 9v11",
        Icon::Storage => {
            "M6 4h12l4 10v5a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1v-5z M2 14h20 M6 17h1 M10 17h1"
        }
        Icon::Pulse => "M2 12h5l3-8 4 16 3-8h5",
        #[cfg(not(feature = "store"))]
        Icon::Gauge => "M3 18a10 10 0 1 1 18 0H3z M12 14l5-5 M6 12H4 M12 7V5 M7 8 6 7 M18 12h2",
        Icon::Startup => "M12 2v10 M6.2 5.5a9 9 0 1 0 11.6 0",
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
        .style(move |t, _| svg::Style {
            color: Some(tone.get(t)),
        })
        .into()
}

const NAVIGATION: &[(Page, Icon)] = &[
    (Page::Home, Icon::Home),
    (Page::Diagnostics, Icon::Pulse),
    (Page::Devices, Icon::Chip),
    (Page::Monitor, Icon::Monitor),
    #[cfg(not(feature = "store"))]
    (Page::Benchmark, Icon::Gauge),
    (Page::Updates, Icon::Download),
    (Page::Programs, Icon::Programs),
    (Page::Protection, Icon::Shield),
    (Page::Startup, Icon::Startup),
    (Page::Profiles, Icon::Sliders),
    (Page::Storage, Icon::Storage),
    (Page::CACHE_PAGE, Icon::Tool),
    (Page::History, Icon::Clock),
];

fn destinations() -> impl Iterator<Item = Page> {
    NAVIGATION
        .iter()
        .map(|&(p, _)| p)
        .filter(|p| !crate::store::ENABLED || crate::store::page(*p))
}
pub(crate) fn nav_index(page: Page) -> usize {
    destinations().position(|p| p == page).unwrap_or_default()
}
pub(crate) fn nav_count() -> usize {
    destinations().count()
}
pub(crate) fn nav_page(index: usize) -> Option<Page> {
    destinations().nth(index)
}

fn sidebar(app: &App, compact: bool) -> View<'_> {
    let t = app.theme();
    let graphite = graphite(&t);
    let p = t.palette();
    let (base, foreground, bright, selected, selected_text, hover, weak) = if contrast_mode(&t) {
        (
            p.background,
            p.text,
            p.text,
            p.primary,
            p.success,
            p.background,
            p.text,
        )
    } else if graphite {
        (
            color!(0x211f1e),
            MUTED.get(&t),
            INK.get(&t),
            TEAL.get(&t),
            color!(0x252220),
            color!(0x474440),
            color!(0xc5beb5),
        )
    } else {
        (
            NAV,
            PALE,
            Color::WHITE,
            NAV_ACTIVE,
            MINT,
            NAV_HOVER,
            color!(0x96afc5),
        )
    };
    let accent = if graphite || contrast_mode(&t) {
        bright
    } else {
        MINT
    };
    let logo = svg(svg::Handle::from_memory(
        include_bytes!("../assets/sentinel.svg").as_slice(),
    ))
    .width(if compact { 32 } else { 38 })
    .height(if compact { 32 } else { 38 });
    let brand = row![logo, text("Sentinel").color(bright).size(23).font(BOLD)]
        .spacing(10)
        .align_y(Center);
    let mut list = column![].spacing(if compact { 1 } else { 3 });
    for &(page, symbol) in NAVIGATION {
        if crate::store::ENABLED && !crate::store::page(page) {
            continue;
        }
        if !compact {
            let group = match page {
                Page::Home => Some("SYSTÈME"),
                Page::Updates => Some("GESTION"),
                Page::Programs if crate::store::ENABLED => Some("GESTION"),
                Page::Profiles => Some("OUTILS"),
                Page::Storage if crate::store::ENABLED => Some("OUTILS"),
                _ => None,
            };
            if let Some(title) = group {
                list = list.push(
                    container(text(title).size(11).font(MEDIUM).color(weak)).padding([6, 12]),
                );
            }
        }
        let name = page.label();
        let active = app.page == page;
        let tint = if active { selected_text } else { foreground };
        let focused = app.workspace.focus == Some(nav_index(page));
        let mut link = row![
            icon(symbol, tint, 18),
            text(name)
                .font(if active { MEDIUM } else { BODY })
                .width(Fill)
                .size(15)
                .color(tint)
        ]
        .spacing(9)
        .align_y(Center);
        if (app.busy.is_some() && app.operation_page() == page)
            || (page == Page::Monitor && (app.monitor.recording() || app.monitor.background()))
            || (page == Page::Storage && app.storage.running())
            || (page == Page::Programs && app.programs.running())
        {
            link = link.push(icon(Icon::Clock, tint, 15));
        } else if page == Page::Updates {
            let system = app.automatic_keys().len();
            let count = system
                + app.applications.as_ref().map_or(0, |p| {
                    p.packages
                        .iter()
                        .filter(|a| p.selectable(a) && app.attempt(a).is_none())
                        .take(100usize.saturating_sub(system))
                        .count()
                });
            if count > 0 {
                let count = if count > 99 {
                    "99+".into()
                } else {
                    count.to_string()
                };
                link = link.push(
                    container(text(count).color(tint).size(12).font(BOLD))
                        .padding([1, 6])
                        .style(move |_| surface(tint.scale_alpha(0.12), Color::TRANSPARENT, 20.)),
                );
            }
        }
        let nav = button(link)
            .width(Fill)
            .padding([
                if compact { 3 } else { 6 } + u16::from(crate::store::ENABLED),
                12,
            ])
            .style(move |_, status| button::Style {
                background: Some(
                    if active {
                        selected
                    } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                        hover
                    } else {
                        base
                    }
                    .into(),
                ),
                border: edge(
                    if focused {
                        tint
                    } else if active {
                        tint.scale_alpha(0.18)
                    } else {
                        Color::TRANSPARENT
                    },
                    12.,
                )
                .width(if focused { 2. } else { 1. }),
                ..Default::default()
            })
            .on_press_maybe(app.confirmation.is_none().then_some(Message::Go(page)));
        list = list.push(nav);
    }
    let rights: View<'_> = if crate::store::ENABLED {
        column![
            text("Diagnostic local").size(14).font(MEDIUM).color(accent),
            text("Lecture seule").size(13).color(foreground),
        ]
        .spacing(4)
        .into()
    } else if let Some(same) = app.admin {
        row![
            icon(Icon::Shield, accent, 16),
            text(if same {
                "Droits actifs"
            } else {
                "Droits Windows"
            })
            .color(foreground)
            .size(13)
        ]
        .spacing(8)
        .align_y(Center)
        .into()
    } else {
        action(
            "Activer les droits",
            (app.idle() && app.confirmation.is_none()).then_some(Message::Request(Job::Connect)),
            false,
        )
    };
    let selector = iced::widget::pick_list(
        crate::appearance::Appearance::ALL,
        Some(app.appearance),
        Message::Appearance,
    )
    .text_size(13)
    .width(Fill)
    .padding([6, 9])
    .style(move |_, status| iced::widget::pick_list::Style {
        background: hover.into(),
        text_color: bright,
        handle_color: foreground,
        placeholder_color: foreground,
        border: edge(
            match status {
                iced::widget::pick_list::Status::Active => foreground.scale_alpha(0.8),
                _ => accent,
            },
            9.,
        ),
    });
    let footer = column![
        row![text("Thème").size(13).color(foreground), selector]
            .spacing(8)
            .align_y(Center),
        (app.effects.contrast.is_some() || (graphite && !app.effects.transparency)).then(|| text(
            if app.effects.contrast.is_some() {
                "Contraste Windows"
            } else {
                "Effets réduits"
            }
        )
        .size(12)
        .color(foreground)),
        app.appearance_unsaved
            .then(|| text("Pour cette session").size(12).color(foreground)),
        rights,
        text(concat!("v", env!("CARGO_PKG_VERSION")))
            .size(12)
            .color(weak)
    ]
    .spacing(if compact { 5 } else { 9 });
    container(
        column![
            container(brand).padding([6, 10]),
            scrollable(list).id("navigation").height(Fill).width(Fill),
            container(footer).padding([6, 9]).width(Fill)
        ]
        .spacing(if compact { 6 } else { 11 }),
    )
    .height(Fill)
    .width(220)
    .padding([if compact { 10 } else { 17 }, 13])
    .style(move |_| container::Style::default().background(base))
    .into()
}

fn heading<'a>(title: &'a str, subtitle: &'a str) -> View<'a> {
    column![
        text(title).font(BOLD).size(29).style(INK.text()),
        note(subtitle)
    ]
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
            FollowUp::Startup => ("Gérer le démarrage", Message::Go(Page::Startup)),
        };
        if !crate::store::ENABLED || crate::store::permits(&msg) {
            details = details.push(
                button(text(name).size(13).font(MEDIUM).style(TEAL.text()))
                    .padding([4, 0])
                    .style(button::text)
                    .on_press(msg),
            );
        }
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

fn meter(value: f32, tone: Tone) -> View<'static> {
    iced::widget::progress_bar(0.0..=100.0, value)
        .girth(5)
        .style(move |t| iced::widget::progress_bar::Style {
            background: LINE.get(t).into(),
            bar: tone.get(t).into(),
            border: Border::default().rounded(4),
        })
        .into()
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
            text(name).size(13).style(MUTED.text()),
            text(crate::health::display(score))
                .size(17)
                .font(MEDIUM)
                .style(tone.text()),
            score
                .filter(|n| *n <= 100)
                .map(|n| meter(f32::from(n), tone))
        ]
        .width(Fill)
        .spacing(7)
    };
    let mut scores = row![metric("Global", health.total())].spacing(15);
    for (area, name, _) in crate::health::AREAS {
        scores = scores.push(metric(name, health.score(area)));
    }
    column![container(scores).padding(12).width(Fill).style(|t|surface(BG.get(t),LINE.get(t),9.)),
        note("Indices indicatifs sur les contrôles du bilan. Ils ne remplacent pas une analyse antivirus.")].spacing(9).into()
}

fn new_version(release: &crate::release::Release) -> View<'_> {
    let version = format!("Sentinel {} est disponible", release.version);
    let info = format!(
        "Version installée : {}   ·   Téléchargement : {}",
        env!("CARGO_PKG_VERSION"),
        bytes(release.bytes)
    );
    let heading = row![
        container(icon(Icon::Download, TEAL, 24))
            .padding(10)
            .style(|t| surface(
                ACCENT_LINE.get(t).scale_alpha(0.35),
                Color::TRANSPARENT,
                12.
            )),
        column![
            text(version).size(20).font(BOLD).style(INK.text()),
            note(info)
        ]
        .width(Fill)
        .spacing(4)
    ]
    .align_y(Center)
    .spacing(12);
    container(column![
        heading,
        note("Sentinel vérifiera le Setup, se fermera puis se rouvrira après l’installation. Windows peut demander votre autorisation."),
        note("« Plus tard » masque ce rappel pendant 24 h. La version reste accessible dans Mises à jour."),
        row![go("Mettre à jour maintenant", Message::UpdateSentinel(release.clone())),
            light("Plus tard",Message::RemindLater)].spacing(10)
    ].spacing(13)).width(Fill).padding(18)
        .style(|t| surface(HIGHLIGHT.get(t),ACCENT_LINE.get(t),14.)).into()
}

pub fn view(app: &App) -> View<'_> {
    let mut body = column![].spacing(16).width(Fill);
    if app.resume_profile && app.idle() && app.confirmation.is_none() && !crate::store::ENABLED {
        body = body.push(card(column![
            label("Session de jeu à vérifier"),
            note("Vérifiez la sauvegarde dans Profils. Aucun réglage n’est restauré sans votre confirmation au redémarrage."),
            light("Vérifier dans Profils", Message::Go(Page::Profiles))
        ].spacing(8)));
    }
    if app.monitor.recording() && app.page != Page::Monitor {
        body = body.push(card(monitor::trial_progress(&app.monitor)));
    }
    if let Some(release) = app.startup_offer() {
        body = body.push(new_version(release));
    }
    #[cfg(not(feature = "store"))]
    if let Some(alert) = watch::alert(app) {
        body = body.push(alert);
    }
    if let Some(item) = &app.notice {
        let link = app
            .completed_page
            .filter(|_| app.confirmation.is_none())
            .map(|page| light("Voir le résultat", Message::Go(page)));
        body = body.push(card(
            row![container(finding(item)).width(Fill), link]
                .align_y(Center)
                .spacing(10),
        ));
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
    if app.review_on_open && app.page == Page::Home && app.idle() && app.confirmation.is_none() {
        body = body.push(card(column![
            label("Après le redémarrage"),
            note("Une installation précédente demandait un redémarrage. Vérifiez les mises à jour restantes quand vous le souhaitez."),
            row![go("Vérifier maintenant", Message::ReviewUpdates),light("Ignorer pour cette session",Message::DismissReview)].spacing(9)
        ].spacing(10)));
    }
    if let Some(job) = &app.confirmation {
        body = body.push(confirm(app, job));
    } else if let Some(job) = &app.busy
        && app.page == app.operation_page()
        && job != &Job::Connect
    {
        let mut progress = column![
            row![icon(Icon::Clock, TEAL, 29), label(app.elapsed()), space::horizontal(), light("Réduire", Message::Minimize)]
                .spacing(11)
                .align_y(Center),
            label(&*app.step),
            note(
                "Vous pouvez réduire Sentinel ou consulter les autres pages. L’opération continue en arrière-plan."
            ),
        ]
        .spacing(16);
        if let Job::Play(req) = job {
            progress = progress.push(label(format!("{} · {}", req.plan.profile.name(), req.game)))
                .push(action("Terminer et restaurer", (!req.stop.requested()).then_some(Message::StopGame), true))
                .push(note("La fermeture de ce processus ou de Sentinel déclenche la restauration. Le jeu reste ouvert si vous arrêtez la session ici."));
        }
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
        if let Some(job) = &app.busy {
            body = body.push(card(
                row![
                    column![
                        label(format!("{}  ·  {}", job.title(), app.elapsed())),
                        note(&*app.step)
                    ]
                    .spacing(4)
                    .width(Fill),
                    (job != &Job::Connect)
                        .then(|| light("Voir le suivi", Message::Go(app.operation_page()))),
                    light("Réduire", Message::Minimize)
                ]
                .align_y(Center)
                .spacing(10),
            ));
        }
        if app.page != Page::Programs && app.programs.running() {
            body = body.push(programs::progress(app));
        }
        if app.page != Page::Storage && app.storage.running() {
            body = body.push(storage::progress(app));
        }
        let page = match app.page {
            Page::Home => home::view(app),
            Page::Devices => devices(app),
            Page::Monitor => monitor::view(&app.monitor),
            #[cfg(not(feature = "store"))]
            Page::Benchmark => benchmark::view(app),
            Page::Updates => updates(app),
            Page::Protection => protection(app),
            Page::Startup => startup::view(app),
            Page::Storage => storage::view(app),
            Page::Programs => programs::view(app),
            Page::Diagnostics => diagnostics(app),
            Page::Profiles => profiles(app),
            Page::Caches => caches::diagnostic(app),
            Page::Maintenance => maintenance(app),
            Page::History => history(app),
        };
        body = body.push(page);
    }
    let body = container(body)
        .padding(iced::Padding {
            top: 20. + app.workspace.offset(),
            right: 24.,
            bottom: 24.,
            left: 24.,
        })
        .max_width(1160);
    container(row![
        iced::widget::responsive(move |space| sidebar(app, space.height < 750.)).width(220),
        scrollable(container(body).center_x(Fill))
            .id("page")
            .height(Fill)
            .width(Fill)
    ])
    .style(|t| {
        if glass(t) {
            container::Style::default().background(
                iced::gradient::Linear::new(2.48)
                    .add_stop(0., color!(0x474440))
                    .add_stop(0.58, BG.get(t))
                    .add_stop(1., color!(0x2e2b29)),
            )
        } else {
            container::Style::default().background(BG.get(t))
        }
    })
    .into()
}

fn devices(app: &App) -> View<'_> {
    let mut body = column![
        heading(
            "Matériel et pilotes",
            "Versions, fournisseurs et état des périphériques détectés par Windows."
        ),
        row![
            launch(app, "Actualiser", Job::Inventory, true),
            (!crate::store::ENABLED).then(|| light("Mises à jour", Message::Go(Page::Updates))),
            (!crate::store::ENABLED).then(|| light(
                "Gestionnaire de périphériques",
                Message::Open(Destination::DeviceManager)
            ))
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
    let devices = app.devices.as_deref().unwrap_or_default();
    let n = offers.iter().filter(|o| o.driver.is_some()).count();
    let apps = app.applications.as_ref().map_or(0, |p| p.packages.len());
    let automatic = app.automatic_keys();
    let count = app.selected.len() + app.selected_apps.len();
    let ready = app.idle() && !app.restart && (!automatic.is_empty() || app.can_upgrade_apps());
    let mut body = column![
        row![
            text("Mises à jour").size(28).font(BOLD),
            space::horizontal(),
            launch(app, "Actualiser", Job::Search, false),
            action(
                "Tout mettre à jour",
                ready.then_some(Message::UpdateAll),
                true
            )
        ]
        .align_y(Center)
        .spacing(10)
    ]
    .spacing(13);
    if let Some(release) = &app.release {
        if app.startup_offer().is_none() {
            body = body.push(card(
                row![
                    column![
                        label(format!("Sentinel {} disponible", release.version)),
                        note(format!("Setup Windows x64 · {}", bytes(release.bytes)))
                    ]
                    .spacing(5)
                    .width(Fill),
                    launch(
                        app,
                        "Télécharger",
                        Job::FetchRelease(release.clone()),
                        false
                    ),
                    launch(
                        app,
                        "Mettre à jour Sentinel",
                        Job::InstallRelease(release.clone()),
                        true
                    )
                ]
                .align_y(Center)
                .spacing(10),
            ));
        }
    } else {
        body = body.push(
            row![
                note(concat!("Sentinel · v", env!("CARGO_PKG_VERSION"))),
                space::horizontal(),
                launch(
                    app,
                    "Vérifier la version de Sentinel",
                    Job::CheckRelease,
                    false
                )
            ]
            .spacing(8)
            .align_y(Center),
        );
    }
    if let Some(entry) = app.last.get(&Page::Updates) {
        if entry.task != Job::Search.title() {
            body = body.push(container(scrollable(report(entry))).max_height(190));
            if entry
                .details
                .iter()
                .any(|f| f.title == "Setup vérifié" && f.level == Level::Ok)
            {
                body = body.push(light(
                    "Ouvrir Téléchargements",
                    Message::Open(Destination::Downloads),
                ));
            }
        } else {
            let stamp = crate::dates::timestamp(entry.when);
            let status = if app.release.is_some() {
                String::new()
            } else if entry.details.iter().any(|f| f.title == "Sentinel") {
                format!("  ·  Sentinel {} à jour", env!("CARGO_PKG_VERSION"))
            } else {
                "  ·  Version de Sentinel non vérifiée".into()
            };
            body = body.push(note(format!("Dernière recherche : {stamp}{status}")));
            for item in entry.details.iter().filter(|f| {
                f.level >= Level::Warning
                    && f.title != "Périphériques"
                    && (f.title != "Applications · WinGet" || app.applications.is_none())
            }) {
                body = body.push(finding(item));
            }
        }
    }
    if !app.catalog_status.is_empty() {
        body = body.push(note(format!(
            "{} · synchronisation toutes les 6 h",
            app.catalog_status
        )));
    }
    if app.offers.is_none() && app.applications.is_none() && app.software.is_empty() {
        if app.restart {
            return body.push(card(column![
                label("Redémarrage nécessaire pour continuer"),
                note("Enregistrez votre travail, redémarrez Windows puis rouvrez Sentinel. Sur la vue d’ensemble, choisissez « Vérifier maintenant » pour relire le catalogue."),
            ].spacing(10))).into();
        }
        return body.push(card(column![
            label("Pilotes, système et applications"),
            note("Actualisez le catalogue pour comparer les versions et préparer une installation."),
            light("Voir mon matériel",Message::Go(Page::Devices))
        ].spacing(12))).into();
    }
    let tab = |title: &str, number: usize, cat| {
        action(
            format!("{title}  ·  {number}"),
            Some(Message::Category(cat)),
            app.category == cat,
        )
    };
    body = body.push(
        row![
            tab("Pilotes", n, Category::Drivers),
            tab("Windows", offers.len() - n, Category::Windows),
            tab("Applications", apps, Category::Apps)
        ]
        .spacing(8),
    );
    let is_apps = app.category == Category::Apps;
    let drivers = app.category == Category::Drivers;
    if is_apps {
        body = body.push(
            row![
                action(
                    format!("Mises à jour · {apps}"),
                    Some(Message::ShowSoftware(false)),
                    !app.show_software
                ),
                action(
                    format!("Inventaire Windows · {}", app.software.len()),
                    Some(Message::ShowSoftware(true)),
                    app.show_software
                )
            ]
            .spacing(8),
        );
        if app.show_software {
            body = body.push(text_input("Rechercher un logiciel, un éditeur ou une version",&app.update_query)
                .padding(10).size(14).on_input(Message::SearchUpdates))
                .push(note("Logiciels de bureau déclarés dans Windows, y compris ceux sans offre connue. Cette liste ne permet pas de conclure qu’ils sont à jour."))
                .push(light("Ouvrir l’inventaire complet",Message::Go(Page::Programs)));
            let mut rows = column![].spacing(12);
            let mut found = 0;
            for item in app.software.iter().filter(|s| s.matches(&app.update_query)) {
                rows = rows.push(
                    row![
                        column![label(&*item.name), note(&*item.publisher)]
                            .width(Length::FillPortion(3))
                            .spacing(3),
                        container(note(if item.version.is_empty() {
                            "Version inconnue"
                        } else {
                            &item.version
                        }))
                        .width(Length::FillPortion(2))
                    ]
                    .spacing(12)
                    .align_y(Center),
                );
                found += 1;
            }
            return body
                .push(label(format!("{found} résultat(s)")))
                .push(container(scrollable(card(rows))).max_height(500))
                .into();
        }
    }
    let selected = app
        .selection()
        .iter()
        .filter(|o| o.driver.is_some())
        .count();
    let mut tools = row![
        text_input("Filtrer par nom ou version", &app.update_query)
            .on_input(Message::SearchUpdates)
            .padding(10)
            .size(14),
        light(
            if app.update_query.trim().is_empty() {
                "Tout sélectionner"
            } else {
                "Sélectionner le filtre"
            },
            Message::SelectAll
        )
    ]
    .spacing(8)
    .align_y(Center);
    if !is_apps {
        tools = tools.push(light("Recommandés", Message::SelectRecommended));
    } else {
        tools = tools.push(action(
            "Applis disponibles",
            (app.idle() && !app.restart && app.can_upgrade_apps()).then_some(Message::AppsOnly),
            false,
        ));
    }
    body = body.push(tools).push(
        container(
            row![
                column![
                    label(format!("Sélection · {count}")),
                    note(format!(
                        "Pilotes : {selected}  ·  Windows : {}  ·  Applis : {}",
                        app.selected.len() - selected,
                        app.selected_apps.len()
                    ))
                ]
                .width(Fill)
                .spacing(4),
                action("Effacer", (count > 0).then_some(Message::Clear), false),
                action(
                    "Installer la sélection",
                    (app.idle() && count > 0 && !app.restart).then_some(Message::InstallSelected),
                    true
                )
            ]
            .spacing(9)
            .align_y(Center),
        )
        .padding([11, 14])
        .style(|t| surface(HIGHLIGHT.get(t), ACCENT_LINE.get(t), 11.)),
    );

    if is_apps {
        let Some(preview) = &app.applications else {
            return body
                .push(note(
                    "WinGet indisponible sur ce compte. Les autres sources restent accessibles.",
                ))
                .into();
        };
        let filtered: Vec<_> = preview
            .packages
            .iter()
            .filter(|p| app.matches_package(p))
            .collect();
        if preview.status.level >= Level::Warning || apps == 0 {
            body = body.push(finding(&preview.status));
        }
        for info in &preview.notes {
            body = body.push(note(info));
        }
        if preview.store_pending {
            body = body.push(note("Le Microsoft Store attend votre accord. Utilisez « Applis disponibles » pour inclure cette source dans le lot."));
        }
        let held = app.held_count();
        if held > 0 {
            body = body.push(card(column![
                label(format!("{held} offre(s) déjà tentée(s) · en pause")),
                note("Les lots et « Tout sélectionner » ignorent ces mêmes versions pendant 24 h au maximum. Pour réessayer après correction, cochez l’application puis choisissez « Installer la sélection ».")
            ].spacing(5)));
        }
        if filtered.is_empty() && apps > 0 {
            return body
                .push(note(
                    "Aucun résultat pour ce filtre. Les cases cochées sont conservées.",
                ))
                .into();
        }
        let mut table = column![
            row![
                container(note(format!(
                    "Applications : {} · WinGet {}",
                    filtered.len(),
                    preview.version
                )))
                .width(Length::FillPortion(5)),
                container(note("Actuelle")).width(Length::FillPortion(2)),
                container(note("Disponible")).width(Length::FillPortion(2))
            ]
            .spacing(10)
        ]
        .spacing(12);
        for p in filtered {
            let key = p.key();
            let checked = app.selected_apps.contains(&key);
            let available = preview.selectable(p);
            let toggle = checkbox(checked).size(19).on_toggle_maybe(
                available.then_some(move |on| Message::SelectPackage(key.clone(), on)),
            );
            let sub = if available {
                format!("{}  ·  {}", p.id, p.provider())
            } else {
                format!("{}  ·  identité à vérifier", p.id)
            };
            table = table.push(
                row![
                    row![
                        toggle,
                        column![
                            label(p.name.as_str()),
                            text(sub)
                                .size(12)
                                .style(if available { MUTED } else { WARM }.text())
                        ]
                        .spacing(3)
                        .width(Fill)
                    ]
                    .align_y(Center)
                    .spacing(10)
                    .width(Length::FillPortion(5)),
                    container(note(p.current.as_str())).width(Length::FillPortion(2)),
                    text(&p.available)
                        .size(14)
                        .font(MEDIUM)
                        .style(TEAL.text())
                        .width(Length::FillPortion(2))
                ]
                .spacing(10)
                .align_y(Center),
            );
            if let Some(attempt) = app.attempt(p) {
                let code = attempt
                    .code
                    .map_or_else(String::new, |n| format!(" · 0x{n:08X}"));
                table = table.push(
                    text(format!(
                        "En pause{}{code}  ·  {}",
                        attempt.until.map_or_else(String::new, |date| format!(
                            " jusqu’au {}",
                            crate::dates::timestamp(date)
                        )),
                        p.explain(attempt)
                    ))
                    .size(13)
                    .style(WARM.text()),
                );
            }
        }
        if apps > 0 {
            body = body.push(container(scrollable(card(table))).max_height(500));
        }
        return body
            .push(note(
                "Une offre ambiguë, une langue inconnue ou une signature non vérifiée peuvent empêcher une installation directe.",
            ))
            .into();
    }
    let reasons = crate::catalog::exclusions(offers, devices);
    let mut groups = std::collections::BTreeMap::new();
    for (o, reason) in offers
        .iter()
        .zip(reasons)
        .filter(|(o, _)| o.driver.is_some() == drivers && app.matches_offer(o))
    {
        let name = o
            .driver
            .as_ref()
            .map_or("Système Windows", |d| crate::drivers::group(&d.class));
        groups
            .entry(name)
            .or_insert_with(Vec::new)
            .push((o, reason));
    }
    if drivers {
        let supplemental = offers.iter().filter(|o| o.supplement.is_some()).count();
        body=body.push(note(format!("{} périphériques inventoriés · {} offres Windows Update · {supplemental} complémentaires",devices.len(),n-supplemental)));
    }
    if groups.is_empty() {
        body = body.push(note(if app.update_query.trim().is_empty() {
            "Aucune offre détectée dans cette catégorie. Tous les fabricants ne sont pas couverts."
        } else {
            "Aucun résultat pour ce filtre."
        }));
    }

    let mut list = column![].spacing(10);
    for (name, items) in groups {
        let mut group = column![].spacing(13);
        if drivers {
            let eligible: Vec<_> = items.iter().filter(|(_, r)| r.is_none()).collect();
            let checked = !eligible.is_empty()
                && eligible
                    .iter()
                    .all(|(o, _)| app.selected.contains(&o.key()));
            let toggle = checkbox(checked).size(18).on_toggle_maybe(
                (!eligible.is_empty()).then_some(move |on| Message::SelectGroup(name, on)),
            );
            group = group.push(
                row![
                    toggle,
                    label(format!("{name}  ·  {}", items.len())),
                    space::horizontal(),
                    note(format!("Admissibles : {}", eligible.len()))
                ]
                .align_y(Center)
                .spacing(11),
            );
        }
        for (offer, reason) in items {
            let key = offer.key();
            let checked = app.selected.contains(&key);
            let toggle = checkbox(checked).size(19).on_toggle_maybe(
                offer
                    .blocked()
                    .is_none()
                    .then_some(move |on| Message::Select(key.clone(), on)),
            );
            let local = offer.related(devices).next();
            let mut details = column![label(&*offer.title)].spacing(6).width(Fill);
            if let Some(d) = &offer.driver {
                let current = local
                    .map(|v| v.version.as_str())
                    .filter(|v| !v.is_empty())
                    .unwrap_or("non associée");
                let target = offer.target_version().unwrap_or("non précisée");
                details = details.push(
                    row![
                        note(format!("Installée : {current}")),
                        icon(Icon::Arrow, MUTED, 14),
                        text(target).size(14).style(TEAL.text()).font(MEDIUM),
                        note(&*d.date)
                    ]
                    .spacing(8)
                    .align_y(Center),
                );
            }
            let (status, tone) = if reason.is_some() {
                ("Hors lot", WARM)
            } else if offer.optional {
                if app.options.optional {
                    ("Facultative incluse", TEAL)
                } else {
                    ("Hors lot · profil", MUTED)
                }
            } else {
                ("Recommandée", TEAL)
            };
            let mut line = row![badge(offer.source(), BLUE), badge(status, tone)].spacing(7);
            if let Some(record) = &offer.supplement {
                line = line.push(note(bytes(record.bytes)));
            } else if offer.interactive {
                line = line.push(note("Essai silencieux"));
            }
            details = details.push(line.align_y(Center));
            if let Some(reason) = reason {
                details = details.push(text(reason).size(13).style(WARM.text()));
            }
            group = group.push(row![toggle, details].align_y(Center).spacing(12));
        }
        list = list.push(card(group));
    }
    body.push(container(scrollable(list)).max_height(500))
        .into()
}
fn protection(app: &App) -> View<'_> {
    if crate::store::ENABLED {
        return column![
            heading("Sécurité", "Consultez les informations de protection disponibles pour votre compte."),
            row![launch(app, "Vérifier la protection", Job::Protection, true),
                light("Sécurité Windows", Message::Open(Destination::Defender))].spacing(10),
            note("Ce bilan ne recherche pas de virus. Pour lancer une analyse, ouvrez Sécurité Windows."),
            app.last.get(&Page::Protection).map(report),
        ].spacing(15).into();
    }
    let mut body = column![
        heading(
            "Sécurité",
            "Vérifiez les protections Windows et lancez une analyse antivirus à la demande."
        ),
        row![
            launch(app, "Vérifier la protection", Job::Protection, true),
            launch(
                app,
                "Audit avancé",
                Job::Admin(AdminTask::SecurityAudit),
                false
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
                launch(
                    app,
                    match kind {
                        Scan::Quick => "Lancer l’analyse rapide",
                        Scan::Full => "Lancer l’analyse complète",
                    },
                    Job::Admin(AdminTask::Antivirus(kind)),
                    true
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
                    "Actualise les signatures et examine les zones exposées. Defender peut isoler les menaces.",
                    Scan::Quick
                ),
                scan(
                    "Analyse complète",
                    "Microsoft Defender examine les disques fixes. L’analyse peut durer plusieurs heures et continue si vous réduisez Sentinel.",
                    Scan::Full
                )
            ]
            .spacing(13),
        )
        .push(launch(app,"Actualiser les signatures",Job::Admin(AdminTask::Signatures),false));
    if let Some(entry) = app.last.get(&Page::Protection)
        && entry.status != Level::Critical
    {
        body = body.push(report(entry));
    }
    body.push(note("Un bilan de protection ne remplace pas une analyse. Aucune analyse ne garantit l’absence de logiciels malveillants.")).into()
}

fn profiles(app: &App) -> View<'_> {
    #[cfg(not(feature = "store"))]
    if app.in_backups() {
        return restore::view(app);
    }
    let mut body = column![
        heading(
            "Profils d’optimisation",
            "Les réglages s’appliquent à votre compte. Une sauvegarde conserve votre état initial."
        ),
        row![
            launch(app, "Actualiser les profils", Job::ReadProfiles, false),
            (app.selected_profile().game() && app.environment.is_some()).then(|| {
                action(
                    if app.session_mode {
                        "Revenir au profil permanent"
                    } else {
                        "Pour une seule partie"
                    },
                    app.idle().then_some(Message::ToggleSession),
                    app.session_mode,
                )
            })
        ]
        .spacing(10),
    ]
    .spacing(14);
    #[cfg(not(feature = "store"))]
    {
        body = body.push(
            row![
                action(
                    "Centre de restauration",
                    app.idle().then_some(Message::Backups),
                    false
                ),
                action(
                    if app.watch.expanded {
                        "Replier les réglages"
                    } else {
                        "Veille et alertes"
                    },
                    app.idle()
                        .then_some(Message::Watch(crate::watch::Event::TogglePanel)),
                    app.watch.expanded,
                ),
            ]
            .spacing(10),
        );
        if app.watch.expanded {
            body = body.push(watch::settings(app));
        } else if app.watch.unsaved || app.watch.reminder_unsaved {
            body = body.push(note(
                "Veille et alertes : une préférence n’a pas été enregistrée.",
            ));
        }
    }
    let readings = app.last.get(&Page::Profiles);
    let mut prefs = column![
        label("Options de maintenance"),
        note("Enregistrées pour ce compte. Elles s’appliquent aux prochains lots, indépendamment du profil de jeu."),
        checkbox(app.options.optional).label("Inclure les mises à jour facultatives compatibles").text_size(14).on_toggle_maybe(app.idle().then_some(Message::Optional)),
        checkbox(app.options.apps.unknown).label("Inclure les versions inconnues (réinstallation possible)").text_size(14).on_toggle_maybe(app.idle().then_some(Message::Unknown)),
        checkbox(app.options.apps.pinned).label("Inclure les applications épinglées sans blocage strict").text_size(14).on_toggle_maybe(app.idle().then_some(Message::Pinned)),
        checkbox(app.options.quick_scan).label("Inclure l’analyse rapide dans « Tout corriger »").text_size(14).on_toggle_maybe(app.idle().then_some(Message::QuickScan)),
    ].spacing(10);
    for change in &app.preferences {
        prefs = prefs.push(
            row![
                column![
                    note(change.setting.label()),
                    label(change.setting.describe(change.before.current))
                ]
                .spacing(3)
                .width(Fill),
                launch(app, change.title(), Job::Preference(*change), false)
            ]
            .spacing(10)
            .align_y(Center),
        );
    }
    let options = card(prefs);
    let Some(env) = &app.environment else {
        if let Some(entry) = readings {
            body = body.push(report(entry));
        }
        return body.push(options).into();
    };
    let selected = app.selected_profile();
    let tab = |p: Profile| action(p.name(), Some(Message::SetProfile(p)), selected == p);
    body = body
        .push(
            row![
                tab(Profile::Gaming),
                tab(Profile::Competitive),
                tab(Profile::Recording),
            ]
            .spacing(8),
        )
        .push(
            row![
                tab(Profile::Balanced),
                tab(Profile::Lightweight),
                tab(Profile::Battery),
                tab(Profile::Restore)
            ]
            .spacing(8),
        );
    if app.session_mode && selected.game() {
        body = body.push(session_card(app, env, selected));
        if let Some(entry) = readings {
            body = body.push(report(entry));
        }
        return body.push(options).into();
    }
    let mut content = column![
        label(if selected.game() {format!("{} · jusqu’à restauration", selected.name())}
            else {selected.name().into()}),
        note(if app.resume_profile && selected == Profile::Restore {
            "Récupérez les réglages de la session interrompue. Le plan d’alimentation actuel est conservé."
        } else {selected.description()})
    ].spacing(14);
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
                            .style(tone.text())
                            .width(Length::FillPortion(3))
                    ]
                    .spacing(12)
                    .align_y(Center),
                );
            }
            if plan.target != env.current || selected == Profile::Restore {
                content = content.push(launch(
                    app,
                    if selected == Profile::Restore {
                        "Restaurer les réglages"
                    } else {
                        "Appliquer ce profil"
                    },
                    Job::Apply(Box::new(plan)),
                    true,
                ));
            } else {
                content = content.push(badge("Déjà configuré", TEAL));
            }
        }
        Err(e) => content = content.push(note(e)),
    }
    body=body.push(card(content)).push(note("Les stratégies d’entreprise peuvent primer sur ces réglages. Les performances dépendent du jeu et du matériel."));
    body = body.push(options);
    if let Some(entry) = readings {
        body = body
            .push(label("Charge du PC et démarrage"))
            .push(report(entry));
    }
    body.into()
}

fn diagnostics(app: &App) -> View<'_> {
    if let Some(entry) = app.last.get(&Page::Diagnostics) {
        return diagnostic_results(app, entry);
    }
    let panel = |title: &'static str, desc: String, btn: &'static str, job| {
        container(card(
            column![label(title), note(desc), launch(app, btn, job, false)].spacing(10),
        ))
        .width(Fill)
    };
    let body = column![
        heading(
            "Diagnostics",
            "Examiner le PC, comprendre les alertes et choisir la suite."
        ),
        row![
            launch(
                app,
                "Diagnostic complet",
                Job::Admin(AdminTask::Diagnostics),
                true
            ),
            note("Lecture seule · aucune réparation. L’analyse antivirus reste séparée.")
        ]
        .spacing(14)
        .align_y(Center),
        row![
            panel(
                "Registre et sécurité",
                format!(
                    "{} réglages du PC et du compte. Préférences modifiables dans Profils.",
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
    .spacing(14);
    #[cfg(not(feature = "store"))]
    let body =
        body.push(
            row![
        panel(
            "Réseau local",
            "Liaisons actives, trafic et erreurs en une seconde. Aucun test sur Internet.".into(),
            "Mesurer les liaisons",
            Job::Network
        ),
        panel(
            "Prise en charge de Windows",
            "Édition, build, fin du support et indices sur les mises à jour étendues (ESU).".into(),
            "Vérifier le support",
            Job::Lifecycle
        ),
    ]
            .spacing(12),
        );
    body.into()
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
    let primary = action("Tout corriger", app.idle().then_some(Message::Repair), true);
    #[cfg(not(feature = "store"))]
    let primary = if entry.task == Job::Network.title() {
        launch(app, "Mesurer à nouveau", Job::Network, true)
    } else if entry.task == Job::Lifecycle.title() {
        action(
            "Voir les mises à jour",
            app.idle().then_some(Message::Go(Page::Updates)),
            true,
        )
    } else {
        primary
    };
    let actions = row![
        primary,
        action(
            "Nouveau diagnostic",
            app.idle().then_some(Message::DiagnosticsMenu),
            false
        )
    ]
    .spacing(10);
    let body = column![
        row![
            text(&*entry.task).font(BOLD).size(25).style(INK.text()),
            space::horizontal(),
            note(crate::dates::timestamp(entry.when))
        ]
        .align_y(Center),
        summary,
        actions,
    ]
    .spacing(13);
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
            action("Tout corriger", app.idle().then_some(Message::Repair), true)
        ]
        .align_y(Center)
    ]
    .spacing(14);
    if let Some(entry) = app.last.get(&Page::Maintenance) {
        body = body.push(report(entry));
    }
    let admin = |title: &'static str, task| launch(app, title, Job::Admin(task), false);
    let mut store=column![
        label("Composants Windows"),
        note("DISM vérifie si Windows recommande de retirer des composants remplacés. Aucune suppression pendant l’analyse."),
        admin("Analyser les composants",AdminTask::InspectStore)
    ].spacing(12);
    if let Some(preview) = app.store
        && !app.restart
    {
        store = store.push(note(preview.describe())).push(admin(
            "Nettoyer après vérification",
            AdminTask::CleanStore(preview),
        ));
    }
    body.push(caches::summary(app))
        .push(card(store))
        .push(card(column![
            label("Intégrité de Windows"),note("DISM vérifie les composants Windows. SFC contrôle les fichiers système protégés."),
            row![admin("Vérifier sans réparer",AdminTask::CheckSystem),admin("Réparer Windows",AdminTask::RepairSystem)].spacing(10)
        ].spacing(12)))
        .push(card(column![
            label("Stockage et démarrage"),note("Vérifiez le volume système avant de l’optimiser. L’analyse seule ne défragmente pas les disques."),
            row![admin("Analyser la fragmentation",AdminTask::DiskAnalysis),admin("Vérifier le volume",AdminTask::FileSystem)].spacing(10),
            row![admin("Optimiser le disque",AdminTask::OptimizeDisk),light("Gérer le démarrage",Message::Go(Page::Startup))].spacing(10)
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
        .align_y(Center),
        row![
            light("Confidentialité", Message::Open(Destination::Privacy)),
            light("Assistance", Message::Open(Destination::Support)),
            note("Liens externes · GitHub")
        ]
        .spacing(10)
        .align_y(Center)
    ]
    .spacing(14);
    if let Some(preview) = &app.support {
        return body.push(card(column![
            label("Aperçu du ZIP local"),
            note("Le ZIP contiendra uniquement ce texte dans diagnostic.txt. Aucun journal brut, nom de fichier ou chemin ne sera joint. Aucun envoi automatique."),
            container(text(preview.text()).style(INK.text()).size(15)).padding(12)
                .width(Fill).style(|t| surface(BG.get(t),LINE.get(t),9.)),
            row![light("Annuler",Message::CancelSupport),go("Enregistrer le ZIP",Message::SaveSupport)].spacing(10)
        ].spacing(12))).into();
    }
    if let Some(i) = app.detail
        && let Some(entry) = app.entries.get(i)
    {
        return body
            .push(
                row![
                    light("Retour à la liste", Message::Detail(None)),
                    light("Copier le rapport", Message::Copy(i)),
                    action(
                        "Préparer un ZIP",
                        app.idle().then_some(Message::PreviewSupport),
                        false
                    )
                ]
                .spacing(12),
            )
            .push(report(entry))
            .into();
    }
    #[cfg(not(feature = "store"))]
    {
        if app.timeline.open {
            return column![
                heading("Historique", "Consultez les observations de ce PC."),
                timeline::view(app)
            ]
            .spacing(14)
            .into();
        }
        body = body.push(go(
            "Chronologie locale",
            Message::Timeline(crate::timeline::Action::Toggle),
        ));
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

fn session_card<'a>(
    app: &'a App,
    env: &crate::profiles::Environment,
    selected: Profile,
) -> View<'a> {
    let mut body = column![
        label("Pour cette partie uniquement"),
        note("Lancez le jeu vous-même, puis choisissez sa fenêtre, pas le lanceur. Le profil temporaire agit sur le compte entier jusqu’à la fermeture du processus. Alimentation inchangée."),
    ].spacing(10);
    if app.restart {
        return card(body.push(note("Redémarrez avant d’ouvrir une session de jeu.")));
    }
    match env.session_plan(selected) {
        Ok(plan) => {
            body = body.push(launch(
                app,
                "Lister les fenêtres ouvertes",
                Job::GameWindows,
                false,
            ));
            if !app.games.is_empty() {
                body = body.push(
                    iced::widget::pick_list(
                        app.games.as_slice(),
                        app.selected_game.as_ref(),
                        Message::SelectGame,
                    )
                    .width(Fill)
                    .text_size(15)
                    .padding(8)
                    .placeholder("Choisir le jeu en cours"),
                );
            }
            if let Some(game) = app.selected_game.as_ref().filter(|g| app.games.contains(g)) {
                for change in plan.changes() {
                    body = body.push(note(change));
                }
                let request = crate::profiles::session::Request::new(game.clone(), plan);
                body = body.push(launch(
                    app,
                    "Préparer cette session",
                    Job::Play(Box::new(request)),
                    true,
                ));
            }
        }
        Err(msg) => body = body.push(note(msg)),
    }
    card(body)
}

fn confirm<'a>(app: &'a App, job: &'a Job) -> View<'a> {
    let body = column![heading(job.title(), "Confirmation")].spacing(12);
    let mut agreement = None;
    let mut details = column![].spacing(12);
    match job {
        #[cfg(not(feature = "store"))]
        Job::EditBenchmark(crate::benchmark::Select::Remove(id)) => {
            details=details.push(badge("Historique local",WARM))
                .push(label(format!("Mesure du {}",id.display())))
                .push(note("Cette mesure sera retirée de Sentinel et des comparaisons qui l’utilisent. Le bilan Windows et les autres mesures seront conservés."));
        }
        Job::ChangeStartup(change) => {
            details = details
                .push(badge("Mon compte · ouverture de session", BLUE))
                .push(label(&*change.name));
            if let Some(item) = app
                .startup_report
                .as_ref()
                .and_then(|r| r.items.iter().find(|i| i.change.as_ref() == Some(change)))
            {
                details = details.push(note(&*item.target)).push(note(
                    item.publisher.as_deref().unwrap_or("Éditeur non vérifié"),
                ));
            }
            details = details.push(note(if change.restore {
                "Sentinel rétablira l’état sauvegardé après avoir revérifié l’entrée. L’application pourra se lancer à votre prochaine connexion."
            } else {
                "Sentinel sauvegardera l’état d’origine avant de désactiver le lancement automatique. Cliquez sur « Restaurer » dans Démarrage pour l’annuler."
            })).push(note("La commande d’origine reste intacte. Aucune application n’est arrêtée, lancée ou désinstallée."));
        }
        Job::InstallRelease(release) => {
            details = details.push(label(release.file()))
                .push(note("Sentinel vérifie le Setup officiel de GitHub (taille et SHA-256), se ferme après autorisation puis se rouvre une fois l’installation réussie."))
                .push(note("Windows peut demander une autorisation distincte pour ce Setup et afficher « Éditeur inconnu ». Le PC ne redémarrera pas."));
        }
        Job::FetchRelease(release) => {
            details=details.push(label(release.file()))
                .push(note("Depuis la publication officielle GitHub. Sentinel vérifie la taille et l’empreinte SHA-256 puis enregistre le Setup dans Téléchargements. Fermez Sentinel avant de lancer le fichier."))
                .push(note("Ce contrôle ne remplace pas une signature Authenticode. Aucune exécution automatique."));
        }
        Job::Preference(change) => {
            let setting = change.setting;
            let (path, name) = setting.key();
            details = details.push(badge("Compte actuel uniquement", BLUE))
                .push(label(format!("{}  →  {}",setting.describe(change.before.current),setting.describe(change.after))))
                .push(note(format!("HKCU\\{path} · {name}")))
                .push(note(if change.before.backup.is_some() {
                    "La valeur d’origine sera rétablie. Si elle était absente, seule la valeur créée par Sentinel sera retirée."
                } else {
                    "L’état d’origine sera sauvegardé et vérifié avant l’écriture. Vous pourrez le rétablir dans Profils."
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
        Job::RepairAll { quick_scan } => {
            details = details.push(note(AdminTask::RepairAll { quick_scan:*quick_scan }.explanation()))
                .push(note(if *quick_scan { "Analyse rapide incluse. Defender peut mettre les menaces en quarantaine." } else { "Analyse rapide désactivée dans Profils." }))
                .push(note("Aucun changement des préférences du compte, des caches ou des stratégies de sécurité. Les mises à jour ont leur propre bouton."));
        }
        Job::UpdateSelected { keys, packages } => {
            if !keys.is_empty() {
                details = details.push(note(AdminTask::Install(Vec::new()).explanation()));
            }
            if !packages.is_empty() {
                let mut lines = column![].spacing(6);
                for p in packages {
                    lines = lines.push(note(format!(
                        "{} · {} · {} → {}",
                        p.name, p.id, p.current, p.available
                    )));
                }
                let count = if packages.len() == 1 {
                    "1 application sélectionnée".to_owned()
                } else {
                    format!("{} applications sélectionnées", packages.len())
                };
                details=details.push(label(count))
                .push(note("Seules les applications cochées seront mises à jour. Fermez les applications concernées."))
                .push(scrollable(lines).height((packages.len().min(5)*31) as f32));
                if packages.iter().any(|p| app.attempt(p).is_some()) {
                    details = details.push(note(
                        "La sélection comprend un nouvel essai explicite pour une offre en pause.",
                    ));
                }
            }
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
                    .push(note("Pilotes différés sans point de restauration. Un second passage peut installer les nouvelles mises à jour système sans licence supplémentaire."));
                if app.can_upgrade_apps() {
                    details = details.push(
                        checkbox(apps.is_some())
                            .label("Mettre aussi les applications à jour")
                            .text_size(15)
                            .on_toggle(Message::IncludeApps),
                    );
                }
            }
            if let Some(options) = apps {
                if app.held_count() > 0 {
                    details = details.push(note(
                        "Les offres déjà tentées à l’identique restent en pause.",
                    ));
                }
                details = details.push(label("Applications · WinGet et éditeurs"))
                    .push(note("Offres WinGet et Microsoft Store, y compris celles trouvées en cours de lot. Le Store peut recevoir le code pays de Windows. Fermez les logiciels concernés."))
                    .push(note(format!("Versions inconnues : {} · Épinglages non bloquants : {} · Options dans Profils.",if options.unknown {"incluses"} else {"exclues"}, if options.pinned {"inclus"} else {"exclus"})));
            }
        }
        Job::Play(req) => {
            details = details.push(badge("Profil temporaire · compte entier", WARM))
                .push(label(format!("{} · {}", req.plan.profile.name(), req.game)))
                .push(note("La sauvegarde précède les changements. Laissez Sentinel ouvert ou réduit. Le profil se termine quand ce processus se ferme, quand vous arrêtez la session ou à la fermeture de Sentinel. Aucun jeu lancé ni arrêté."))
                .push(note("En cas d’arrêt brutal, ouvrez Profils → Restaurer. Les autres opérations de maintenance attendront la fin de la session."));
            for change in req.plan.changes() {
                details = details.push(label(change));
            }
            if let Some(msg) = &req.plan.note {
                details = details.push(note(msg.as_str()));
            }
        }
        Job::Apply(plan) => {
            details = details.push(note(if plan.temporary {
                "Restaurer les réglages de la session interrompue sans changer le plan d’alimentation."
            } else {plan.profile.description()}));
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
                    "Au moins {} jours · {} fichier(s) · {}",
                    preview.age.days(),
                    preview.count(),
                    bytes(preview.size())
                )));
            for (i, stats) in preview.stats.iter().enumerate() {
                let totals = stats.totals(preview.age);
                if totals.count > 0 {
                    details = details.push(note(format!(
                        "{} · {}  ({})",
                        TARGETS[i].1,
                        bytes(totals.bytes),
                        totals.count
                    )));
                }
            }
            details=details.push(note("Les fichiers modifiés depuis l’estimation sont ignorés. Les autres seront supprimés sans passer par la corbeille."));
        }
        _ => (),
    }
    if matches!(
        job,
        Job::Admin(AdminTask::Install(_)) | Job::UpdateAll { .. } | Job::UpdateSelected { .. }
    ) {
        let mut displayed = std::collections::HashSet::new();
        let mut items = column![].spacing(8);
        for o in app.selection() {
            items = items.push(note(&*o.title));
            if o.older_than_installed(app.devices.as_deref().unwrap_or_default()) {
                items = items.push(badge("Pilote plus ancien que la version locale", WARM));
            }
            if let Some(license) = &o.license
                && displayed.insert(license)
            {
                details = match o.supplement.as_ref().map(|r| r.family.component().bundle) {
                    Some(crate::drivers::Bundle::IntelWifi) => details.push(light(
                        "Lire les conditions Intel · Wi-Fi",
                        Message::Open(Destination::IntelLicense),
                    )),
                    Some(crate::drivers::Bundle::Nvidia) => details.push(light(
                        "Lire la licence NVIDIA · GeForce",
                        Message::Open(Destination::NvidiaLicense),
                    )),
                    _ => details.push(scrollable(note(license.as_str())).height(145)),
                };
            }
        }
        let plans = match job {
            Job::UpdateAll { apps: Some(_), .. } => app
                .applications
                .iter()
                .flat_map(|v| {
                    v.packages
                        .iter()
                        .filter(|p| v.selectable(p) && app.attempt(p).is_none())
                })
                .collect::<Vec<_>>(),
            Job::UpdateSelected { packages, .. } => packages.iter().collect(),
            _ => vec![],
        };
        let mut vendors = column![].spacing(5);
        let mut count = 0;
        let mut camera = false;
        for p in plans {
            if let Some(route) = &p.route {
                count += 1;
                camera |= p.id.eq_ignore_ascii_case("e2eSoft.iVCam");
                let a = &route.app;
                vendors = vendors.push(note(format!(
                    "{} {} · {} · {} · {}",
                    p.id,
                    a.version,
                    p.provider(),
                    a.signer,
                    bytes(a.bytes)
                )));
            }
        }
        if count > 0 {
            details = details
                .push(label("Paquets proposés par les éditeurs"))
                .push(note(
                    "Téléchargement direct ou relais en cas d’échec de WinGet.",
                ))
                .push(container(scrollable(vendors)).max_height(90));
            if camera {
                details = details.push(note("iVCam peut aussi installer son pilote de caméra."));
            }
        }
        if !app.selection().is_empty() {
            details = details.push(container(scrollable(items)).max_height(105));
        }
        if app.needs_license() {
            let consent = if matches!(job, Job::UpdateAll { apps: Some(_), .. })
                || matches!(job,Job::UpdateSelected{packages,..} if !packages.is_empty())
            {
                "J’autorise les sources et paquets indiqués et j’accepte leurs conditions et les licences affichées."
            } else {
                "J’accepte les licences affichées pour cette sélection."
            };
            agreement = Some(consent);
        }
    }
    let accept = if app.needs_license() {
        go("Accepter et installer", Message::AcceptAndInstall)
    } else {
        go("Confirmer", Message::Confirm)
    };
    let mut body = body.push(container(scrollable(card(details))).max_height(280));
    if let Some(text) = agreement {
        body = body.push(label(text));
    }
    body.push(row![accept, light("Annuler", Message::Cancel)].spacing(11))
        .into()
}
