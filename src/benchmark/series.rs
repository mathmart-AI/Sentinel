//! Only explicitly selected rows are used; no raw hardware strings in exports.
use super::*;
use std::collections::BTreeSet;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Choice {
    #[default]
    Pair,
    Groups,
}

#[derive(Clone, Copy, Debug)]
pub enum Event {
    View(Choice),
    Select(Stamp, bool),
    Summarize(bool),
    Clear,
    Preview,
    Cancel,
    Save,
}

#[derive(Default)]
pub struct Selection {
    pub view: Choice,
    pub marked: BTreeSet<Stamp>,
    pub summary: bool,
    pub preview: Option<Csv>,
}

impl Selection {
    pub fn rows<'a>(&self, book: &'a Journal) -> Vec<&'a Run> {
        book.runs
            .iter()
            .filter(|r| self.marked.contains(&r.report.when))
            .collect()
    }
    pub fn update(
        &mut self,
        action: Event,
        book: &Journal,
        dir: &Path,
    ) -> Result<Option<PathBuf>, &'static str> {
        if matches!(action, Event::Cancel | Event::View(_)) {
            self.preview = None;
        }
        if self.preview.is_some() && !matches!(action, Event::Save) {
            return Err("Fermez d’abord l’aperçu CSV.");
        }
        if self.view != Choice::Groups && !matches!(action, Event::View(_)) {
            return Err("Ouvrez Séries et CSV.");
        }
        match action {
            Event::View(tab) => {
                self.view = tab;
                self.summary = false;
            }
            Event::Cancel => {}
            Event::Summarize(on) => {
                if on && self.rows(book).is_empty() {
                    return Err("Cochez les mesures à comparer.");
                }
                self.summary = on;
            }
            Event::Select(id, on) => {
                if book.find(Some(id)).is_none() {
                    return Err("Essai introuvable.");
                }
                self.summary = false;
                if on {
                    self.marked.insert(id);
                } else {
                    self.marked.remove(&id);
                }
            }
            Event::Clear => {
                self.summary = false;
                self.marked.clear();
            }
            Event::Preview => {
                let rows = self.rows(book);
                if rows.is_empty() || rows.len() != self.marked.len() {
                    return Err("Sélectionnez au moins un essai disponible.");
                }
                self.preview = Some(Csv::new(&rows));
            }
            Event::Save => {
                let csv = self.preview.as_ref().ok_or("Vérifiez d’abord l’aperçu.")?;
                if csv.text != render(&self.rows(book))
                    || Journal::load(dir).as_ref().ok() != Some(book)
                {
                    self.preview = None;
                    return Err("L’historique a changé. Rouvrez la page et vérifiez la sélection.");
                }
                let file=csv.save(dir).map_err(|_|"CSV non enregistré. Vérifiez le dossier et l’espace libre. Aucun fichier existant n’est remplacé.")?;
                self.preview = None;
                return Ok(Some(file));
            }
        }
        Ok(None)
    }
}

pub struct Distribution {
    // Half-tenths keep even-sized medians exact, without float rounding.
    pub middle: u16,
    pub low: Score,
    pub high: Score,
}

impl Distribution {
    fn of(rows: &[&Run], i: usize) -> Result<Self, &'static str> {
        if rows.len() < 2 {
            return Err("Deux mesures au minimum");
        }
        if rows.len() > MAX_RUNS {
            return Err("Trop de mesures");
        }
        let mut scores = Vec::with_capacity(rows.len());
        for (pos, r) in rows.iter().enumerate() {
            let score = r.report.scores[i]
                .filter(|v| (10..=99).contains(&v.0))
                .ok_or("Valeur absente")?;
            if r.settings.is_none() {
                return Err("Réglages non vérifiables");
            }
            for p in &rows[..pos] {
                if p.settings != r.settings || p.context.scheme != r.context.scheme {
                    return Err("Réglages différents");
                }
                if let Some(reason) = r.context.reason(&p.context, i) {
                    return Err(reason);
                }
            }
            scores.push(score);
        }
        scores.sort_unstable();
        let n = scores.len();
        Ok(Self {
            middle: u16::from(scores[(n - 1) / 2].0) + u16::from(scores[n / 2].0),
            low: scores[0],
            high: scores[n - 1],
        })
    }
    pub fn summary(&self) -> String {
        format!(
            "{}  ·  {} – {}",
            format_twentieths(self.middle),
            self.low.display(),
            self.high.display()
        )
    }
}

