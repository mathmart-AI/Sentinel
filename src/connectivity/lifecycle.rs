//! Public Microsoft servicing dates, not a patch scanner or a licence check.
//! Update the offline calendar and sources together (docs/reseau-support.md).
use crate::{
    dates::day,
    model::{Level, ResultSet},
};
use time::{Date, macros::date};

const REVIEWED: Date = date!(2026 - 12 - 26);
const CONSUMER_ESU: Date = date!(2027 - 10 - 12);
const BUSINESS_ESU: Date = date!(2028 - 10 - 10);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Edition {
    HomePro,
    Organization,
    Ltsc,
    IotLtsc,
}

impl Edition {
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "Core"
            | "CoreN"
            | "CoreSingleLanguage"
            | "CoreCountrySpecific"
            | "Professional"
            | "ProfessionalN"
            | "ProfessionalEducation"
            | "ProfessionalEducationN"
            | "ProfessionalWorkstation"
            | "ProfessionalWorkstationN" => Some(Self::HomePro),
            "Enterprise" | "EnterpriseN" | "Education" | "EducationN" => Some(Self::Organization),
            "EnterpriseS" | "EnterpriseSN" => Some(Self::Ltsc),
            "IoTEnterpriseS" => Some(Self::IotLtsc),
            _ => None,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::HomePro => "Famille / Pro",
            Self::Organization => "Entreprise / Éducation",
            Self::Ltsc => "Entreprise LTSC",
            Self::IotLtsc => "IoT Entreprise LTSC",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct System {
    pub build: u32,
    pub revision: Option<u32>,
    pub edition: Option<Edition>,
    pub client: bool,
}

fn calendar(build: u32, edition: Edition) -> Option<(&'static str, Date)> {
    use Edition::*;
    if matches!(edition, Ltsc | IotLtsc) {
        return Some(match (build, edition) {
            (17763, _) => ("10 · 2019", date!(2029 - 01 - 09)),
            (19044, Ltsc) => ("10 · 2021", date!(2027 - 01 - 12)),
            (19044, IotLtsc) => ("10 · 2021", date!(2032 - 01 - 13)),
            (26100, Ltsc) => ("11 · 2024", date!(2029 - 10 - 09)),
            (26100, IotLtsc) => ("11 · 2024", date!(2034 - 10 - 10)),
            _ => return None,
        });
    }
    let (version, home, org) = match build {
        19041 => ("10 · 2004", date!(2021 - 12 - 14), date!(2021 - 12 - 14)),
        19042 => ("10 · 20H2", date!(2022 - 05 - 10), date!(2023 - 05 - 09)),
        19043 => ("10 · 21H1", date!(2022 - 12 - 13), date!(2022 - 12 - 13)),
        19044 => ("10 · 21H2", date!(2023 - 06 - 13), date!(2024 - 06 - 11)),
        19045 => ("10 · 22H2", date!(2025 - 10 - 14), date!(2025 - 10 - 14)),
        22000 => ("11 · 21H2", date!(2023 - 10 - 10), date!(2024 - 10 - 08)),
        22621 => ("11 · 22H2", date!(2024 - 10 - 08), date!(2025 - 10 - 14)),
        22631 => ("11 · 23H2", date!(2025 - 11 - 11), date!(2026 - 11 - 10)),
        26100 => ("11 · 24H2", date!(2026 - 10 - 13), date!(2027 - 10 - 12)),
        26200 => ("11 · 25H2", date!(2027 - 10 - 12), date!(2028 - 10 - 10)),
        26300 => ("11 · 26H2", date!(2028 - 10 - 10), date!(2029 - 10 - 09)),
        28000 => ("11 · 26H1", date!(2028 - 03 - 14), date!(2029 - 03 - 13)),
        _ => return None,
    };
    Some((version, if edition == HomePro { home } else { org }))
}

pub fn describe(out: &mut ResultSet, system: Option<System>, today: Date) {
    let title = "Windows · calendrier de support";
    let Some(s) = system else {
        out.push(Level::Warning,title,"Édition ou build illisible. Vérifiez la version dans les informations système de Windows.");
        return;
    };
    if !s.client {
        out.push(
            Level::Info,
            title,
            "Système hors du périmètre Windows 10 et 11 pour PC. Calendrier non évalué.",
        );
        return;
    }
    let build = match s.revision {
        Some(rev) => format!("{}.{}", s.build, rev),
        None => s.build.to_string(),
    };
    let Some((edition, (name, last))) =
        s.edition.and_then(|e| calendar(s.build, e).map(|d| (e, d)))
    else {
        out.push(Level::Info,title,format!("Build {build} · combinaison d’édition et de version non répertoriée. Vérifiez votre canal et le calendrier Microsoft."));
        return;
    };
    let remaining = (last - today).whole_days();
    let (level, status) = match remaining {
        ..0 => (
            Level::Warning,
            "Échéance dépassée. Vérifiez les options de migration ou de support étendu.",
        ),
        0..=90 => (
            Level::Warning,
            "Échéance proche. Planifiez la suite avec Windows Update ou votre organisation.",
        ),
        _ => (
            Level::Info,
            "Le calendrier ne permet pas de confirmer l’installation de tous les correctifs.",
        ),
    };
    out.push(level,title,format!("Windows {name} · {} · build {build}. Fin des mises à jour hors ESU : {}. {status} Calendrier hors ligne du {}.",edition.label(),day(last),day(REVIEWED)));
    if s.build == 19045 && today > last {
        // First post-EOS monthly security revision (KB5068781); do not infer
        // entitlement from a revision, including one issued after that date.
        let observed = match s.revision {
            Some(6575..) => "Révision au moins égale au correctif de novembre 2025.",
            Some(_) => "Révision antérieure au correctif mensuel de novembre 2025.",
            None => "Révision locale indisponible.",
        };
        let personal = if edition == Edition::HomePro && today <= CONSUMER_ESU {
            format!(" Particuliers éligibles : jusqu’au {}.", day(CONSUMER_ESU))
        } else {
            String::new()
        };
        let business = if today <= BUSINESS_ESU {
            format!(
                " Organisations éligibles : jusqu’au {} selon le contrat.",
                day(BUSINESS_ESU)
            )
        } else {
            String::new()
        };
        out.push(Level::Info,"Windows 10 · mises à jour étendues (ESU)",
            format!("{observed} Inscription et couverture non vérifiées.{personal}{business} Consultez Windows Update ou votre administrateur."));
    }
}
