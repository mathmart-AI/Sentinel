use super::*;
use crate::storage::{Message as Event, PAGE_SIZE, Panel, Tab, Tree, Work};
use iced::widget::column;
use std::time::SystemTime;
mod saves;

fn send(event: Event) -> Message {
    Message::Storage(event)
}

fn files(count: u32) -> String {
    format!("{count} fichier{}", if count > 1 { "s" } else { "" })
}

fn compact(name: &std::ffi::OsStr, limit: usize) -> String {
    let name = name.to_string_lossy().replace(['\n', '\r', '\t'], " ");
    if name.chars().count() > limit {
        format!("{}…", name.chars().take(limit - 1).collect::<String>())
    } else {
        name
    }
}

fn date(value: SystemTime) -> String {
    // NTFS can represent dates later than the calendar supported by time.
    let nanos = match value.duration_since(SystemTime::UNIX_EPOCH) {
        Ok(d) => d.as_nanos() as i128,
        Err(e) => -(e.duration().as_nanos() as i128),
    };
    time::OffsetDateTime::from_unix_timestamp_nanos(nanos)
        .ok()
        .and_then(|utc| utc.checked_to_offset(crate::dates::local_now().offset()))
        .map(crate::dates::timestamp)
        .unwrap_or_else(|| "Date indisponible".into())
}

pub(super) fn progress(app: &App) -> View<'_> {
    let p = &app.storage;
    let Some(work) = p.work else {
        return space().into();
    };
    let state = if p.stopping() {
        " · arrêt en cours"
    } else if p.paused {
        " · en pause"
    } else {
        ""
    };
    let report = p.progress;
    let mut info = column![label(format!("{}{state}", work.label()))]
        .spacing(5)
        .width(Fill);
    if work == Work::Scan {
        info = info.push(note(format!(
            "{} dossiers · {} fichiers · {}",
            report.folders,
            report.files,
            bytes(report.bytes)
        )));
        if report.skipped.partial() {
            info = info.push(note(format!(
                "{} accès refusés · {} indisponibles",
                report.skipped.denied, report.skipped.unavailable
            )));
        }
    } else if p.saves_open && matches!(work, Work::Change | Work::SavePreview) {
        info = info.push(note(format!(
            "{} · {} lus sur cette passe",
            files(report.files),
            bytes(report.bytes)
        )));
    } else if work == Work::Duplicates {
        info = info.push(note(format!(
            "{} empreintes · {} lus",
            report.files,
            bytes(report.bytes)
        )));
    }
    let mut controls = row![].spacing(7);
    if app.page != Page::Storage {
        controls = controls.push(light("Voir le suivi", Message::Go(Page::Storage)));
    } else if work.stoppable() && !p.stopping() {
        if matches!(work, Work::Scan | Work::Duplicates) {
            controls = controls.push(light(
                if p.paused { "Reprendre" } else { "Pause" },
                send(Event::Pause),
            ));
        }
        controls = controls.push(light("Arrêter", send(Event::Stop)));
    }
    card(
        row![info, controls, light("Réduire", Message::Minimize)]
            .align_y(Center)
            .spacing(8),
    )
}

