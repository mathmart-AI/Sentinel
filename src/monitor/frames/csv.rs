use super::{Basis, Capture, Stats, Stream};
use std::{
    collections::BTreeMap,
    io::{BufRead, BufReader, Read},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

const MAX_FILE: u64 = 128 * 1024 * 1024;
const MAX_ROWS: usize = 500_000;
const MAX_LINE: u64 = 16_384;
const MAX_SOURCES: usize = 128;
const TOO_LARGE: &str = "Capture trop volumineuse. Limites : 128 Mio, 500 000 lignes et 128 flux.";
const BAD_CSV: &str =
    "CSV incorrect. Choisissez un export brut PresentMon UTF-8, sans modifier les colonnes.";
const BAD_COLUMNS: &str =
    "Export incompatible. Choisissez le CSV brut de PresentMon, pas le fichier de statistiques.";
const MISSING: &str = "Aucun intervalle exploitable. Vérifiez le format et la durée de la capture.";

pub(super) fn load(path: &Path, cancel: &AtomicBool) -> Result<Capture, &'static str> {
    let file = crate::storage::open_capture(path).map_err(
        |_| "Sélectionnez un CSV local accessible, non lié et dont l’enregistrement est terminé.",
    )?;
    if file.metadata().map_err(|_| BAD_CSV)?.len() > MAX_FILE {
        return Err(TOO_LARGE);
    }
    parse(BufReader::new(file), cancel)
}

// PresentMon writes one record per line. Reject broken quoting, multi-line
// fields and extra columns instead of silently shifting the measured column.
fn split<'a>(mut text: &'a str, delim: char, row: &mut Vec<&'a str>) -> Result<(), &'static str> {
    loop {
        if row.len() == 256 {
            return Err(BAD_CSV);
        }
        let rest = if let Some(quoted) = text.strip_prefix('"') {
            let mut cursor = 0;
            loop {
                let end = cursor + quoted[cursor..].find('"').ok_or(BAD_CSV)?;
                let rest = &quoted[end + 1..];
                if !rest.starts_with('"') {
                    row.push(quoted[..end].trim());
                    break rest;
                }
                cursor = end + 2;
            }
        } else {
            let end = text.find(delim).unwrap_or(text.len());
            if text[..end].contains('"') {
                return Err(BAD_CSV);
            }
            row.push(text[..end].trim());
            &text[end..]
        };
        if rest.is_empty() {
            return Ok(());
        }
        text = rest.strip_prefix(delim).ok_or(BAD_CSV)?;
    }
}

struct Schema {
    app: usize,
    pid: usize,
    swap: usize,
    metrics: Vec<(usize, Basis)>,
    columns: usize,
}

impl Schema {
    fn new(header: &[&str]) -> Result<Self, &'static str> {
        let find = |name: &str| {
            let mut ids = header
                .iter()
                .enumerate()
                .filter(|(_, s)| s.eq_ignore_ascii_case(name))
                .map(|(i, _)| i);
            let first = ids.next();
            if ids.next().is_some() {
                Err(BAD_COLUMNS)
            } else {
                Ok(first)
            }
        };
        let mut metrics = Vec::new();
        if let Some(i) = find("MsBetweenPresents")? {
            metrics.push((i, Basis::Present));
        } else if let Some(i) = find("FrameTime")?.or(find("MsBetweenAppStart")?) {
            metrics.push((i, Basis::Cpu));
        }
        if let Some(i) = find("DisplayedTime")? {
            metrics.push((i, Basis::Display));
        }
        if metrics.is_empty() {
            return Err(BAD_COLUMNS);
        }
        Ok(Self {
            app: find("Application")?.ok_or(BAD_COLUMNS)?,
            pid: find("ProcessID")?.ok_or(BAD_COLUMNS)?,
            swap: find("SwapChainAddress")?.ok_or(BAD_COLUMNS)?,
            metrics,
            columns: header.len(),
        })
    }

    fn key(&self, row: &[&str]) -> Result<(String, u32, u64), &'static str> {
        if row.len() != self.columns {
            return Err(BAD_CSV);
        }
        let name = row[self.app];
        if name.is_empty()
            || name.len() > 255
            || name.contains(['/', '\\', ':', '"'])
            || name.chars().any(|c| {
                c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
            })
        {
            return Err(BAD_CSV);
        }
        let pid = row[self.pid].parse::<u32>().map_err(|_| BAD_CSV)?;
        let chain = row[self.swap];
        let id = if let Some(hex) = chain
            .strip_prefix("0x")
            .or_else(|| chain.strip_prefix("0X"))
        {
            u64::from_str_radix(hex, 16)
        } else {
            chain.parse()
        }
        .map_err(|_| BAD_CSV)?;
        Ok((name.into(), pid, id))
    }
}