fn format_twentieths(n: u16) -> String {
    let mut s = format!("{},{:02}", n / 20, n % 20 * 5);
    if s.ends_with('0') {
        s.pop();
    }
    s
}
pub struct Group<'a> {
    pub profile: Option<Profile>,
    pub rows: Vec<&'a Run>,
    pub metrics: [Result<Distribution, &'static str>; 5],
}

pub struct Analysis<'a>(pub Vec<Group<'a>>);

impl<'a> Analysis<'a> {
    pub fn from_rows(rows: &[&'a Run]) -> Self {
        let mut buckets: Vec<(Option<Profile>, Vec<&'a Run>)> = Vec::new();
        for &r in rows {
            if let Some((_, v)) = buckets.iter_mut().find(|(p, _)| *p == r.profile) {
                v.push(r)
            } else {
                buckets.push((r.profile, vec![r]))
            }
        }
        Self(
            buckets
                .into_iter()
                .map(|(profile, rows)| Group {
                    profile,
                    metrics: std::array::from_fn(|i| Distribution::of(&rows, i)),
                    rows,
                })
                .collect(),
        )
    }
    pub fn comparison(&self, other: usize, i: usize) -> Result<String, &'static str> {
        let a = &self.0[0];
        let b = &self.0[other];
        let x = a.metrics[i].as_ref().map_err(|e| *e)?;
        let y = b.metrics[i].as_ref().map_err(|e| *e)?;
        for left in &a.rows {
            for right in &b.rows {
                if let Some(why) = left.context.reason(&right.context, i) {
                    return Err(why);
                }
            }
        }
        let sign = match y.middle.cmp(&x.middle) {
            std::cmp::Ordering::Greater => "+",
            std::cmp::Ordering::Less => "−",
            _ => "",
        };
        let overlap = x.high >= y.low && y.high >= x.low;
        Ok(format!(
            "{sign}{} pt · {}",
            format_twentieths(y.middle.abs_diff(x.middle)),
            if overlap {
                "plages superposées"
            } else {
                "plages distinctes"
            }
        ))
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Csv {
    pub text: String,
    pub(super) name: String,
}

fn field(raw: &str) -> String {
    let clean = raw.replace(['\r', '\n', '\t'], " ").replace('"', "\"\"");
    let prefix = if clean
        .trim_start_matches(|c: char| c.is_whitespace() || c.is_control() || c == '\u{feff}')
        .starts_with(['=', '+', '-', '@'])
    {
        "'"
    } else {
        ""
    };
    format!("\"{prefix}{clean}\"")
}

#[test]
fn csv_cells_are_quoted_and_inert() {
    for s in ["=1+1", "+123", "-1", "@evil", " \t \u{feff}=1", "\r+2"] {
        assert!(field(s).starts_with("\"'"));
    }
    assert_eq!(field("a;\"b\"\nc"), "\"a;\"\"b\"\" c\"");
}

fn render(rows: &[&Run]) -> String {
    let mut text = String::from(
        "Date locale;Profil;Alimentation;Indice;Processeur;Mémoire;Disque;Bureau graphique\r\n",
    );
    for r in rows {
        let profile = r.profile.map_or("Non identifié", Profile::name);
        let mut line = vec![
            field(&r.report.when.display()),
            field(profile),
            field(r.context.power()),
        ];
        for value in r.report.scores {
            line.push(value.map(Score::display).unwrap_or_default());
        }
        text.push_str(&line.join(";"));
        text.push_str("\r\n")
    }
    text
}
impl Csv {
    pub fn filename(&self) -> &str {
        &self.name
    }
    pub(super) fn new(rows: &[&Run]) -> Self {
        Self {
            text: render(rows),
            name: format!(
                "benchmark-{}.csv",
                crate::dates::stamp(crate::dates::local_now())
            ),
        }
    }
    fn save(&self, dir: &Path) -> io::Result<PathBuf> {
        crate::cleanup::safe_directory(dir)?;
        let dest = dir.join(&self.name);
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        tmp.write_all(b"\xef\xbb\xbf")?;
        tmp.write_all(self.text.as_bytes())?;
        tmp.as_file().sync_all()?;
        crate::cleanup::safe_directory(dir)?;
        tmp.persist_noclobber(&dest).map_err(|e| e.error)?;
        Ok(dest)
    }
}
