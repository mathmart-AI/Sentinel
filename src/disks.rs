//! Interpret only explicitly recognised volume fields. A percentage alone
//! (e.g. free space or a progress indicator) is not fragmentation.
use crate::model::{Finding, FollowUp, Level};
use serde_json::Value;

pub fn drive(raw: &str) -> Option<String> {
    match raw.as_bytes() {
        [letter, b':'] if letter.is_ascii_alphabetic() => Some(raw.to_ascii_uppercase()),
        _ => None,
    }
}

#[derive(Debug)]
pub struct Volume {
    pub letter: String,
    pub fs: String,
    pub dirty: Option<bool>,
    pub health: Option<u64>,
    pub capacity: Option<u64>,
    pub free: Option<u64>,
}

impl Volume {
    pub fn from_row(row: &Value, states: &[Value]) -> Option<Self> {
        let letter = drive(row["DriveLetter"].as_str()?)?;
        let mut matches = states.iter().filter(|v| {
            v["DriveLetter"]
                .as_str()
                .is_some_and(|s| s.eq_ignore_ascii_case(&letter[..1]))
        });
        let health = matches
            .next()
            .and_then(|v| v["HealthStatus"].as_u64())
            .filter(|_| matches.next().is_none());
        Some(Volume {
            letter,
            fs: row["FileSystem"]
                .as_str()
                .unwrap_or("")
                .to_ascii_uppercase(),
            dirty: row["DirtyBitSet"].as_bool(),
            capacity: row["Capacity"].as_u64(),
            free: row["FreeSpace"].as_u64(),
            health,
        })
    }

    pub fn safe(&self, write: bool) -> Result<(), &'static str> {
        if self.dirty == Some(true) || matches!(self.health, Some(1 | 2)) {
            return Err(
                "Indicateur d’erreur ou état dégradé. Sauvegardez vos fichiers puis contrôlez le volume avant toute optimisation.",
            );
        }
        if self.dirty != Some(false) {
            return Err("Intégrité du volume non vérifiable. Aucun traitement lancé.");
        }
        if !matches!(self.fs.as_str(), "NTFS" | "FAT" | "FAT32" | "REFS") {
            return Err("Système de fichiers non reconnu ou hors périmètre.");
        }
        if write && self.health != Some(0) {
            return Err("Santé du volume non vérifiable. Optimisation bloquée.");
        }
        if write
            && !matches!((self.capacity,self.free), (Some(size),Some(free)) if size>0 && free>0 && free<=size)
        {
            return Err("Espace disponible insuffisant ou non vérifiable.");
        }
        Ok(())
    }

    pub fn report(&self) -> Finding {
        let title = format!("Volume {} · {}", self.letter, self.fs);
        if let Err(e) = self.safe(false) {
            return Finding::new(
                if self.dirty == Some(true) || self.health == Some(2) {
                    Level::Critical
                } else {
                    Level::Warning
                },
                title,
                e,
            )
            .suggest(FollowUp::Maintenance);
        }
        let space = match (self.capacity, self.free) {
            (Some(cap), Some(free)) if cap != 0 && free <= cap => {
                let pct = free as f64 / cap as f64 * 100.;
                if pct < 15. {
                    return Finding::new(Level::Warning,title,format!("{pct:.1} % libres. Une défragmentation complète peut manquer de place. Estimez le nettoyage.")).suggest(FollowUp::Maintenance);
                }
                format!("{pct:.1} % libres.")
            }
            _ => "Espace disponible non vérifiable.".to_string(),
        };
        let health = if self.health == Some(0) {
            "État normal selon Windows."
        } else {
            "Santé non vérifiable ; optimisation bloquée."
        };
        Finding::new(
            if self.health == Some(0) {
                Level::Info
            } else {
                Level::Warning
            },
            title,
            format!("{space} {health}"),
        )
    }
}

pub fn fragmented(text: &str) -> Option<f64> {
    let mut values = text.lines().filter_map(|line| {
        let (key, value) = line.trim().split_once(['=', ':'])?;
        let key = key.trim().to_lowercase();
        if !matches!(
            key.as_str(),
            "total fragmented space"
                | "espace fragmenté total"
                | "espace total fragmenté"
                | "pourcentage de fragmentation totale"
                | "total fragmentation"
        ) {
            return None;
        }
        let number = value.trim().strip_suffix('%')?.trim().replace(',', ".");
        if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
            return None;
        }
        let pct = number.parse::<f64>().ok()?;
        (0.0..=100.0).contains(&pct).then_some(pct)
    });
    let pct = values.next()?;
    values.all(|other| other == pct).then_some(pct)
}