fn source(app: &App) -> View<'_> {
    let p = &app.storage;
    let enabled = app.idle();
    let mut content = column![
        row![
            label("Disques locaux"),
            space::horizontal(),
            action("Actualiser", enabled.then_some(send(Event::Refresh)), false)
        ]
        .align_y(Center)
    ]
    .spacing(10);
    for chunk in p.volumes.chunks(3).enumerate() {
        let mut drives = row![].spacing(9);
        for (index, v) in chunk.1.iter().enumerate() {
            let selected = v.root == std::path::Path::new(&p.input);
            let used = v.total.saturating_sub(v.free) as f32 / v.total.max(1) as f32;
            let tone = if used > 0.9 { WARM } else { TEAL };
            let bar = iced::widget::progress_bar(0.0..=1.0, used)
                .girth(6)
                .style(move |t| iced::widget::progress_bar::Style {
                    background: LINE.get(t).into(),
                    bar: tone.get(t).into(),
                    border: edge(Color::TRANSPARENT, 3.),
                });
            drives = drives.push(
                button(
                    column![
                        row![
                            icon(Icon::Storage, tone, 18),
                            label(v.root.display().to_string()),
                            space::horizontal(),
                            note(format!("{:.0} %", used * 100.))
                        ]
                        .align_y(Center)
                        .spacing(8),
                        bar,
                        note(format!("{} libres sur {}", bytes(v.free), bytes(v.total)))
                    ]
                    .spacing(6),
                )
                .width(Fill)
                .padding(10)
                .on_press(send(Event::Drive(chunk.0 * 3 + index)))
                .style(move |t, status| button::Style {
                    background: Some(if selected { HIGHLIGHT } else { BG }.get(t).into()),
                    border: edge(
                        if selected || status == button::Status::Hovered {
                            TEAL.get(t)
                        } else {
                            LINE.get(t)
                        },
                        9.,
                    ),
                    ..Default::default()
                }),
            );
        }
        content = content.push(drives);
    }
    let analyze = (enabled && !p.input.trim().is_empty()).then_some(send(Event::Scan));
    card(
        content.push(
            row![
                text_input(r"C:\ ou dossier local", &p.input)
                    .on_input(|s| send(Event::Path(s)))
                    .on_submit_maybe(analyze.clone())
                    .padding(10)
                    .size(15),
                action("Parcourir…", enabled.then_some(send(Event::Pick)), false),
                action("Analyser", analyze, true)
            ]
            .spacing(8)
            .align_y(Center),
        ),
    )
}

pub fn view(app: &App) -> View<'_> {
    let p = &app.storage;
    if p.saves_open && !crate::store::ENABLED {
        return saves::view(app);
    }
    let mut body = column![heading(
        "Stockage",
        if crate::store::ENABLED { "Explorez l’espace occupé, les doublons et l’évolution des dossiers sans modifier les fichiers." } else { "L’analyse est en lecture seule. Déplacer un fichier ou le mettre à la corbeille demande confirmation." }
    )]
    .spacing(14);
    if p.running() {
        return body.push(progress(app)).into();
    }
    if let Some(plan) = &p.plan {
        let (title, action_name, info) = if plan.target.is_some() {
            (
                "Confirmer le déplacement",
                "Déplacer ce fichier",
                "Même volume uniquement, sans écrasement. Pour annuler ensuite, déplacez le fichier vers son dossier d’origine.",
            )
        } else {
            (
                "Confirmer la mise à la corbeille",
                "Envoyer à la corbeille",
                "Restauration depuis la corbeille Windows. L’espace ne sera pas libéré immédiatement. Aucun effacement définitif de secours.",
            )
        };
        let mut summary = column![
            label(title),
            note("Fichier d’origine"),
            label(plan.source.display().to_string()),
            note(format!(
                "{} · dernière modification : {}",
                bytes(plan.bytes),
                date(plan.modified)
            ))
        ]
        .spacing(10);
        if let Some(target) = &plan.target {
            summary = summary
                .push(note("Destination"))
                .push(label(target.display().to_string()));
        }
        return body
            .push(card(
                summary.push(note(info)).push(
                    row![
                        light("Annuler", send(Event::Cancel)),
                        go(action_name, send(Event::Confirm))
                    ]
                    .spacing(10),
                ),
            ))
            .into();
    }
    if let Some(result) = &p.result {
        body = body.push(card(label(result.as_str())));
    }
    if !crate::store::ENABLED {
        body = body.push(row![
            space::horizontal(),
            action(
                "Sauvegardes de jeux",
                app.idle().then_some(send(Event::Saves)),
                false
            )
        ]);
    }
    body = body.push(source(app));
    if let Some(error) = &p.error {
        body = body.push(text(error).style(RED.text()).size(14));
    }
    if let Some(tree) = p.tree.as_deref() {
        body = body.push(results(app, tree));
    } else {
        body = body.push(card(column![
            label("Que souhaitez-vous mesurer ?"),
            note("Choisissez un disque ou un dossier, puis cliquez sur « Analyser ». L’analyse reste locale et peut être mise en pause."),
            note("Pour vos jeux, sélectionnez une bibliothèque puis ouvrez l’onglet « Jeux » dans les résultats."),
            note("Les liens, jonctions et fichiers cloud non disponibles sur le PC sont ignorés.")
        ].spacing(8)));
    }
    body.into()
}

