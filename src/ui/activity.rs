use super::*;
use crate::monitor::{
    Event,
    activity::{Action, Basis, Heat, Leader, Period, Row, SLOT, Sort, Tracker},
};
use iced::widget::column;

fn msg(event: Action) -> Message {
    Message::Monitor(Event::Activity(event))
}

fn when(utc: i64) -> String {
    let Ok(t) = time::OffsetDateTime::from_unix_timestamp(utc) else {
        return "—".into();
    };
    let local = t.to_offset(time::UtcOffset::local_offset_at(t).unwrap_or(time::UtcOffset::UTC));
    format!(
        "{:02}/{:02} · {:02}:{:02}",
        local.day(),
        u8::from(local.month()),
        local.hour(),
        local.minute()
    )
}
fn duration(ms: u64) -> String {
    let s = ms / 1000;
    match s {
        0..60 => format!("{s} s"),
        60..3600 => format!("{} min {:02} s", s / 60, s % 60),
        _ => format!("{} h {:02} min", s / 3600, s / 60 % 60),
    }
}
fn temp(value: Option<f64>) -> String {
    value.map_or_else(
        || "Indisponible".to_string(),
        |t| format!("{t:.1} °C").replace('.', ","),
    )
}
fn percent(value: Option<f64>) -> String {
    value.map_or_else(
        || "—".into(),
        |v| {
            if v > 0. && v < 0.05 {
                "< 0,1 %".into()
            } else {
                format!("{v:.1} %").replace('.', ",")
            }
        },
    )
}
fn size(value: Option<u64>) -> String {
    value.map_or_else(|| "—".into(), bytes)
}
fn heat<'a>(
    title: &'static str,
    reading: Option<f64>,
    history: Option<Heat>,
    values: &'a [[Option<f64>; 3]],
    series: usize,
    selected: Option<usize>,
) -> View<'a> {
    let value = history.map_or(reading, |h| h.mean());
    let tone = [TEAL, BLUE, WARM][series];
    let symbol = [Icon::Chip, Icon::Monitor, Icon::Storage][series];
    let mut tile = column![
        row![icon(symbol, tone, 18), note(title)]
            .spacing(7)
            .align_y(Center),
        text(temp(value))
            .size(if value.is_some() { 24 } else { 15 })
            .font(BOLD)
            .style(if value.is_some() { tone } else { MUTED }.text())
    ]
    .spacing(5);
    if let Some(h) = history {
        if h.count == 0 {
            return card(tile.push(note("Aucun relevé sur la période.")));
        }
        tile = tile.push(
            canvas::Canvas::new(TemperatureTrend { values, series })
                .width(Fill)
                .height(48),
        );
        tile = tile.push(note(format!(
            "Pic : {}\n{}",
            temp(Some(h.peak)),
            when(h.peak_at)
        )));
        let active = selected == Some(series);
        tile = tile.push(action(
            if active {
                "Pic sélectionné"
            } else {
                "Autour du pic"
            },
            Some(msg(Action::Peak((!active).then_some(series)))),
            active,
        ));
    }
    card(tile)
}

fn number(s: String, peak: Option<String>, width: f32, load: Option<(f64, Tone)>) -> View<'static> {
    let mut col = column![label(s)].spacing(4);
    if let Some((value, tone)) = load {
        col = col.push(meter(value as f32, tone));
    }
    if let Some(p) = peak {
        col = col.push(text(format!("Pic : {p}")).size(12).style(MUTED.text()));
    }
    col.width(width).into()
}