pub fn reliability(row: &Value, index: usize) -> Finding {
    let mut parts = Vec::new();
    let mut level = Level::Info;
    let device = row["DeviceId"]
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= 5 && s.bytes().all(|b| b.is_ascii_digit()));
    let title = if let Some(id) = device {
        format!("Fiabilité · disque {id}")
    } else {
        format!("Fiabilité · relevé {index}")
    };
    if let Some(t @ 1..=150) = row["Temperature"].as_u64() {
        parts.push(format!("Température {t} °C"));
        if row["TemperatureMax"]
            .as_u64()
            .is_some_and(|max| max > 0 && max <= t)
        {
            level = Level::Warning;
            parts.push("limite thermique signalée atteinte".into());
        }
    }
    if let Some(wear @ 0..=100) = row["Wear"].as_u64() {
        parts.push(format!("Usure estimée {wear} %"));
        if wear >= 90 {
            level = Level::Warning;
        }
    }
    if let Some(hours) = row["PowerOnHours"].as_u64() {
        parts.push(format!("{hours} h sous tension"));
    }
    for (field, kind) in [
        ("ReadErrorsUncorrected", "lecture"),
        ("WriteErrorsUncorrected", "écriture"),
    ] {
        if let Some(count) = row[field].as_u64() {
            if count != 0 {
                level = Level::Warning;
            }
            parts.push(format!("Erreurs non corrigées en {kind} : {count}"));
        }
    }
    if parts.is_empty() {
        parts.push("Compteurs non communiqués par le support.".to_string());
    }
    if level == Level::Warning {
        parts.push(
            "Sauvegardez vos fichiers. Vérifiez le disque avec le fabricant avant un entretien."
                .into(),
        );
    }
    Finding::new(level, title, parts.join(" · "))
}

pub fn physical_clearance(states: &[Value], counters: &[Value]) -> Result<(), &'static str> {
    if states.is_empty() || states.iter().any(|d| d["HealthStatus"].as_u64() != Some(0)) {
        return Err(
            "État physique dégradé ou non vérifiable sur un disque. Sauvegardez vos fichiers puis consultez le bilan.",
        );
    }
    if counters
        .iter()
        .any(|row| reliability(row, 1).level >= Level::Warning)
    {
        return Err(
            "Un compteur de fiabilité signale un risque. Vérifiez les disques avant toute optimisation.",
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_a_drive_letter_and_colon_can_be_passed_to_disk_tools() {
        assert_eq!(drive("c:").as_deref(), Some("C:"));
        for val in [
            "C",
            "",
            ":",
            r"C:\",
            r"\\shared\X:",
            "C: /F",
            "/X",
            "Z:&",
            "É:",
            "-:",
        ] {
            assert!(drive(val).is_none());
        }
    }
    #[test]
    fn invalid_dirty_or_failed_drives_never_get_optimized() {
        let row = json!({"DriveLetter":"D:","FileSystem":"ntfs","Capacity":1000,"FreeSpace":800,"DirtyBitSet":false});
        let status = json!({"DriveLetter":"D","HealthStatus":0});
        let mut v = Volume::from_row(&row, std::slice::from_ref(&status)).unwrap();
        assert_eq!(v.safe(true), Ok(()));
        v.dirty = Some(true);
        assert!(v.safe(false).is_err() && v.safe(true).is_err());
        assert_eq!(v.report().level, Level::Critical);
        v.dirty = None;
        assert!(v.safe(true).is_err());
        v.dirty = Some(false);
        for health in [Some(1), Some(2), Some(5), None] {
            v.health = health;
            assert!(v.safe(true).is_err());
        }
        let ambiguous = Volume::from_row(&row, &[status.clone(), status]).unwrap();
        assert!(ambiguous.safe(true).is_err());
        assert!(ambiguous.safe(false).is_ok());
    }
    #[test]
    fn parses_only_unambiguous_fragmentation_totals() {
        assert_eq!(
            fragmented("Espace libre = 30%\n Espace fragmenté total = 3,5 %\r\n100% terminé"),
            Some(3.5)
        );
        assert_eq!(fragmented("Total fragmented space   = 0%"), Some(0.));
        for text in [
            "Free space = 99%",
            "Total fragmented space = NaN%",
            "Total fragmented space = 107%",
            "100% complete",
            "Espace fragmenté total = 4",
            "Total fragmented space = 3%\nTotal fragmented space = 5%",
        ] {
            assert!(fragmented(text).is_none());
        }
    }
    #[test]
    fn a_failing_physical_disk_cannot_be_overridden_by_a_healthy_volume() {
        let healthy = [json!({"HealthStatus":0})];
        assert!(physical_clearance(&healthy, &[]).is_ok());
        assert!(physical_clearance(&[], &[]).is_err());
        for disk in [
            json!({}),
            json!({"HealthStatus":1}),
            json!({"HealthStatus":2}),
            json!({"HealthStatus":5}),
        ] {
            assert!(physical_clearance(&[healthy[0].clone(), disk], &[]).is_err());
        }
        assert!(physical_clearance(&healthy, &[json!({"ReadErrorsUncorrected":2})]).is_err());
        assert!(physical_clearance(&healthy, &[json!({"Wear":90})]).is_err());
    }
    #[test]
    fn hardware_counters_are_optional_and_not_a_health_guarantee() {
        let item = reliability(
            &json!({"Temperature":0,"DeviceId":"sensitive","Wear":255}),
            1,
        );
        assert_eq!(item.level, Level::Info);
        assert!(!item.title.contains("sensitive"));
        assert!(!item.detail.contains("255"));
        for row in [
            json!({"Wear":100}),
            json!({"Temperature":78,"TemperatureMax":70}),
            json!({"WriteErrorsUncorrected":2}),
        ] {
            assert_eq!(reliability(&row, 1).level, Level::Warning);
        }
    }
}
