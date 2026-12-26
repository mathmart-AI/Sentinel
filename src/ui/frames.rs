use super::*;
use crate::monitor::{
    Event,
    frames::{Action, Imports, Selection, Slot, Stream},
};
use iced::widget::column;

fn send(action: Action) -> Message {
    Message::Monitor(Event::Frames(action))
}

fn decimal(n: f64) -> String {
    format!("{n:.1}").replace('.', ",")
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Choice(usize, String);
impl std::fmt::Display for Choice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.1)
    }
}

fn choice(index: usize, stream: &Stream) -> Choice {
    let mut name = stream.program.chars().take(16).collect::<String>();
    if name.len() < stream.program.len() {
        name.push('…');
    }
    Choice(
        index,
        format!(
            "{} · {} · PID {} · …{:04X} · {}",
            index + 1,
            name,
            stream.pid,
            stream.chain & 0xFFFF,
            stream.basis.rate(),
        ),
    )
}

fn reading(slot: Slot, selection: &Selection) -> View<'static> {
    let stream = selection.stream();
    let stats = &stream.stats;
    let choices = selection
        .capture
        .streams
        .iter()
        .enumerate()
        .map(|(i, s)| choice(i, s))
        .collect::<Vec<_>>();
    let mut body = column![
        row![
            badge(slot.letter(), BLUE),
            iced::widget::pick_list(
                choices,
                Some(choice(selection.index, stream)),
                move |c: Choice| { send(Action::Select(slot, c.0)) }
            )
            .text_size(14)
            .width(Fill)
            .padding(8),
        ]
        .spacing(10)
        .align_y(Center),
        note(format!(
            "{} · PID {} · flux 0x{:X}",
            stream.program, stream.pid, stream.chain
        )),
        note(format!(
            "{} · {} intervalles · {} s",
            stream.basis.name(),
            stats.count,
            decimal(stats.seconds)
        )),
    ]
    .spacing(7);

    if stream.no_baseline {
        body = body.push(note("Premier appel sans intervalle précédent, non compté."));
    }
    if stream.invalid != 0 || stream.not_displayed != 0 || selection.capture.empty != 0 {
        body = body.push(note(format!("{} intervalles écartés · {} images non affichées (NA) · {} séries vides dans le fichier", stream.invalid,stream.not_displayed,selection.capture.empty)));
    }
    body.into()
}

fn summary(first: &Stream, second: Option<&Stream>) -> View<'static> {
    let a = &first.stats;
    let diff = second.map(|b| first.comparable(b));
    let mut table = column![
        row![
            container(label("Indicateur")).width(Length::FillPortion(2)),
            container(label("A")).width(Fill),
            container(label("B")).width(Fill),
            container(label("B − A")).width(Fill),
        ]
        .spacing(8)
    ]
    .spacing(8);
    let b = second.map(|s| &s.stats);
    let same = second.is_none_or(|s| s.basis == first.basis);
    let rate = if same {
        first.basis.rate()
    } else {
        "Cadence / s"
    };
    for (name, a, b) in [
        (rate, a.fps, b.map(|s| s.fps)),
        (
            "1 % low (/s)",
            a.slow_one_percent_fps,
            b.map(|s| s.slow_one_percent_fps),
        ),
        ("Médiane (ms)", a.median, b.map(|s| s.median)),
        ("P95 (ms)", a.p95, b.map(|s| s.p95)),
        ("P99 (ms)", a.p99, b.map(|s| s.p99)),
        (
            "> 33,33 ms (%)",
            a.slow as f64 * 100. / a.count as f64,
            b.map(|s| s.slow as f64 * 100. / s.count as f64),
        ),
    ] {
        let delta = if let (Some(Ok(())), Some(b)) = (diff, b) {
            let suffix = if name.ends_with("(%)") { " pt" } else { "" };
            let delta = b - a;
            if delta.abs() < 0.05 {
                format!("0,0{suffix}")
            } else {
                format!("{delta:+.1}{suffix}").replace('.', ",")
            }
        } else {
            "—".into()
        };
        table = table.push(
            row![
                container(note(name)).width(Length::FillPortion(2)),
                container(label(decimal(a))).width(Fill),
                container(label(b.map(decimal).unwrap_or_else(|| "—".into()))).width(Fill),
                text(delta).size(16).style(BLUE.text()).width(Fill)
            ]
            .spacing(8),
        );
    }
    if let Some(Err(message)) = diff {
        table = table.push(
            text(format!("Écart non calculé : {message}"))
                .style(WARM.text())
                .size(14),
        );
    }
    table.push(note("1 % low : cadence du centième le plus lent. P99 : 99 % des intervalles ne dépassent pas cette durée. Pour les temps en ms, plus bas est préférable.")).into()
}

pub(super) fn view(imports: &Imports) -> View<'static> {
    let toggle = light(
        if imports.expanded {
            "Replier les captures"
        } else {
            "FPS · captures PresentMon"
        },
        send(Action::Toggle),
    );
    if !imports.expanded {
        return toggle;
    }
    let mut body = column![
        row![label("Temps d’image"), space::horizontal(),toggle].align_y(Center).spacing(10),
        note("Ouvrez un CSV brut PresentMon déjà enregistré. Aucun enregistrement ni lancement de jeu. Analyse locale, en mémoire uniquement."),
    ].spacing(12);
    if let Some(pending) = imports.pending() {
        body = body.push(
            row![
                note(format!("Ouverture de la capture {}…", pending.letter())),
                space::horizontal(),
                light("Annuler l’import", send(Action::Cancel)),
            ]
            .align_y(Center),
        );
    } else {
        let bar = if imports.first.is_some() {
            row![
                go(
                    if imports.second.is_some() {
                        "Remplacer B"
                    } else {
                        "Importer B"
                    },
                    send(Action::Pick(Slot::B))
                ),
                light("Effacer les captures", send(Action::Clear))
            ]
        } else {
            row![go("Importer A", send(Action::Pick(Slot::A)))]
        };
        body = body.push(bar.spacing(8));
    }
    if let Some(msg) = imports.notice {
        body = body.push(text(msg).size(14).style(WARM.text()));
    }
    if let Some(first) = &imports.first {
        body = body.push(note("Vérifiez le flux sélectionné (le plus fourni par défaut). Utilisez la même scène et les mêmes options pour A et B."))
            .push(reading(Slot::A, first));
        if let Some(b) = &imports.second {
            body = body.push(reading(Slot::B, b));
        }
        body = body.push(summary(
            first.stream(),
            imports.second.as_ref().map(Selection::stream),
        ));
    }
    card(body.push(note("Le rythme CPU et les présentations ne garantissent pas des images affichées. Options du jeu et génération d’images non vérifiées.")))
}