fn app_row(item: &Row<'_>, live: bool, rank: usize) -> View<'static> {
    let mut title = column![
        button(
            text(item.name.to_owned())
                .size(15)
                .font(MEDIUM)
                .wrapping(text::Wrapping::Glyph)
        )
        .padding([2, 0])
        .style(|theme, status| button::Style {
            text_color: TEAL.get(theme),
            background: matches!(status, button::Status::Hovered | button::Status::Pressed)
                .then(|| HIGHLIGHT.get(theme).into()),
            ..Default::default()
        })
        .on_press(msg(Action::Focus(item.name.to_owned())))
    ]
    .spacing(2);
    if !live {
        title = title.push(note(format!("Vu : {}", duration(item.seen_ms))));
    } else if item.instances > 1 {
        title = title.push(note(format!("{} processus", item.instances)));
    }
    let mut io = size(item.io);
    if live && item.io.is_some() {
        io.push_str("/s");
    }
    row![
        container(
            text(rank.to_string())
                .font(MEDIUM)
                .size(13)
                .style(TEAL.text())
        )
        .center_x(26)
        .center_y(26)
        .style(|t| surface(HIGHLIGHT.get(t), Color::TRANSPARENT, 8.)),
        title.width(Fill),
        number(
            percent(item.cpu),
            item.cpu_peak.map(|p| percent(Some(p))),
            85.,
            item.cpu.map(|v| (v, TEAL))
        ),
        number(
            percent(item.gpu),
            item.gpu_peak.map(|p| percent(Some(p))),
            85.,
            item.gpu.map(|v| (v, VIOLET))
        ),
        number(size(item.ram), item.ram_peak.map(bytes), 102., None),
        number(io, None, 99., None)
    ]
    .spacing(6)
    .align_y(Center)
    .into()
}

fn ranking(t: &Tracker, live: bool) -> View<'_> {
    let mut bar = row![label("Classer par")].spacing(6).align_y(Center);
    for (sort, name) in [
        (Sort::Cpu, "CPU"),
        (Sort::Gpu, "GPU"),
        (Sort::Ram, "RAM"),
        (Sort::Io, "Entrées/sorties"),
    ] {
        bar = bar.push(action(name, Some(msg(Action::Sort(sort))), sort == t.sort));
    }
    let mut filter = row![
        text_input("Rechercher une application…", &t.query)
            .on_input(|s| msg(Action::Query(s)))
            .size(15)
            .padding(9)
    ]
    .spacing(8)
    .align_y(Center);
    if !t.query.is_empty() {
        filter = filter.push(light("Réinitialiser", msg(Action::Query(String::new()))));
    }
    let mut rows = column![label("Applications les plus actives"), bar].spacing(10);
    if !live {
        rows = rows.push(
            row![
                label("Moyennes"),
                action(
                    "Sur la période",
                    Some(msg(Action::Basis(Basis::Period))),
                    t.basis == Basis::Period
                ),
                action(
                    "Pendant l’exécution",
                    Some(msg(Action::Basis(Basis::Present))),
                    t.basis == Basis::Present
                ),
            ]
            .spacing(6)
            .align_y(Center),
        );
        rows = rows.push(note(match t.basis {
            Basis::Period => "Impact moyen sur toute la durée observée, absences comprises. Les E/S restent cumulées.",
            Basis::Present => "Charge moyenne sur les seuls intervalles mesurés pour chaque application et chaque indicateur. Les E/S restent cumulées.",
        }));
    }
    rows = rows.push(filter);
    if t.exact {
        rows = rows.push(note("Nom exact sélectionné. Réinitialisez la recherche pour revenir à toutes les applications."));
    } else {
        rows = rows.push(note("Cliquez sur le nom d’une application pour l’isoler."));
    }
    let window = t.selected_window();
    if !live
        && let Some(maximum) = t
            .leaders
            .iter()
            .flatten()
            .max_by(|a, b| a.value.total_cmp(&b.value))
    {
        let title = match t.sort {
            Sort::Cpu => "CPU moyen",
            Sort::Gpu => "GPU moyen",
            Sort::Ram => "RAM moyenne",
            Sort::Io => "E/S cumulées",
        };
        let focus = window.map(|b| b.start);
        let graph = ActivityGraph {
            leaders: &t.leaders,
            sort: t.sort,
            focus,
            top: maximum.value,
        };
        let scope = if t.exact {
            "Par quart d’heure"
        } else {
            "En tête par quart d’heure"
        };
        rows=rows.push(row![label(format!("{scope} · {title}")),space::horizontal(),
            action("Voir le maximum",Some(msg(Action::Window(maximum.start))),focus==Some(maximum.start))]
            .align_y(Center))
            .push(canvas::Canvas::new(graph).width(Fill).height(78))
            .push(note(format!("Maximum : {} · {} · {}. Survolez puis cliquez sur une tranche pour voir son classement.",
                maximum.app,activity_value(t.sort,maximum.value),when(maximum.start))));
    }
    if let Some(b) = window {
        rows = rows.push(label(format!(
            "Applications du créneau · {} → {}",
            when(b.start), when(b.start + SLOT)
        )))
        .push(note(format!(
            "Temps observé : {} sur 15 min. Une présence dans ce créneau ne prouve pas l’origine du pic.",
            duration(b.elapsed_ms)
        )))
        .push(light("Toute la période", msg(Action::Peak(None))));
    }
    let list = t.rows();
    if list.is_empty() {
        let reason = if !t.query.trim().is_empty() {
            "Aucune application ne correspond à la recherche pour cette période."
        } else if window.is_some() {
            "Pas de mesure des applications dans ce créneau."
        } else if !live {
            "Aucune mesure sur cette période. Activez le suivi puis attendez deux relevés."
        } else if t.failed {
            "Lecture des applications impossible. Nouvelle tentative au prochain relevé."
        } else {
            "Relevé des applications du compte…"
        };
        return card(rows.push(note(reason)));
    }
    rows = rows.push(
        row![
            container(note("Application du compte")).width(Fill),
            container(note(if live { "CPU" } else { "CPU moy." })).width(85),
            container(note(if live { "GPU" } else { "GPU moy." })).width(85),
            container(note(if live { "RAM" } else { "RAM moy." })).width(102),
            container(note(if live { "E/S par s" } else { "E/S cumulées" })).width(99),
        ]
        .spacing(6),
    );
    let count = if t.show_all { 25 } else { 5 };
    if t.sort == Sort::Gpu && list.iter().all(|r| r.gpu.is_none()) {
        rows = rows.push(note("Aucun compteur GPU exploitable sur cette période. En direct, attendez deux relevés compatibles ou changez de tri."));
    }
    for (i, item) in list.iter().take(count).enumerate() {
        let line = container(app_row(item, live, i + 1)).padding([7, 0]);
        rows = rows.push(line);
    }
    if list.len() > 5 {
        rows = rows.push(light(
            if t.show_all {
                "Top 5".into()
            } else {
                format!("Top {}", list.len().min(25))
            },
            msg(Action::ShowAll),
        ));
    }
    if (live && t.live.limited) || (!live && window.unwrap_or(&t.summary).limited) {
        rows = rows.push(badge("Mesures partielles", WARM));
    }
    if live {
        rows = rows.push(note(
            "CPU et débits entre deux relevés. Un tiret indique une valeur inconnue.",
        ));
    } else {
        rows=rows.push(note("Pics sur un relevé. « Vu » estime la durée de présence, pas le temps passé devant l’application."));
    }
    card(rows.push(note("Processus du compte regroupés par nom. GPU : moteur le plus sollicité. RAM résidente, pages partagées possibles. Les E/S incluent fichiers, réseau et périphériques. Ce ne sont pas des watts.")))
}

