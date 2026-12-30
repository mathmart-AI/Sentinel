use super::*;
use crate::monitor::{Device, Event, Metric, Missing, Panel, Series, Session, Span, Unit};
use iced::{
    Point, Rectangle, Renderer, Theme, mouse,
    widget::{
        canvas::{self, Frame, Path, Stroke},
        column,
    },
};
use std::time::Instant;

pub(super) fn view(panel: &Panel) -> View<'_> {
    #[cfg(not(feature = "store"))]
    if panel.activity.expanded && !panel.recording() {
        return column![
            text("Températures et applications")
                .size(27)
                .font(BOLD)
                .style(INK.text()),
            super::activity::view(&panel.activity),
        ]
        .spacing(12)
        .into();
    }
    let now = panel.now();
    let state = match panel.last {
        _ if panel.paused => badge("En pause", WARM),
        _ if panel.failed => badge("Collecte interrompue", WARM),
        _ if panel.delayed() => badge("Réponse Windows en attente", WARM),
        None => badge("Initialisation", BLUE),
        Some(stamp) if now.saturating_duration_since(stamp.at) > crate::monitor::GAP => {
            badge(format!("Dernier relevé · {}", stamp.label()), WARM)
        }
        Some(stamp) => badge(format!("En direct · {}", stamp.label()), TEAL),
    };
    let mut body = column![
        row![
            text("Moniteur matériel")
                .size(29)
                .font(BOLD)
                .style(INK.text()),
            space::horizontal(),
            state
        ]
        .align_y(Center),
        controls(panel)
    ]
    .spacing(14);
    // Keep the live graphs near the top. An expanded comparison or import
    // still gets the full width, including on the smallest window.
    #[cfg(not(feature = "store"))]
    let quick_links = !panel.recording() && !panel.imports.expanded;
    #[cfg(not(feature = "store"))]
    if quick_links {
        body = body.push(
            row![
                super::activity::view(&panel.activity),
                super::frames::view(&panel.imports)
            ]
            .spacing(8)
            .align_y(Center),
        );
    } else if !panel.recording() {
        body = body.push(super::activity::view(&panel.activity));
    }
    if panel.comparison.expanded {
        body = body.push(comparison(panel));
    }
    if !panel.recording() && (crate::store::ENABLED || panel.imports.expanded) {
        body = body.push(super::frames::view(&panel.imports));
    }
    if panel.charts.is_empty() {
        body = body.push(card(note(if panel.paused {
            "Historique vide. Reprenez la collecte pour afficher les courbes."
        } else if panel.failed {
            "Le relevé n’a pas abouti. Nouvelle tentative au prochain cycle."
        } else if cfg!(windows) {
            "Lecture des compteurs Windows… Les débits nécessitent deux relevés."
        } else {
            "Les relevés en direct nécessitent Windows 10 ou 11."
        })));
    }
    if let (Some(cpu), Some(ram)) = (
        panel.charts.get(&Device::Cpu),
        panel.charts.get(&Device::Ram),
    ) {
        body = body.push(
            row![
                component(cpu, now, panel.span),
                component(ram, now, panel.span)
            ]
            .spacing(12),
        );
    }
    for (device, chart) in &panel.charts {
        if !matches!(device, Device::Cpu | Device::Ram) {
            body = body.push(component(chart, now, panel.span));
        }
    }
    body = body.push(sensors(panel, now));
    body.into()
}

fn controls(panel: &Panel) -> View<'_> {
    let mut bar = row![].spacing(6).align_y(Center);
    for span in Span::ALL {
        bar = bar.push(action(
            span.label(),
            (!panel.recording()).then_some(Message::Monitor(Event::Span(span))),
            panel.span == span,
        ));
    }
    bar.push(space::horizontal())
        .push(action(
            if panel.comparison.expanded {
                "Courbes"
            } else {
                "Comparer"
            },
            (!panel.recording()).then_some(Message::Monitor(Event::Compare)),
            panel.comparison.expanded,
        ))
        .push(action(
            if panel.paused { "Reprendre" } else { "Pause" },
            (!panel.recording()).then_some(Message::Monitor(Event::Toggle)),
            false,
        ))
        .push(action(
            "Effacer les courbes",
            (!panel.recording() && panel.last.is_some()).then_some(Message::Monitor(Event::Reset)),
            false,
        ))
        .into()
}