fn delta(before: u64, after: u64) -> String {
    format!(
        "{}{}",
        if after >= before { "+" } else { "−" },
        bytes(after.abs_diff(before))
    )
}

fn navigation(p: &Panel) -> View<'static> {
    let count = p.rows().div_ceil(PAGE_SIZE);
    if count <= 1 {
        return space().into();
    }
    row![
        action(
            "Précédent",
            p.page.checked_sub(1).map(|i| send(Event::Page(i))),
            false
        ),
        space::horizontal(),
        note(format!("Page {} sur {count}", p.page + 1)),
        space::horizontal(),
        action(
            "Suivant",
            (p.page + 1 < count).then_some(send(Event::Page(p.page + 1))),
            false
        )
    ]
    .spacing(10)
    .align_y(Center)
    .into()
}

fn link(tree: &Tree, i: usize) -> Message {
    send(if tree.nodes[i].folder.is_some() {
        Event::Visit(i)
    } else {
        Event::Select(i)
    })
}

fn details(tree: &Tree, i: usize, available: bool) -> View<'static> {
    let item = &tree.nodes[i];
    card(
        column![
            label(tree.path(i).display().to_string()),
            note(format!(
                "{} logiques · {} alloués · modifié le {}",
                bytes(item.size.bytes),
                bytes(item.size.allocated),
                date(item.modified)
            )),
            row![
                light("Dossier parent", send(Event::Visit(item.parent))),
                action(
                    "Voir dans l’Explorateur",
                    available.then_some(send(Event::Reveal(i))),
                    true
                ),
                light("Fermer", send(Event::Select(i)))
            ]
            .spacing(8),
            (!crate::store::ENABLED).then(|| row![
                action(
                    "Déplacer…",
                    available.then_some(send(Event::Prepare(i, crate::storage::Action::Move))),
                    false
                ),
                action(
                    "Corbeille…",
                    available.then_some(send(Event::Prepare(i, crate::storage::Action::Recycle))),
                    false
                )
            ]
            .spacing(8))
        ]
        .spacing(8),
    )
}

fn results<'a>(app: &'a App, tree: &'a Tree) -> View<'a> {
    let p = &app.storage;
    let s = tree.skipped;
    let mut body = column![].spacing(10);
    let status = if s.cancelled {
        "Arrêtée"
    } else if s.limited {
        "Limite atteinte"
    } else if s.partial() {
        "Partielle"
    } else {
        "Terminée"
    };
    let mut header = column![
        row![
            container(label(tree.root.display().to_string())).width(Fill),
            note(format!(
                "{} · {:.1} s",
                date(tree.at),
                tree.elapsed.as_secs_f32()
            )),
            badge(status, if s.partial() { WARM } else { TEAL })
        ]
        .align_y(Center)
        .spacing(10)
    ]
    .spacing(6);
    if s.partial() || s.excluded + s.aliases > 0 {
        header = header.push(note(format!("{} accès refusés · {} indisponibles · {} liens ou hors ligne ignorés · {} alias non recomptés",
            s.denied, s.unavailable, s.excluded, s.aliases)));
    }
    body = body.push(header);
    let mut tabs = row![].spacing(6);
    for (tab, name) in [
        (Tab::Folders, "Dossiers"),
        (Tab::Largest, "Top 100"),
        (Tab::Changes, "Évolution"),
        (Tab::Duplicates, "Doublons"),
        (Tab::Games, "Jeux"),
    ] {
        tabs = tabs.push(action(name, Some(send(Event::Tab(tab))), p.tab == tab));
    }
    body = body.push(tabs);
    if !matches!(p.tab, Tab::Changes | Tab::Games) {
        let i = p.folder;
        let item = &tree.nodes[i];
        if i != 0 {
            body = body.push(
                row![
                    light("Racine", send(Event::Visit(0))),
                    light("Remonter", send(Event::Visit(item.parent))),
                    container(label(tree.path(i).display().to_string())).width(Fill)
                ]
                .align_y(Center)
                .spacing(8),
            );
        }
        let count = item.size;
        body = body.push(
            row![
                text(bytes(count.bytes))
                    .size(23)
                    .font(BOLD)
                    .style(INK.text()),
                note("logiques"),
                space::horizontal(),
                label(bytes(count.allocated)),
                note("alloués"),
                space::horizontal(),
                badge(files(count.files), BLUE)
            ]
            .spacing(6)
            .align_y(Center),
        );
    }
    if let Some(i) = p.selected {
        body = body.push(details(tree, i, app.busy.is_none()));
    }
    body = match p.tab {
        Tab::Folders | Tab::Largest => body.push(list(p, tree)),
        Tab::Changes => body.push(changes(p, tree)),
        Tab::Duplicates => body.push(duplicates(p, tree, app.busy.is_none())),
        Tab::Games => body.push(games(p, tree, app.idle())),
    };
    body.push(navigation(p)).into()
}