pub(super) fn view(t: &Tracker) -> View<'_> {
    let mut bar = row![
        action(
            if t.expanded {
                "Retour aux courbes"
            } else {
                "Températures et applications"
            },
            Some(msg(Action::Toggle)),
            false
        ),
        space::horizontal()
    ]
    .align_y(Center);
    if t.enabled {
        bar = bar.push(badge("Suivi 7 j actif", TEAL));
    } else if t.saving {
        bar = bar.push(badge("Enregistrement…", BLUE));
    }
    if !t.expanded {
        return bar.into();
    }
    let mut body = column![bar].spacing(12);
    let mut buttons = row![].spacing(6);
    for p in Period::ALL {
        buttons = buttons.push(action(
            p.label(),
            Some(msg(Action::Period(p))),
            t.period == p,
        ));
    }
    let live = t.period == Period::Now;
    let mut controls = column![buttons].spacing(9);
    if let Some(err) = t.error {
        controls = controls.push(note(err));
    }
    if t.loading {
        controls = controls.push(note("Lecture des mesures locales…"));
    }
    if t.incomplete {
        controls = controls.push(note(
            "Des tranches horaires sont illisibles, manquantes ou datées dans le futur.",
        ));
    }
    if t.confirming {
        controls = controls
            .push(label(
                "Effacer définitivement les relevés locaux des sept derniers jours ?",
            ))
            .push(
                row![
                    light("Annuler", msg(Action::Cancel)),
                    go("Confirmer l’effacement", msg(Action::ConfirmClear))
                ]
                .spacing(8),
            );
    } else {
        let mut actions = row![].spacing(8).align_y(Center);
        if t.enabled {
            actions = actions.push(light("Arrêter le suivi", msg(Action::Stop)));
        } else {
            actions = actions.push(action(
                "Activer le suivi 7 j",
                (t.ready() && !t.saving).then(|| msg(Action::Start)),
                true,
            ));
            if t.has_data() {
                actions = actions.push(action(
                    "Effacer l’historique",
                    (t.ready() && !t.saving).then(|| msg(Action::AskClear)),
                    false,
                ));
            }
        }

        controls=controls.push(actions).push(note(if t.enabled{
            "Actif même fenêtre réduite, jusqu’à l’arrêt du suivi ou la fermeture de Sentinel. Données locales uniquement."
        }else{
            "Facultatif : conserver en local les noms des exécutables, températures et mesures pendant 7 jours, même fenêtre réduite. Arrêt à la fermeture de Sentinel."
        }));
    }
    let utc = time::OffsetDateTime::now_utc().unix_timestamp();
    let stale = live
        && t.last_sample
            .is_some_and(|s| utc < s || utc.abs_diff(s) > 45);
    let old_heat = live
        && t.last_heat
            .is_some_and(|s| utc < s || utc.abs_diff(s) > 120);
    if !live {
        controls = controls.push(note(format!(
            "Temps observé : {} · tranches de 15 min · sans extrapolation pendant la veille.",
            duration(t.summary.elapsed_ms)
        )));
    }
    body = body.push(card(controls));
    let heat_at = t.last_heat.map(when).unwrap_or_else(|| "en attente".into());
    let heat_title = if old_heat {
        format!("Relevé périmé · {heat_at} · en attente des sondes")
    } else if live {
        format!("Dernières températures · {heat_at}")
    } else {
        "Températures moyennes et pics".into()
    };
    let values = if old_heat {
        Default::default()
    } else {
        t.temperatures
    };
    let h = t.summary.heat;
    body = body.push(label(heat_title)).push(
        row![
            heat(
                "Processeur",
                values.cpu,
                (!live).then_some(h[0]),
                &t.trend,
                0,
                t.peak
            ),
            heat(
                "Carte graphique",
                values.gpu,
                (!live).then_some(h[1]),
                &t.trend,
                1,
                t.peak
            ),
            heat(
                "Disques",
                values.disk,
                (!live).then_some(h[2]),
                &t.trend,
                2,
                t.peak
            )
        ]
        .spacing(8),
    );
    body.push(note("Sonde la plus chaude par catégorie, une fois par minute. CPU : sonde compatible LibreHardwareMonitor ou OpenHardwareMonitor. GPU et disques : selon le pilote."))
    .push(if stale {
        card(note("Dernier classement périmé. En attente de nouvelles mesures des applications."))
    } else { ranking(t,live) }).into()
}