pub(super) fn trial_progress(panel: &Panel) -> View<'_> {
    let c = &panel.comparison;
    let active = c.active.as_ref().expect("trial in progress");
    let letter = if c.first.is_some() { "B" } else { "A" };
    let elapsed = active.elapsed().as_secs();
    let total = active.span.duration().as_secs();
    column![
        row![
            label(format!("Essai {letter} · {elapsed} / {total} s")),
            space::horizontal(),
            light("Arrêter l’essai", Message::Monitor(Event::CancelTrial))
        ]
        .align_y(Center),
        iced::widget::progress_bar(0.0..=total as f32, elapsed as f32)
            .girth(5)
            .style(primary_meter),
        note("Mesure du PC en cours, même en arrière-plan. Arrêt automatique à la fin de l’essai."),
    ]
    .spacing(8)
    .into()
}

fn comparison(panel: &Panel) -> View<'_> {
    let c = &panel.comparison;
    let mut body = column![label("Comparer deux essais")].spacing(10);
    if panel.recording() {
        return card(body.push(trial_progress(panel)));
    }
    if let Some(why) = c.notice {
        body = body.push(text(why).size(14).style(WARM.text()));
    }
    let span = c.first.as_ref().map_or(panel.span, |s| s.span);
    if c.second.is_none() {
        body = body.push(note(if c.first.is_some() {
            "Rejouez la même scène dans les mêmes conditions. B reprend la durée de A, même si vous changez l’échelle des courbes."
        } else {
            "Choisissez une durée ci-dessus. Lancez A, puis refaites le même parcours pour B. Chaque essai continue si vous réduisez Sentinel ou changez de page."
        }));
        if panel.paused {
            body = body.push(note("Reprenez la collecte avant de démarrer un essai."));
        }
    }
    let mut bar = row![].spacing(8).align_y(Center);
    let task = if c.second.is_some() {
        "Refaire B"
    } else if c.first.is_some() {
        "Lancer B"
    } else {
        "Lancer A"
    };
    bar = bar.push(action(
        format!("{task} · {}", span.label()),
        panel.running().then_some(Message::Monitor(Event::Begin)),
        true,
    ));
    if c.first.is_some() {
        bar = bar.push(light(
            "Effacer les essais",
            Message::Monitor(Event::ClearTrials),
        ));
    }
    body = body.push(bar);
    if let Some(a) = &c.first {
        body = body.push(results(a, c.second.as_ref()));
    }
    card(body.push(note("Charge du PC entier, pas les FPS du jeu. Deux essais en mémoire uniquement, jusqu’à la fermeture.")))
}

fn results<'a>(a: &'a Session, b: Option<&'a Session>) -> View<'a> {
    let mut body = column![].spacing(8);
    for (letter, trial) in [("A", Some(a)), ("B", b)] {
        if let Some(trial) = trial
            && let (Some(start), Some(end)) = (trial.start, trial.end)
        {
            body = body.push(note(format!(
                "{letter} · {} – {} · {} s · {} relevés",
                start.label(),
                end.label(),
                trial.elapsed().as_secs(),
                trial.frames
            )));
            if trial.limited {
                body = body.push(note(
                    "Limite de 64 composants atteinte : certains sont absents du bilan.",
                ));
            }
        }
    }
    body = body.push(note("Moyenne pondérée par la durée · pic observé. Écart B − A uniquement si les deux séries sont complètes."));
    let mut ids = a.devices.keys().collect::<std::collections::BTreeSet<_>>();
    if let Some(b) = b {
        ids.extend(b.devices.keys());
    }
    for id in ids {
        let left = a.devices.get(id);
        let right = b.and_then(|s| s.devices.get(id));
        let Some(device) = left.or(right) else {
            continue;
        };
        let compatible = left.zip(right).is_some_and(|(x, y)| x.same_device(y));
        body = body.push(label(&*device.name));
        if b.is_some() && !compatible {
            body = body.push(note(
                "Composant absent ou modifié entre les essais. Pas de comparaison.",
            ));
        }
        let mut metrics = device
            .tracks
            .keys()
            .collect::<std::collections::BTreeSet<_>>();
        if let Some(other) = right {
            metrics.extend(other.tracks.keys());
        }
        for &metric in metrics {
            let unit = metric.unit();
            let x = left.and_then(|d| d.tracks.get(&metric));
            let y = right.and_then(|d| d.tracks.get(&metric));
            let mut line = row![container(note(metric.label())).width(Fill)].spacing(6);
            for (letter, item) in [("A", x), ("B", y)] {
                if letter == "B" && b.is_none() {
                    continue;
                }
                let result = if let Some(s) = item
                    && let Some(v) = s.mean()
                {
                    if s.measured == a.span.duration() {
                        format!("{letter} · {}\nPic {}", unit.format(v), unit.format(s.peak))
                    } else {
                        format!(
                            "{letter} · {}\nPartiel · {} s",
                            unit.format(v),
                            format!("{:.1}", s.measured.as_secs_f64()).replace('.', ",")
                        )
                    }
                } else {
                    format!("{letter} · Indisponible")
                };
                line = line.push(text(result).width(Fill).size(14).style(INK.text()));
            }
            if let Some(b) = b {
                line = line.push(
                    text(a.difference(b, id, metric).unwrap_or_else(|| "—".into()))
                        .width(Fill)
                        .size(14)
                        .font(MEDIUM)
                        .style(BLUE.text()),
                );
            }
            body = body.push(line);
        }
    }
    body.into()
}