fn games<'a>(p: &'a Panel, tree: &'a Tree, available: bool) -> View<'a> {
    let Some(library) = &p.games else {
        return card(column![
            note("Placez-vous dans la bibliothèque à mesurer et lancez le classement après les autres opérations."),
            action("Classer les dossiers", available.then_some(send(Event::Tab(Tab::Games))), true)
        ].spacing(10));
    };
    let mut body = column![
        row![
            container(label("Bibliothèque de jeux")).width(Fill),
            light("Voir les dossiers", send(Event::Visit(library.folder)))
        ].align_y(Center),
        note(tree.path(library.folder).display().to_string()),
        row![
            badge(format!("{} avec indice sur {}", library.known, library.items.len()), TEAL),
            label(format!("{} sur le disque", bytes(library.measured))),
        ].spacing(8).align_y(Center),
        note("Le total inclut les dossiers avec un indice unique, sans garantir que le jeu est installé. Pour déplacer un jeu, utilisez son lanceur."),
    ].spacing(9);
    if library.total > library.items.len() {
        body = body.push(note(format!(
            "Classement limité : {} petits dossiers non affichés.",
            library.total - library.items.len()
        )));
    }
    if library.items.is_empty() {
        return card(body.push(note(
            "Aucun sous-dossier mesuré. Sélectionnez le dossier contenant vos jeux.",
        )));
    }
    body = body.push(
        row![
            text_input("Dossier ou lanceur", &p.games_query)
                .on_input(|s| send(Event::GamesQuery(s)))
                .padding(9)
                .size(14),
            checkbox(p.known_games)
                .label("Avec indice uniquement")
                .text_size(14)
                .on_toggle(|v| send(Event::KnownGames(v)))
        ]
        .spacing(10)
        .align_y(Center),
    );
    if p.game_rows.is_empty() {
        return card(body.push(note("Aucun dossier ne correspond aux filtres.")));
    }
    let allocated = tree.nodes[library.folder].size.allocated.max(1);
    body = body.push(note(format!(
        "{} résultat(s) · tri par espace alloué · cliquez pour le détail",
        p.game_rows.len()
    )));
    for &row in p.game_rows.iter().skip(p.page * PAGE_SIZE).take(PAGE_SIZE) {
        let item = &library.items[row];
        let node = &tree.nodes[item.index];
        let share = node.size.allocated as f64 / allocated as f64;
        let line = column![
            row![
                container(label(compact(&node.name, 52))).width(Fill),
                badge(
                    item.kind.label(),
                    if item.kind.known() { TEAL } else { MUTED }
                ),
                label(bytes(node.size.allocated)),
                icon(Icon::Arrow, TEAL, 17)
            ]
            .spacing(8)
            .align_y(Center),
            iced::widget::progress_bar(0.0..=1., share as f32).girth(4),
            note(
                format!(
                    "{} logiques · {} · {:.1} % du dossier",
                    bytes(node.size.bytes),
                    files(node.size.files),
                    share * 100.
                )
                .replace('.', ",")
            )
        ]
        .spacing(5);
        body = body.push(
            button(line)
                .on_press(send(Event::GameDetails(row)))
                .style(|theme, status| button::Style {
                    background: Some(
                        if status == button::Status::Hovered {
                            HIGHLIGHT
                        } else {
                            BG
                        }
                        .get(theme)
                        .into(),
                    ),
                    border: edge(Color::TRANSPARENT, 8.),
                    ..Default::default()
                })
                .width(Fill)
                .padding([9, 12]),
        );
        if p.game_details == Some(row) {
            let children = tree.children(item.index);
            let mut info = column![
                label(tree.path(item.index).display().to_string()),
                note(item.kind.reason())
            ]
            .spacing(6);
            let volumes = item.space(tree, &p.volumes);
            if !volumes.is_empty() {
                info = info.push(note("Autres volumes · estimation hors marge du lanceur. Actualisez les disques avant de décider."));
                for (id, space) in volumes {
                    info = info.push(match space {
                        Ok(0) => badge(format!("{id}: aucune marge"), WARM),
                        Ok(n) => badge(format!("{id}: {} resteraient libres", bytes(n)), TEAL),
                        Err(n) => badge(format!("{id}: il manque {}", bytes(n)), WARM),
                    });
                }
            } else if tree.skipped.partial()
                || tree.skipped.excluded != 0
                || tree.skipped.aliases != 0
            {
                info = info.push(note("Estimation sur les autres volumes indisponible : analyse incomplète ou éléments ignorés."));
            }
            if !children.is_empty() {
                info = info.push(note("Éléments les plus volumineux · taille logique"));
                for &k in children.iter().take(5) {
                    let child = &tree.nodes[k];
                    info = info.push(
                        row![
                            container(note(compact(&child.name, 58))).width(Fill),
                            label(bytes(child.size.bytes))
                        ]
                        .spacing(8),
                    );
                }
            }
            body = body.push(
                info.push(
                    row![
                        light("Explorer dans Sentinel", send(Event::Visit(item.index))),
                        light("Masquer", send(Event::GameDetails(row)))
                    ]
                    .spacing(8),
                ),
            );
        }
    }
    card(body)
}

