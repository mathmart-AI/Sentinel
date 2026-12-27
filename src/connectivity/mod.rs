//! Local only. Identifiers are used to pair two snapshots; never printed or archived.
pub(crate) mod lifecycle;
#[cfg(test)]
mod tests;

use crate::{
    model::{Level, ResultSet},
    monitor,
};
use std::{collections::BTreeMap, time::Duration};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Ethernet,
    Wifi,
    Other,
}

impl Kind {
    fn label(self) -> &'static str {
        match self {
            Self::Ethernet => "Ethernet",
            Self::Wifi => "Wi-Fi",
            Self::Other => "Autre interface",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Link {
    pub kind: Kind,
    pub speed: [u64; 2],
    pub bytes: [u64; 2],
    pub errors: [u64; 2],
    pub discarded: [u64; 2],
}

#[derive(Default)]
pub struct Snapshot {
    pub inactive: usize,
    pub unmatched: usize,
    pub active: BTreeMap<u128, Link>,
}

fn bitrate(bits: f64) -> String {
    if bits >= 1e9 {
        format!("{:.2} Gbit/s", bits / 1e9)
    } else if bits >= 1e6 {
        format!("{:.1} Mbit/s", bits / 1e6)
    } else if bits >= 1000. {
        format!("{:.1} kbit/s", bits / 1000.)
    } else {
        format!("{bits:.0} bit/s")
    }
}

fn speed(bits: u64) -> String {
    if matches!(bits, 0 | u64::MAX) {
        "non fournie".into()
    } else {
        bitrate(bits as f64)
    }
}

fn count(previous: [u64; 2], current: [u64; 2]) -> Option<u128> {
    let rx = current[0].checked_sub(previous[0])?;
    let tx = current[1].checked_sub(previous[1])?;
    Some(u128::from(rx) + u128::from(tx))
}

fn traffic(prev: &Link, now: &Link, delta: Duration) -> Option<(Level, String)> {
    if prev.kind != now.kind {
        return None;
    }
    let rates = |i: usize| {
        monitor::rate(Some(prev.bytes[i]), now.bytes[i], Some(delta))
            .ok()
            .map(|n| bitrate(n * 8.))
    };
    let lost = count(prev.discarded, now.discarded)?;
    let errors = count(prev.errors, now.errors)?;
    let advise = if errors > 0 || lost > 0 {
        " Relancez la mesure pour vérifier si cela se répète."
    } else {
        ""
    };
    Some((
        if errors > 0 {
            Level::Warning
        } else {
            Level::Info
        },
        format!(
            "Trafic reçu / envoyé : {} / {}. Erreurs : {errors} · paquets écartés sans erreur : {lost}.{advise}",
            rates(0)?,
            rates(1)?
        ),
    ))
}

pub fn compare(out: &mut ResultSet, before: &Snapshot, after: &Snapshot, delta: Duration) {
    let active = after.active.len();
    let changes = before
        .active
        .keys()
        .filter(|k| !after.active.contains_key(k))
        .count();
    let duration = delta.as_secs_f64();
    let note = if active == 0 && after.unmatched == 0 {
        "Aucune liaison active observée. Si vous attendiez une connexion, vérifiez le mode avion, le Wi-Fi ou le câble."
    } else {
        "Les liaisons peuvent être virtuelles. Leur vitesse annoncée n’est pas le débit Internet. Aucun paquet de test envoyé."
    };
    out.push(if active==0 {Level::Warning}else{Level::Info},"Réseau · observation locale",
        format!("{active} liaison(s) active(s) identifiée(s) · {} non active(s) · {duration:.2} s. {note}",after.inactive));
    if before.unmatched + after.unmatched + changes > 0 {
        out.push(Level::Info,"Réseau · relevé partiel","Certaines interfaces ont disparu ou ne peuvent pas être identifiées entre les relevés. Elles ne sont pas cumulées.");
    }
    let mut findings:Vec<_> = after.active.iter().map(|(key,link)| {
        let (level,detail) = before.active.get(key)
            .and_then(|p|traffic(p,link,delta))
            .unwrap_or((Level::Info,"Mesure indisponible : nouvelle liaison, compteur réinitialisé ou relevés espacés. Recommencez.".into()));
        (level,link.kind,format!("Liaison annoncée en réception / émission : {} / {}. {detail}",speed(link.speed[0]),speed(link.speed[1])))
    }).collect();
    findings.sort_by_key(|row| std::cmp::Reverse(row.0));
    const SHOW: usize = 16;
    for (i, (level, kind, text)) in findings.into_iter().take(SHOW).enumerate() {
        out.push(
            level,
            format!("Réseau · {} · n° {}", kind.label(), i + 1),
            text,
        );
    }
    if active > SHOW {
        out.push(
            Level::Info,
            "Réseau · affichage limité",
            format!(
                "Détail limité à {SHOW} interfaces actives. Les erreurs sont affichées en priorité."
            ),
        );
    }
}