fn sensors(panel: &Panel, now: Instant) -> View<'_> {
    let mut rows = column![label("Capteurs et limites de mesure")].spacing(9);
    if panel.limited {
        rows = rows.push(badge("Affichage limité aux 64 premiers composants", WARM));
    }
    for (device, why) in &panel.unavailable {
        rows = rows.push(note(format!("{device} · {}", why.label())));
    }
    if let Some(data) = &panel.sensors {
        let age = now.saturating_duration_since(data.stamp.at);
        let state = if age > crate::monitor::SLOW + crate::monitor::GAP {
            " · mesures périmées"
        } else {
            ""
        };
        rows = rows.push(label(format!(
            "Fiabilité des disques · {}{state}",
            data.stamp.label()
        )));
        for finding in &data.findings {
            rows = rows.push(
                text(format!("{} · {}", finding.title, finding.detail))
                    .size(14)
                    .style(color_for(finding.level).text()),
            );
        }
    } else if panel.sensors_failed {
        rows = rows.push(note("Fiabilité des disques · lecture interrompue"));
    } else if panel.sensors_delayed() {
        rows = rows.push(note(
            "Fiabilité des disques · le fournisseur Windows tarde à répondre.",
        ));
    } else if panel.running() {
        rows = rows.push(note("Lecture des compteurs de fiabilité des disques…"));
    }
    card(rows.push(note("Une température de disque ne mesure pas celle du processeur."))
        .push(note("Courbes en mémoire sur 15 minutes au maximum. Hors essai, les courbes s’arrêtent quand la vue est masquée.")))
}

fn component(chart: &crate::monitor::Chart, now: Instant, span: Span) -> View<'_> {
    let mut title = row![label(&*chart.name)].spacing(8).align_y(Center);
    if let Some(total) = chart.capacity {
        title = title
            .push(space::horizontal())
            .push(badge(format!("{} au total", bytes(total)), BLUE));
    }
    let mut plots = row![].spacing(18);
    for (&metric, series) in &chart.tracks {
        plots = plots.push(plot(metric, series, chart.capacity, now, span));
    }
    // Keep the CPU and RAM headings aligned without clipping long names
    // (notably GPU descriptions and user-defined network aliases).
    let heading = row![space::vertical().height(25), title].align_y(Center);
    card(column![heading, plots].spacing(9))
}

pub(super) fn plot(
    metric: Metric,
    series: &Series,
    capacity: Option<u64>,
    now: Instant,
    span: Span,
) -> View<'_> {
    let unit = metric.unit();
    let tone = match metric {
        Metric::Cpu | Metric::Receive | Metric::Read | Metric::Charge => TEAL,
        Metric::Memory | Metric::Send | Metric::Write | Metric::Shared => BLUE,
        Metric::Engine | Metric::Dedicated => VIOLET,
    };
    let current = series.current(now);
    let stamp = current.map_or_else(|_| String::new(), |p| p.stamp.label());
    let reading: View<'_> = match current {
        Ok(p) => text(unit.format(p.value))
            .size(23)
            .font(BOLD)
            .style(tone.text())
            .into(),
        Err(reason) => text(reason.label())
            .size(14)
            .style(
                if reason == Missing::Warming {
                    MUTED
                } else {
                    WARM
                }
                .text(),
            )
            .into(),
    };
    let peak = series.peak(now, span);
    let upper = match unit {
        Unit::Percent => 100.,
        _ => capacity.map_or_else(|| peak.map_or(1., |p| p.value.max(1.)), |n| n as f64),
    };
    let caption = peak.map_or_else(
        || "Aucun relevé sur la période".into(),
        |p| format!("Pic {} · {}", unit.format(p.value), p.stamp.label()),
    );
    let legend = row![
        text(metric.label())
            .size(13)
            .font(MEDIUM)
            .style(MUTED.text()),
        space::horizontal(),
        text(stamp).size(12).style(MUTED.text())
    ]
    .align_y(Center)
    .spacing(4);
    let graph = canvas::Canvas::new(Curve {
        series,
        now,
        span,
        upper,
        tone,
        unit,
    })
    .width(Fill)
    .height(64);
    column![
        iced::widget::tooltip(
            legend,
            container(text(metric.source()).size(13))
                .padding(6)
                .style(|t| surface(PAPER.get(t), LINE.get(t), 6.)),
            iced::widget::tooltip::Position::Top
        ),
        row![space::vertical().height(32), reading].align_y(Center),
        graph,
        text(caption).size(12).style(MUTED.text())
    ]
    .spacing(4)
    .width(Fill)
    .into()
}