fn list<'a>(p: &'a Panel, tree: &'a Tree) -> View<'a> {
    let mut body = column![].spacing(9);
    let largest = p.tab == Tab::Largest;
    let items = if largest {
        body = body
            .push(
                row![
                    text_input("Extension", &p.extension)
                        .on_input(|s| send(Event::Extension(s)))
                        .on_submit(send(Event::Apply))
                        .size(14)
                        .padding(10),
                    text_input("Mo minimum", &p.minimum)
                        .on_input(|s| send(Event::Minimum(s)))
                        .on_submit(send(Event::Apply))
                        .size(14)
                        .padding(10),
                    text_input("Jours minimum", &p.age)
                        .on_input(|s| send(Event::Age(s)))
                        .on_submit(send(Event::Apply))
                        .size(14)
                        .padding(10),
                    go("Filtrer", send(Event::Apply))
                ]
                .spacing(7)
                .align_y(Center),
            )
            .push(note(
                "Sous-dossiers inclus. L’âge est calculé depuis la dernière modification.",
            ));
        if !p.filtered {
            return body.into();
        }
        &p.largest[..]
    } else {
        let ids = tree.children(p.folder);
        if p.page == 0 && tree.nodes[p.folder].size.bytes > 0 {
            body = body.push(map(tree, p.folder));
        }
        ids
    };
    if items.is_empty() {
        return body
            .push(note(if largest {
                "Aucun fichier ne correspond aux filtres."
            } else {
                "Aucun élément mesuré dans ce dossier."
            }))
            .into();
    }
    let mut rows = column![
        row![
            container(note(if largest { "Fichier" } else { "Nom" })).width(Fill),
            container(note("Taille logique")).width(106),
            container(note("Alloué")).width(98)
        ]
        .padding([0, 10])
    ]
    .spacing(3);
    for &i in items.iter().skip(p.page * PAGE_SIZE).take(PAGE_SIZE) {
        let item = &tree.nodes[i];
        let folder = item.folder.is_some();
        let name = compact(&item.name, 52);
        let mut info = column![
            text(if folder { format!("›  {name}") } else { name })
                .size(15)
                .font(MEDIUM)
                .style(if folder { TEAL } else { INK }.text())
        ]
        .width(Fill);
        if largest {
            info = info.push(note(tree.path(item.parent).display().to_string()));
        } else if folder {
            info = info.push(note(files(item.size.files)));
        }
        let line = row![
            info,
            container(label(bytes(item.size.bytes))).width(106),
            container(note(bytes(item.size.allocated))).width(98)
        ]
        .align_y(Center);
        rows = rows.push(
            button(line)
                .on_press(link(tree, i))
                .width(Fill)
                .padding([7, 10])
                .style(|t, status| button::Style {
                    background: Some(
                        if status == button::Status::Hovered {
                            HIGHLIGHT.get(t)
                        } else {
                            BG.get(t)
                        }
                        .into(),
                    ),
                    border: edge(Color::TRANSPARENT, 7.),
                    ..Default::default()
                }),
        );
    }
    body.push(card(rows)).into()
}