use iced::{
    Point, Rectangle, Renderer, Theme, mouse,
    widget::canvas::{self, Frame, Path, Stroke},
};

struct TemperatureTrend<'a> {
    values: &'a [[Option<f64>; 3]],
    series: usize,
}

impl canvas::Program<Message> for TemperatureTrend<'_> {
    type State = ();
    fn draw(
        &self,
        _: &(),
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = (bounds.width - 6.).max(1.);
        let h = (bounds.height - 6.).max(1.);
        let tone = [TEAL, BLUE, WARM][self.series].get(theme);
        if !contrast_mode(theme) {
            for y in [3., 3. + h / 2., 3. + h] {
                frame.stroke(
                    &Path::line(Point::new(3., y), Point::new(w + 3., y)),
                    Stroke::default().with_color(LINE.get(theme)),
                );
            }
        }
        let top = self
            .values
            .iter()
            .filter_map(|s| s[self.series])
            .fold(100., f64::max);
        let mut previous = None;
        let step = w / (self.values.len().max(2) - 1) as f32;
        for (i, s) in self.values.iter().enumerate() {
            let Some(v) = s[self.series] else {
                previous = None;
                continue;
            };
            let point = Point::new(3. + i as f32 * step, 3. + h * (1. - (v / top) as f32));
            if let Some(p) = previous {
                frame.stroke(
                    &Path::line(p, point),
                    Stroke::default().with_width(1.7).with_color(tone),
                );
            } else {
                frame.fill(&Path::circle(point, 1.8), tone);
            }
            previous = Some(point);
        }
        if let Some(p) = previous {
            frame.fill(&Path::circle(p, 2.4), tone);
        }
        vec![frame.into_geometry()]
    }
}

