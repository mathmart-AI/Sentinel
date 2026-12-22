//! Indicative v5 scores. Missing groups and failed checks deliberately
//! suppress the corresponding score and the weighted total.
use crate::model::{Finding, Level};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Area {
    Security,
    Reliability,
    Storage,
    Performance,
}
pub const AREAS: [(Area, &str, u16); 4] = [
    (Area::Security, "Sécurité", 35),
    (Area::Reliability, "Fiabilité", 25),
    (Area::Storage, "Stockage", 20),
    (Area::Performance, "Performance", 20),
];

#[derive(Default, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Health {
    scores: [Option<u8>; 4],
}

impl Health {
    pub fn score(&self, area: Area) -> Option<u8> {
        self.scores[area as usize]
    }
    pub fn total(&self) -> Option<u8> {
        let mut sum = 0u32;
        for (area, _, weight) in AREAS {
            let value = self.score(area)?;
            if value > 100 {
                return None;
            }
            sum += u32::from(value) * u32::from(weight);
        }
        Some(((sum + 50) / 100) as u8)
    }
    pub fn description(&self) -> String {
        let details =
            AREAS.map(|(area, name, _)| format!("{name} · {}", display(self.score(area))));
        format!(
            "Indice indicatif · {}\n{}",
            display(self.total()),
            details.join("    ")
        )
    }
}

pub fn display(value: Option<u8>) -> String {
    value
        .filter(|n| *n <= 100)
        .map(|n| format!("{n}/100"))
        .unwrap_or_else(|| "Incomplet".into())
}

#[derive(Default, Debug, Clone)]
pub struct Assessment {
    scores: Health,
    failed: [bool; 4],
    counted: BTreeSet<(usize, String)>,
}

impl Assessment {
    pub fn include(&mut self, area: Area, findings: &[Finding]) {
        let i = area as usize;
        if findings.is_empty() || findings.iter().any(|f| f.level == Level::Error) {
            self.failed[i] = true;
        }
        let score = self.scores.scores[i].get_or_insert(100);
        for f in findings {
            let penalty = match f.level {
                Level::Critical => 25,
                Level::Warning if area == Area::Security => 15,
                Level::Warning => 7,
                _ => continue,
            };
            if self.counted.insert((i, f.title.clone())) {
                *score = score.saturating_sub(penalty);
            }
        }
    }

    pub fn finish(&self) -> Health {
        let mut health = self.scores.clone();
        for (i, failed) in self.failed.iter().enumerate() {
            if *failed {
                health.scores[i] = None;
            }
        }
        health
    }
}

#[test]
fn no_score_for_missing_or_failed_checks_and_no_duplicate_penalties() {
    let mut a = Assessment::default();
    let ok = Finding::new(Level::Ok, "check", "ok");
    let issue = Finding::new(Level::Warning, "firewall", "disabled");
    a.include(Area::Security, &[issue.clone(), issue]);
    assert_eq!(a.finish().score(Area::Security), Some(85));
    assert_eq!(a.finish().total(), None);
    for area in [Area::Reliability, Area::Storage, Area::Performance] {
        a.include(area, std::slice::from_ref(&ok));
    }
    assert_eq!(a.finish().total(), Some(95));
    a.include(Area::Storage, &[Finding::error("volume", "unavailable")]);
    a.include(Area::Storage, &[ok]);
    assert_eq!(a.finish().score(Area::Storage), None);
    assert_eq!(a.finish().total(), None);
}