fn changes(p: &Panel, tree: &Tree) -> View<'static> {
    let Some(diff) = &p.changes else {
        return card(note(
            "Relancez l’analyse sur la même racine pour comparer deux mesures non interrompues. Les photos restent en mémoire pendant la session.",
        ));
    };
    let now = tree.nodes[0].size;
    let mut body = column![
        label(format!(
            "Depuis le {} · {} variations",
            date(diff.at),
            diff.count
        )),
        note(format!(
            "Taille logique : {} · Espace alloué : {}",
            delta(diff.total_before.bytes, now.bytes),
            delta(diff.total_before.allocated, now.allocated)
        )),
        note("Les 100 variations les plus importantes à la racine, sous-dossiers compris.")
    ]
    .spacing(10);
    if diff.partial {
        body = body.push(
            text("Mesures partielles : un écart peut provenir d’un fichier inaccessible.")
                .size(14)
                .style(WARM.text()),
        );
    }
    for change in diff.changes.iter().skip(p.page * PAGE_SIZE).take(PAGE_SIZE) {
        body = body.push(
            row![
                container(label(compact(&change.name, 45))).width(Fill),
                note(format!(
                    "{} → {}",
                    bytes(change.before),
                    bytes(change.after)
                )),
                badge(
                    delta(change.before, change.after),
                    if change.after > change.before {
                        WARM
                    } else {
                        TEAL
                    }
                )
            ]
            .spacing(10)
            .align_y(Center),
        );
    }
    card(body)
}

fn duplicates(p: &Panel, tree: &Tree, available: bool) -> View<'static> {
    let mut body = column![card(column![
        note("Lecture sur demande des fichiers non vides de même taille, puis vérification de leur contenu. Cette opération peut être longue. Aucune suppression."),
        action("Rechercher les doublons",available.then_some(send(Event::Compare)),true)
    ].spacing(10))].spacing(10);
    if let Some(matches) = &p.matches
        && matches.folder == p.folder
    {
        let state = if matches.cancelled {
            "Arrêtée · "
        } else if matches.limited {
            "Limite atteinte · "
        } else {
            ""
        };
        body = body.push(label(format!(
            "{state}{} groupes · {} de copies · {} ignorés",
            matches.groups.len(),
            bytes(matches.extra_bytes),
            matches.skipped
        )));
        for group in matches
            .groups
            .iter()
            .skip(p.page * PAGE_SIZE)
            .take(PAGE_SIZE)
        {
            let mut rows = column![label(format!(
                "{} fichiers identiques de {}",
                group.len(),
                bytes(tree.nodes[group[0]].size.bytes)
            ))]
            .spacing(7);
            for &i in group.iter().take(10) {
                rows = rows.push(light(
                    tree.path(i).display().to_string(),
                    send(Event::Select(i)),
                ));
            }
            if group.len() > 10 {
                rows = rows.push(note("Dix premiers chemins affichés."));
            }
            body = body.push(card(rows));
        }
    }
    body.into()
}

struct Tile {
    target: Option<usize>,
    weight: u64,
    color: Tone,
}

fn tiles(tree: &Tree, folder: usize) -> Vec<Tile> {
    let palette = [TEAL, BLUE, VIOLET, WARM, RED, INK];
    let total = tree.nodes[folder].size.bytes;
    let mut other = total;
    let mut tiles = Vec::new();
    for &i in tree.children(folder).iter().take(8) {
        let size = tree.nodes[i].size.bytes;
        if size == 0
            || (!tiles.is_empty()
                && size.saturating_mul(25) < total
                && (tiles.len() >= 3 || size.saturating_mul(50) < total))
        {
            break;
        }
        other = other.saturating_sub(size);
        tiles.push(Tile {
            target: Some(i),
            weight: size,
            color: palette[tiles.len() % palette.len()],
        });
    }
    if other > 0 {
        tiles.push(Tile {
            target: None,
            weight: other,
            color: MUTED,
        });
    }
    tiles
}