struct Curve<'a> {
    series: &'a Series,
    now: Instant,
    span: Span,
    upper: f64,
    tone: Tone,
    unit: Unit,
}

impl canvas::Program<Message> for Curve<'_> {
    type State = ();

    fn update(
        &self,
        _: &mut (),
        event: &canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        (matches!(
            event,
            canvas::Event::Mouse(mouse::Event::CursorMoved { .. })
        ) && cursor.is_over(bounds))
        .then(canvas::Action::request_redraw)
    }

    fn mouse_interaction(
        &self,
        _: &(),
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if cursor.is_over(bounds) {
            mouse::Interaction::Crosshair
        } else {
            mouse::Interaction::default()
        }
    }

    fn draw(
        &self,
        _: &(),
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let width = (bounds.width - 6.).max(1.);
        let height = (bounds.height - 6.).max(1.);
        let grid = Path::new(|p| {
            for y in [3., 3. + height * 0.5, 3. + height] {
                p.move_to(Point::new(3., y));
                p.line_to(Point::new(3. + width, y));
            }
            for i in 1..4 {
                let x = 3. + width * i as f32 / 4.;
                p.move_to(Point::new(x, 3.));
                p.line_to(Point::new(x, 3. + height));
            }
        });
        if !contrast_mode(theme) {
            frame.stroke(&grid, Stroke::default().with_color(LINE.get(theme)));
        }
        let color = self.tone.get(theme);
        let mut last: Option<Point> = None;
        let mut area = canvas::path::Builder::new();
        let baseline = height + 3.;
        let trace = Path::new(|p| {
            for point in self.series.visible(self.now, self.span) {
                let age = self
                    .now
                    .saturating_duration_since(point.stamp.at)
                    .as_secs_f32();
                let x = 3. + width * (1. - age / self.span.duration().as_secs_f32());
                let y = 3. + height * (1. - (point.value / self.upper).clamp(0., 1.) as f32);
                let current = Point::new(x, y);
                if last.is_none() || !point.joined {
                    // Finish each segment independently: sleep, a missing
                    // sample or a paused monitor is not a measured value.
                    if let Some(previous) = last {
                        area.line_to(Point::new(previous.x, baseline));
                        area.close();
                    }
                    area.move_to(Point::new(x, baseline));
                    p.move_to(current);
                    frame.fill(&Path::circle(current, 1.6), color);
                } else {
                    p.line_to(current);
                }
                area.line_to(current);
                last = Some(current);
            }
        });
        if let Some(last) = last {
            area.line_to(Point::new(last.x, baseline));
            area.close();
            let wash = canvas::gradient::Linear::new(Point::new(0., 3.), Point::new(0., baseline))
                .add_stop(0., color.scale_alpha(0.23))
                .add_stop(1., color.scale_alpha(0.025));
            if !contrast_mode(theme) && (!graphite(theme) || glass(theme)) {
                frame.fill(&area.build(), wash);
            }
            frame.stroke(&trace, Stroke::default().with_width(2.).with_color(color));
            frame.fill(&Path::circle(last, 2.8), color);
        }
        if let Some(pos) = cursor.position_in(bounds) {
            let x = pos.x.clamp(3., width + 3.);
            let sample = self
                .series
                .nearest(self.now, self.span, (x - 3.) / width, width);
            let line = Path::line(Point::new(x, 3.), Point::new(x, height + 3.));
            frame.stroke(&line, Stroke::default().with_color(MUTED.get(theme)));
            let caption = sample.map_or_else(
                || "Aucun relevé".to_owned(),
                |p| format!("{} · {}", p.stamp.label(), self.unit.format(p.value)),
            );
            let bar = 156_f32.min(width);
            let left = if x < width / 2. { width + 3. - bar } else { 3. };
            let top = if pos.y > height / 2. {
                3.
            } else {
                height - 19.
            };
            frame.fill_rectangle(
                Point::new(left, top),
                iced::Size::new(bar, 22.),
                INK.get(theme),
            );
            frame.fill_text(canvas::Text {
                content: caption,
                position: Point::new(left + 6., top + 3.),
                size: 12.into(),
                font: BODY,
                color: PAPER.get(theme),
                ..Default::default()
            });
        }
        vec![frame.into_geometry()]
    }
}