#[derive(Default)]
struct Series {
    valid: Vec<f64>,
    invalid: usize,
    not_displayed: usize,
    no_baseline: bool,
}

impl Series {
    fn push(&mut self, field: &str, basis: Basis, decimal_comma: bool) {
        if basis == Basis::Display && field.eq_ignore_ascii_case("NA") {
            self.not_displayed += 1;
            return;
        }
        let value = if decimal_comma && field.contains(',') {
            field.replace(',', ".").parse::<f64>()
        } else {
            field.parse::<f64>()
        };
        match value {
            // Some exports cannot time the first Present until a preceding
            // Present has been seen. Never discard such a gap mid-stream.
            _ if basis == Basis::Present
                && !self.no_baseline
                && self.valid.is_empty()
                && self.invalid == 0
                && (value == Ok(0.) || field.eq_ignore_ascii_case("NA")) =>
            {
                self.no_baseline = true;
            }
            Ok(ms) if (0.001..=600_000.).contains(&ms) => self.valid.push(ms),
            _ => self.invalid += 1,
        }
    }
}

fn line(
    reader: &mut impl BufRead,
    buf: &mut String,
    total: &mut u64,
) -> Result<bool, &'static str> {
    buf.clear();
    let bytes = reader
        .take(MAX_LINE + 1)
        .read_line(buf)
        .map_err(|_| BAD_CSV)? as u64;
    *total += bytes;
    if *total > MAX_FILE {
        return Err(TOO_LARGE);
    }
    if bytes > MAX_LINE || buf.contains('\0') {
        return Err(BAD_CSV);
    }
    Ok(bytes != 0)
}

pub(super) fn parse(
    mut reader: impl BufRead,
    cancel: &AtomicBool,
) -> Result<Capture, &'static str> {
    let (mut text, mut bytes, mut count) = (String::new(), 0, 0);
    if !line(&mut reader, &mut text, &mut bytes)? {
        return Err(BAD_COLUMNS);
    }
    let header = text.trim_start_matches('\u{feff}').trim_end();
    let delim = if header.contains(';') { ';' } else { ',' };
    let schema = {
        let mut fields = Vec::new();
        split(header, delim, &mut fields)?;
        Schema::new(&fields)?
    };
    let mut groups = BTreeMap::new();
    while line(&mut reader, &mut text, &mut bytes)? {
        if cancel.load(Ordering::Relaxed) {
            return Err("Import annulé.");
        }
        let record = text.trim_end();
        if record.is_empty() {
            continue;
        }
        count += 1;
        if count > MAX_ROWS {
            return Err(TOO_LARGE);
        }
        let mut fields = Vec::with_capacity(schema.columns);
        split(record, delim, &mut fields)?;
        let key = schema.key(&fields)?;
        if groups.len() >= MAX_SOURCES && !groups.contains_key(&key) {
            return Err(TOO_LARGE);
        }
        let entries = groups
            .entry(key)
            .or_insert_with(|| [Series::default(), Series::default()]);
        for (&(column, basis), series) in schema.metrics.iter().zip(entries) {
            series.push(fields[column], basis, delim == ';');
        }
    }

    let mut capture = Capture {
        streams: Vec::new(),
        empty: 0,
    };
    for ((program, pid, chain), entries) in groups {
        for (&(_, basis), series) in schema.metrics.iter().zip(entries) {
            if cancel.load(Ordering::Relaxed) {
                return Err("Import annulé.");
            }
            if let Some(stats) = Stats::from_intervals(series.valid) {
                capture.streams.push(Stream {
                    program: program.clone(),
                    pid,
                    chain,
                    basis,
                    stats,
                    invalid: series.invalid,
                    no_baseline: series.no_baseline,
                    not_displayed: series.not_displayed,
                });
            } else {
                capture.empty += 1;
            }
        }
    }
    if capture.streams.is_empty() {
        return Err(MISSING);
    }
    capture
        .streams
        .sort_by_key(|s| std::cmp::Reverse(s.stats.count));
    Ok(capture)
}