fn map(tree: &Tree, folder: usize) -> View<'static> {
    let tiles = tiles(tree, folder);
    container(partition(tree, &tiles, 580., 195.))
        .width(Fill)
        .height(195)
        .clip(true)
        .into()
}

fn partition(tree: &Tree, tiles: &[Tile], w: f32, h: f32) -> View<'static> {
    if tiles.is_empty() {
        return space().into();
    }
    if let [tile] = tiles {
        let color = tile.color;
        let name = tile.target.map_or_else(
            || "Autres".to_string(),
            |i| compact(&tree.nodes[i].name, (w / 8.).max(3.) as usize),
        );
        let content = column![
            text(name)
                .font(MEDIUM)
                .size(14)
                .wrapping(text::Wrapping::None),
            text(bytes(tile.weight))
                .size(13)
                .wrapping(text::Wrapping::None)
        ]
        .spacing(3);
        return button(content)
            .width(Fill)
            .height(Fill)
            .padding(7)
            .clip(true)
            .on_press_maybe(tile.target.map(|i| link(tree, i)))
            .style(move |t, status| button::Style {
                background: Some(
                    if status == button::Status::Hovered {
                        if contrast_mode(t) { PAPER } else { HOVER }
                    } else {
                        color
                    }
                    .get(t)
                    .into(),
                ),
                text_color: if contrast_mode(t) && status == button::Status::Hovered {
                    INK.get(t)
                } else {
                    PAPER.get(t)
                },
                border: edge(PAPER.get(t), 7.),
                ..Default::default()
            })
            .into();
    }
    // Binary treemap: split close to half the total, then slice the long side.
    let total = tiles.iter().map(|t| t.weight as f64).sum::<f64>();
    let mut split = 1;
    let mut sum = tiles[0].weight as f64;
    while split + 1 < tiles.len() && 2. * sum + (tiles[split].weight as f64) < total {
        sum += tiles[split].weight as f64;
        split += 1;
    }
    let ratio = (sum / total) as f32;
    let a = ((ratio * 10000.).round() as u16).clamp(1, 9999);
    let b = 10000 - a;
    let (left, right) = tiles.split_at(split);
    if w >= h {
        row![
            container(partition(tree, left, w * ratio, h))
                .width(Length::FillPortion(a))
                .height(Fill)
                .clip(true),
            container(partition(tree, right, w * (1. - ratio), h))
                .width(Length::FillPortion(b))
                .height(Fill)
                .clip(true)
        ]
        .into()
    } else {
        column![
            container(partition(tree, left, w, h * ratio))
                .height(Length::FillPortion(a))
                .width(Fill)
                .clip(true),
            container(partition(tree, right, w, h * (1. - ratio)))
                .height(Length::FillPortion(b))
                .width(Fill)
                .clip(true)
        ]
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn map_preserves_total_and_largest_item_when_no_single_file_dominates() {
        let temp = tempfile::tempdir().unwrap();
        #[cfg(unix)]
        let root = temp.path().canonicalize().unwrap();
        #[cfg(windows)]
        let root = temp.path().to_path_buf();
        for i in 0..40 {
            std::fs::write(root.join(format!("test-{i}")), b"fixture").unwrap();
        }
        let tree = crate::storage::scan(root, &crate::storage::Control::default(), |_| {}).unwrap();
        let tiles = tiles(&tree, 0);
        assert_eq!(tiles[0].target, Some(tree.children(0)[0]));
        assert_eq!(
            tiles.iter().map(|t| t.weight).sum::<u64>(),
            tree.nodes[0].size.bytes
        );
        assert!(tiles.last().unwrap().target.is_none());
    }

    #[test]
    fn dates_outside_calendar_are_not_rendered_as_valid_dates() {
        let future = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(300_000_000_000);
        assert_eq!(date(future), "Date indisponible");
        assert_ne!(date(SystemTime::now()), "Date indisponible");
    }
}