fn activity_value(sort: Sort, value: f64) -> String {
    match sort {
        Sort::Cpu | Sort::Gpu => percent(Some(value)),
        Sort::Ram | Sort::Io => bytes(value.round() as u64),
    }
}

struct ActivityGraph<'a> {
    leaders: &'a [Option<Leader>],
    sort: Sort,
    focus: Option<i64>,
    top: f64,
}

impl ActivityGraph<'_> {
    fn under(&self, bounds: Rectangle, cursor: mouse::Cursor) -> Option<usize> {
        let pos = cursor.position_in(bounds)?;
        let len = self.leaders.len();
        if bounds.width <= 0. || len == 0 {
            return None;
        }
        Some(((pos.x / bounds.width * len as f32) as usize).min(len - 1))
    }
}

impl canvas::Program<Message> for ActivityGraph<'_> {
    type State = bool;
    fn update(
        &self,
        hovered: &mut bool,
        event: &canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        let index = self.under(bounds, cursor);
        match event {
            canvas::Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft) => {
                let previous = *hovered;
                *hovered = index.is_some();
                (*hovered || previous).then(canvas::Action::request_redraw)
            }
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let leader = self.leaders[index?].as_ref()?;
                Some(canvas::Action::publish(msg(Action::Window(leader.start))).and_capture())
            }
            _ => None,
        }
    }

    fn mouse_interaction(
        &self,
        _: &bool,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if self
            .under(bounds, cursor)
            .is_some_and(|i| self.leaders[i].is_some())
        {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }

    fn draw(
        &self,
        _: &bool,
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = (bounds.height - 4.).max(1.);
        let step = w / self.leaders.len().max(1) as f32;
        let hover = self.under(bounds, cursor);
        if !contrast_mode(theme) {
            for y in [2., 2. + h * 0.5, 2. + h] {
                frame.stroke(
                    &Path::line(Point::new(0., y), Point::new(w, y)),
                    Stroke::default().with_color(LINE.get(theme)),
                );
            }
        }
        let ceiling = match self.sort {
            Sort::Cpu | Sort::Gpu => 100.,
            _ => self.top.max(1.),
        };
        for (i, leader) in self.leaders.iter().enumerate() {
            let Some(l) = leader else {
                continue;
            };
            let focused = Some(l.start) == self.focus;
            let color = if hover == Some(i) {
                INK
            } else if focused {
                WARM
            } else {
                TEAL
            };
            let height = (h * (l.value / ceiling).clamp(0., 1.) as f32).max(1.);
            let left = i as f32 * step;
            let width = if step > 5. { step - 2. } else { step };
            frame.fill_rectangle(
                Point::new(left, h + 2. - height),
                iced::Size::new(width, height),
                color.get(theme),
            );
            if focused || hover == Some(i) {
                let x = left + width / 2.;
                frame.stroke(
                    &Path::line(Point::new(x, 2.), Point::new(x, h + 2.)),
                    Stroke::default()
                        .with_width(2.)
                        .with_color(color.get(theme)),
                );
            }
        }
        if let Some(i) = hover {
            let txt = self.leaders[i].as_ref().map_or_else(
                || "Aucun relevé".into(),
                |l| {
                    let mut name = l.app.chars().take(24).collect::<String>();
                    if name.len() < l.app.len() {
                        name.push('…');
                    }
                    format!(
                        "{} · {} · {}",
                        when(l.start),
                        name,
                        activity_value(self.sort, l.value)
                    )
                },
            );
            let bar = 400f32.min(w);
            let left = if i < self.leaders.len() / 2 {
                w - bar
            } else {
                0.
            };
            frame.fill_rectangle(
                Point::new(left, 0.),
                iced::Size::new(bar, 23.),
                INK.get(theme),
            );
            frame.fill_text(canvas::Text {
                content: txt,
                position: Point::new(left + 5., 3.),
                size: 12.into(),
                font: BODY,
                color: PAPER.get(theme),
                ..Default::default()
            });
        }
        vec![frame.into_geometry()]
    }
}
