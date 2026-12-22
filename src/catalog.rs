//! Windows Update metadata and policy. The UI and the privileged worker share
//! these checks, but the worker evaluates them against a fresh WUA search.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;

pub const MAX_BATCH: usize = 64;

pub fn driver_date(raw: &str) -> String {
    // PnPSignedDriver exposes DriverDate as a string. Some providers omit
    // the UTC offset or use wildcards. We only need the calendar day.
    let day = if raw.len() == 8
        || (raw.len() >= 14 && raw.as_bytes()[..14].iter().all(u8::is_ascii_digit))
    {
        raw.get(..8).and_then(|s| {
            time::Date::parse(s, time::macros::format_description!("[year][month][day]")).ok()
        })
    } else {
        time::Date::parse(
            raw,
            time::macros::format_description!("[year]-[month]-[day]"),
        )
        .ok()
    };
    day.map(crate::dates::day).unwrap_or_default()
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    pub name: String,
    pub class: String,
    pub provider: String,
    pub version: String,
    pub date: String,
    pub inf: String,
    pub signed: Option<bool>,
    pub problem: Option<u32>,
    // Instance IDs can contain serial numbers. Never write these to a report.
    #[serde(skip)]
    pub hardware: Vec<String>,
}

impl Device {
    pub fn needs_attention(&self) -> bool {
        self.problem.is_some_and(|code| code != 0) || self.signed == Some(false)
    }

    pub fn status(&self) -> String {
        match (self.problem, self.signed) {
            (Some(28), _) => "Pilote absent · code 28".into(),
            (Some(22), _) => "Désactivé · code 22".into(),
            (Some(n), _) if n != 0 => format!("Code {n}"),
            (_, Some(false)) => "Signature à vérifier".into(),
            (None, _) => "État inconnu".into(),
            (_, Some(true)) => "Signé".into(),
            _ => "Signature inconnue".into(),
        }
    }

    pub fn guidance(&self) -> Option<&'static str> {
        Some(match self.problem {
            Some(10) => {
                "Démarrage impossible. Vérifiez la connexion et les pilotes proposés par Windows ou le fabricant."
            }
            Some(12) => {
                "Ressources insuffisantes ou en conflit. Consultez les propriétés du périphérique avant tout changement."
            }
            Some(14) => {
                "Un redémarrage est nécessaire. Enregistrez votre travail puis actualisez l’inventaire après redémarrage."
            }
            Some(18 | 28) => {
                "Pilote absent ou à réinstaller. Consultez les mises à jour facultatives, puis le support du fabricant du PC."
            }
            Some(19) => {
                "Configuration incomplète ou endommagée. Examinez les changements récents. Ne supprimez pas de clés de registre."
            }
            Some(22) => {
                "Ce choix peut être volontaire. Vérifiez si vous utilisez cet appareil avant de le réactiver."
            }
            Some(31 | 37 | 39) => {
                "Windows ne peut pas charger ou démarrer le pilote. Vérifiez sa compatibilité et les mises à jour récentes."
            }
            Some(32) => {
                "Un service ou pilote requis est désactivé. Vérifiez sa configuration avec le fabricant."
            }
            Some(43) => {
                "Windows a arrêté ce périphérique. Contrôlez sa connexion et sa stabilité ; un pilote n’est pas la seule cause possible."
            }
            Some(45) => {
                "Appareil non connecté. Rebranchez-le si besoin puis actualisez l’inventaire."
            }
            Some(48) => {
                "Pilote bloqué pour incompatibilité connue. Recherchez une version compatible auprès du fabricant."
            }
            Some(52) => {
                "Signature non vérifiable par Windows. Demandez un pilote signé sans désactiver les contrôles de signature."
            }
            _ if self.signed == Some(false) => {
                "Signature non confirmée. Vérifiez la provenance du pilote dans Windows."
            }
            Some(code) if code != 0 => {
                "Consultez l’état détaillé dans les propriétés du périphérique."
            }
            _ => return None,
        })
    }

    pub fn matches(&self, query: &str) -> bool {
        let q = query.trim().to_lowercase();
        q.is_empty()
            || [
                &self.name,
                &self.class,
                &self.provider,
                &self.version,
                &self.inf,
            ]
            .iter()
            .any(|s| s.to_lowercase().contains(&q))
            || self.status().to_lowercase().contains(&q)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Offer {
    pub id: String,
    pub revision: i32,
    pub title: String,
    pub optional: bool,
    pub beta: bool,
    pub interactive: bool,
    pub supplement: Option<crate::drivers::Record>,
    pub driver: Option<Driver>,
    pub license: Option<String>,
    pub caution: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Driver {
    pub class: String,
    pub model: String,
    pub vendor: String,
    pub hardware: String,
    pub date: String,
    /// Extra devices served by the same update. Every entry must be safe.
    pub additional: Vec<DriverTarget>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct DriverTarget {
    pub class: String,
    pub model: String,
    pub hardware: String,
}

impl Driver {
    fn targets(&self) -> impl Iterator<Item = (&str, &str, &str)> {
        std::iter::once((
            self.class.as_str(),
            self.model.as_str(),
            self.hardware.as_str(),
        ))
        .chain(
            self.additional
                .iter()
                .map(|d| (d.class.as_str(), d.model.as_str(), d.hardware.as_str())),
        )
    }
}

impl Offer {
    pub fn active_on(&self, devices: &[Device]) -> bool {
        self.related(devices).any(|device| {
            device.problem == Some(0)
                && device.signed == Some(true)
                && Some(device.version.as_str()) == self.target_version()
        })
    }

    /// Keep operations requiring an online connection ahead of device resets.
    /// Local INF packages are staged separately before any device is changed.
    pub fn install_order(&self) -> u8 {
        let Some(driver) = &self.driver else {
            return 0;
        };
        let network = driver
            .targets()
            .any(|(class, _, _)| crate::drivers::group(class) == "Réseau");
        match (network, self.supplement.as_ref().map(|r| r.family)) {
            (false, None) => 1,
            (false, Some(crate::drivers::Family::Bluetooth)) => 3,
            (false, _) => 2,
            (true, None) => 4,
            (true, Some(crate::drivers::Family::Ethernet)) => 6,
            (true, _) => 5,
        }
    }

    pub fn blocked(&self) -> Option<&str> {
        if self.id.is_empty() || self.revision < 0 || self.title.trim().is_empty() {
            return Some(self.caution.as_deref().unwrap_or("Identité incomplète"));
        }
        let title = self.title.to_lowercase();
        let driver = self.driver.as_ref();
        let firmware = |s: &str| {
            [
                "firmware",
                "bios",
                "uefi",
                "microprogramme",
                "micrologiciel",
                "microcode",
                "f2e7dd72-6468-4e36-b6f1-6488f42c1b52",
            ]
            .iter()
            .any(|pattern| s.to_lowercase().contains(pattern))
        };
        if firmware(&title)
            || driver.is_some_and(|d| {
                d.targets()
                    .any(|(class, model, id)| firmware(class) || firmware(model) || firmware(id))
            })
        {
            return Some("Firmware ou BIOS · consulter le constructeur");
        }
        if self.beta
            || ["preview", "préversion", "aperçu", "insider", "beta", "bêta"]
                .iter()
                .any(|pattern| title.contains(pattern))
        {
            return Some("Version de test ou préversion");
        }
        if driver.is_some_and(|d| {
            d.targets()
                .any(|(class, _, id)| class.trim().is_empty() || id.trim().is_empty())
        }) {
            return Some(
                self.caution
                    .as_deref()
                    .unwrap_or("Classe ou identifiant du pilote absent"),
            );
        }
        if self.license.as_deref().is_some_and(|s| s.trim().is_empty()) {
            return Some("Licence indisponible · utiliser Windows Update");
        }
        self.caution.as_deref()
    }

    pub fn recommended(&self) -> bool {
        !self.optional && self.blocked().is_none()
    }

    pub fn target_version(&self) -> Option<&str> {
        self.driver.as_ref()?;
        self.supplement
            .as_ref()
            .map(|r| r.version.as_str())
            .or_else(|| {
                let token = self.title.split_whitespace().next_back()?;
                crate::drivers::version(token).map(|_| token)
            })
    }

    pub fn source(&self) -> &'static str {
        self.supplement.as_ref().map_or("Windows Update", |r| {
            r.family.component().bundle.publisher()
        })
    }

    pub fn older_than_installed(&self, devices: &[Device]) -> bool {
        if let Some(target) = self.target_version().and_then(crate::drivers::version)
            && self
                .related(devices)
                .any(|local| crate::drivers::version(&local.version).is_some_and(|v| v > target))
        {
            return true;
        }
        let parse = |value: &str| {
            time::Date::parse(
                value,
                time::macros::format_description!("[day]/[month]/[year]"),
            )
            .ok()
        };
        let Some(date) = self.driver.as_ref().and_then(|d| parse(&d.date)) else {
            return false;
        };
        self.related(devices)
            .any(|device| parse(&device.date).is_some_and(|local| date < local))
    }

    // Only fingerprints cross the elevation boundary. Never send titles,
    // paths, free-form command fragments or local files to an elevated process.
    pub fn key(&self) -> String {
        let mut h = Sha256::new();
        let mut part = |s: &str| {
            h.update((s.len() as u64).to_le_bytes());
            h.update(s.as_bytes());
        };
        part(&self.id);
        part(&self.revision.to_string());
        part(&self.title);
        part(if self.interactive {
            "quiet-required"
        } else {
            "regular"
        });
        if let Some(r) = &self.supplement {
            part(&serde_json::to_string(r).expect("driver data"));
        }
        part(if self.optional {
            "optional"
        } else {
            "recommended"
        });
        part(if self.license.is_some() {
            "eula"
        } else {
            "accepted"
        });
        part(self.license.as_deref().unwrap_or_default());
        if let Some(d) = &self.driver {
            part(&d.vendor);
            part(&d.date);
            for (class, model, id) in d.targets() {
                part(class);
                part(model);
                part(id);
            }
        }
        format!("{:x}", h.finalize())
    }

    pub fn related<'a>(&'a self, devices: &'a [Device]) -> impl Iterator<Item = &'a Device> {
        devices.iter().filter(|dev| {
            self.driver.as_ref().is_some_and(|d| {
                d.targets().any(|(_, _, hw)| {
                    !hw.is_empty() && dev.hardware.iter().any(|id| id.eq_ignore_ascii_case(hw))
                })
            })
        })
    }
}

pub fn validate_keys(keys: &[String]) -> Result<(), String> {
    if keys.is_empty()
        || keys.len() > MAX_BATCH
        || keys
            .iter()
            .any(|key| key.len() != 64 || !key.bytes().all(|b| b.is_ascii_hexdigit()))
        || keys.iter().collect::<HashSet<_>>().len() != keys.len()
    {
        return Err("Sélection invalide ou dupliquée.".into());
    }
    Ok(())
}

#[derive(Default)]
struct Conflicts {
    devices: HashSet<(String, String)>,
    instances: HashSet<usize>,
    updates: HashSet<String>,
}

impl Conflicts {
    fn accept(&mut self, item: &Offer, devices: &[Device]) -> Result<(), &'static str> {
        let id = item.id.to_ascii_lowercase();
        if self.updates.contains(&id) {
            return Err("Plusieurs révisions du même paquet.");
        }
        if let Some(d) = &item.driver {
            let ids = d
                .targets()
                .map(|(class, _, hw)| {
                    (
                        hw.trim().to_ascii_lowercase(),
                        class.trim().to_ascii_lowercase(),
                    )
                })
                .collect::<HashSet<_>>();
            let instances = devices
                .iter()
                .enumerate()
                .filter(|(_, device)| {
                    d.targets().any(|(class, _, hw)| {
                        class.eq_ignore_ascii_case(&device.class)
                            && device.hardware.iter().any(|id| id.eq_ignore_ascii_case(hw))
                    })
                })
                .map(|(i, _)| i)
                .collect::<HashSet<_>>();
            if !self.devices.is_disjoint(&ids) || !self.instances.is_disjoint(&instances) {
                return Err("Un autre pilote est retenu pour la même classe et le même matériel.");
            }
            self.devices.extend(ids);
            self.instances.extend(instances);
        }
        self.updates.insert(id);
        Ok(())
    }
}

#[cfg(test)]
pub fn resolve(offers: &[Offer], keys: &[String]) -> Result<Vec<usize>, String> {
    resolve_for_devices(offers, keys, &[])
}

/// Only used for a single retry of a read or a download, never an install.
pub fn temporary_network(detail: &str) -> bool {
    let detail = detail.to_ascii_lowercase();
    [
        "0x80072ee7",
        "0x8024402c",
        "0x80072efd",
        "0x80072ee2",
        "0x8024401c",
    ]
    .iter()
    .any(|code| detail.contains(code))
}

/// A disappeared offer should not discard the rest of the batch. Still
/// reject duplicate or conflicting survivors through the normal resolver.
pub fn remaining_keys(offers: &[Offer], keys: &[String]) -> Result<Vec<String>, String> {
    validate_keys(keys)?;
    let catalogue: HashSet<_> = offers.iter().map(Offer::key).collect();
    Ok(keys
        .iter()
        .filter(|k| catalogue.contains(*k))
        .cloned()
        .collect())
}

pub fn resolve_for_devices(
    offers: &[Offer],
    keys: &[String],
    devices: &[Device],
) -> Result<Vec<usize>, String> {
    validate_keys(keys)?;
    let mut by_key = std::collections::HashMap::new();
    for (index, offer) in offers.iter().enumerate() {
        by_key
            .entry(offer.key())
            .and_modify(|slot| *slot = None)
            .or_insert(Some(index));
    }
    let mut conflicts = Conflicts::default();
    let mut selected = vec![];
    for key in keys {
        let Some(Some(&index)) = by_key.get(key).map(|v| v.as_ref()) else {
            return Err("Le catalogue a changé. Relancez la recherche avant d’installer.".into());
        };
        let item = &offers[index];
        if let Some(reason) = item.blocked() {
            return Err(format!("{} · {reason}", item.title));
        }
        conflicts.accept(item, devices)?;
        selected.push(index);
    }
    Ok(selected)
}

/// Reason per offer, in catalogue order. Prefer recommended offers over
/// optional alternatives; never pick a duplicate fingerprint.
pub fn exclusions(offers: &[Offer], devices: &[Device]) -> Vec<Option<String>> {
    let mut reasons = vec![None; offers.len()];
    let mut conflicts = Conflicts::default();
    let mut count = 0;
    let mut keys = std::collections::HashMap::new();
    for offer in offers {
        *keys.entry(offer.key()).or_insert(0usize) += 1;
    }
    let mut order: Vec<_> = (0..offers.len()).collect();
    order.sort_by_key(|i| {
        (
            offers[*i].optional,
            std::cmp::Reverse(
                offers[*i]
                    .target_version()
                    .and_then(crate::drivers::version),
            ),
        )
    });
    for i in order {
        let offer = &offers[i];
        let reason = if let Some(reason) = offer.blocked() {
            reason
        } else if keys[&offer.key()] != 1 {
            "Offre dupliquée dans le catalogue"
        } else if offer.older_than_installed(devices) {
            "Version ou date antérieure au pilote local · hors lot"
        } else if count == MAX_BATCH {
            "Limite de 64 atteinte · actualisez après ce lot"
        } else if let Err(reason) = conflicts.accept(offer, devices) {
            reason
        } else {
            count += 1;
            continue;
        };
        reasons[i] = Some(reason.into());
    }
    reasons
}

/// Only additional, previously unseen Windows software is covered by a
/// global batch. Do not consent to another licence or change device scope.
pub fn followup(offers: &[Offer], seen: &HashSet<String>, optional: bool) -> Vec<String> {
    let reasons = exclusions(offers, &[]);
    offers
        .iter()
        .zip(reasons)
        .filter(|(o, r)| {
            r.is_none()
                && o.driver.is_none()
                && o.license.is_none()
                && (optional || !o.optional)
                && !seen.contains(&o.id.to_lowercase())
        })
        .map(|(o, _)| o.key())
        .collect()
}

pub fn report(
    offers: &[Offer],
    devices: &[Device],
    optional: bool,
    out: &mut crate::model::ResultSet,
) {
    use crate::model::Level;
    let mut reasons = exclusions(offers, devices);
    if !optional {
        for (offer, reason) in offers.iter().zip(&mut reasons) {
            if offer.optional && reason.is_none() {
                *reason = Some("mises à jour facultatives désactivées dans Profils".into());
            }
        }
    }
    let included = reasons.iter().filter(|reason| reason.is_none()).count();
    let drivers = offers.iter().filter(|o| o.driver.is_some()).count();
    let extra = offers.iter().filter(|o| o.supplement.is_some()).count();
    out.push(
        Level::Info,
        "Windows et pilotes",
        format!(
            "{} propositions · {drivers} pilotes dont {extra} via le catalogue complémentaire · {included} dans le lot automatique.",
            offers.len()
        ),
    );
    for (offer, reason) in offers.iter().zip(reasons).take(100) {
        let kind = if offer.driver.is_some() {
            "Pilote"
        } else {
            "Windows"
        };
        let priority = if offer.optional {
            "facultative"
        } else {
            "recommandée"
        };
        let action = reason.map_or_else(
            || "dans le lot".to_owned(),
            |why| format!("hors lot : {why}"),
        );
        let title: String = offer.title.chars().take(220).collect();
        out.push(
            Level::Info,
            format!("{kind} · {title}"),
            format!(
                "{} · offre {priority} · {action}{}{}",
                offer.source(),
                if offer.interactive {
                    " · essai silencieux"
                } else {
                    ""
                },
                offer
                    .related(devices)
                    .next()
                    .map_or_else(String::new, |d| format!(" · installé : {}", d.version))
            ),
        );
    }
    if offers.len() > 100 {
        out.push(
            Level::Info,
            "Catalogue",
            "Détail limité aux 100 premières propositions.",
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn driver() -> Offer {
        Offer {
            id: "first".into(),
            revision: 3,
            title: "Intel Display".into(),
            driver: Some(Driver {
                class: "Display".into(),
                hardware: r"PCI\VEN_8086".into(),
                ..Driver::default()
            }),
            ..Offer::default()
        }
    }

    #[test]
    fn windows_followup_requires_a_new_id_and_no_new_consent() {
        let windows = |id: &str| Offer {
            id: id.into(),
            title: "Mise à jour de sécurité".into(),
            ..Default::default()
        };
        let offers = [
            windows("A"),
            windows("B"),
            Offer {
                optional: true,
                ..windows("C")
            },
            Offer {
                license: Some("Contrat".into()),
                ..windows("D")
            },
            driver(),
            Offer {
                beta: true,
                ..windows("E")
            },
        ];
        let seen = HashSet::from(["a".into()]);
        assert_eq!(followup(&offers, &seen, false), vec![offers[1].key()]);
        assert_eq!(
            followup(&offers, &seen, true),
            vec![offers[1].key(), offers[2].key()]
        );
    }

    #[test]
    fn network_last_and_stale_offers_do_not_invalidate_unrelated_updates() {
        let display = driver();
        let mut network = driver();
        network.id = "lan".into();
        network.driver.as_mut().unwrap().class = "Net".into();
        network.supplement = Some(crate::drivers::Family::Ethernet.bundled());
        assert!(network.install_order() > display.install_order());
        let keys = [network.key(), display.key()];
        let remaining = remaining_keys(std::slice::from_ref(&display), &keys).unwrap();
        assert_eq!(remaining, vec![display.key()]);
        assert!(remaining_keys(&[], &[display.key(), display.key()]).is_err());
        assert!(resolve(&[display.clone(), display], &remaining).is_err());
        assert!(temporary_network("DNS · 0x80072EE7"));
        assert!(temporary_network("0x8024402C"));
        assert!(!temporary_network("Signature invalide"));
    }

    #[test]
    fn device_guidance_distinguishes_hardware_state_and_driver_problems() {
        let mut d = Device::default();
        assert!(d.guidance().is_none());
        for code in [
            10, 12, 14, 18, 19, 22, 28, 31, 32, 37, 39, 43, 45, 48, 52, 999,
        ] {
            d.problem = Some(code);
            assert!(d.needs_attention() && d.guidance().is_some());
            assert!(d.matches(&format!("code {code}")));
        }
        d.problem = Some(22);
        assert!(d.guidance().unwrap().contains("volontaire"));
        assert!(!d.matches("code 28"));
        d.problem = Some(0);
        assert!(d.guidance().is_none());
        d.signed = Some(false);
        assert!(d.guidance().unwrap().contains("Signature"));
    }
    #[test]
    fn rejects_changed_metadata_or_license_before_download() {
        let orig = driver();
        let keys = vec![orig.key()];
        assert_eq!(
            resolve(&[Offer::default(), orig.clone()], &keys).unwrap(),
            [1]
        );
        for modified in [
            Offer {
                revision: 4,
                ..orig.clone()
            },
            Offer {
                license: Some("EULA".into()),
                ..orig.clone()
            },
            Offer {
                optional: true,
                ..orig.clone()
            },
            Offer {
                beta: true,
                ..orig.clone()
            },
            Offer {
                title: "Other".into(),
                ..orig.clone()
            },
        ] {
            assert!(resolve(&[modified], &keys).is_err());
        }
        assert!(resolve(&[], &keys).is_err());
    }

    #[test]
    fn conflicts_and_duplicates_are_rejected() {
        let first = driver();
        let second = Offer {
            id: "second".into(),
            ..first.clone()
        };
        let keys = vec![first.key(), second.key()];
        assert!(resolve(&[first, second], &keys).is_err());
        assert!(validate_keys(&["z".repeat(64)]).is_err());
        assert!(validate_keys(&["0".repeat(64); 1]).is_ok());
        assert!(validate_keys(&["0".repeat(64), "0".repeat(64)]).is_err());
        assert!(validate_keys(&[]).is_err());
    }

    #[test]
    fn secondary_driver_is_bound_to_the_offer_and_checked_for_conflicts() {
        let mut a = driver();
        let key = a.key();
        a.driver.as_mut().unwrap().additional.push(DriverTarget {
            class: "Net".into(),
            model: "Wi-Fi".into(),
            hardware: "other".into(),
        });
        assert_ne!(a.key(), key);
        assert_eq!(
            a.related(&[Device {
                hardware: vec!["OTHER".into()],
                ..Device::default()
            }])
            .count(),
            1
        );
        let b = Offer {
            id: "second".into(),
            driver: Some(Driver {
                class: "net".into(),
                hardware: "OTHER".into(),
                ..Driver::default()
            }),
            ..driver()
        };
        assert!(resolve(&[a.clone(), b.clone()], &[a.key(), b.key()]).is_err());
        a.driver.as_mut().unwrap().additional[0].class =
            "{f2e7dd72-6468-4e36-b6f1-6488f42c1b52}".into();
        assert!(a.blocked().is_some());
        assert!(resolve(&[a.clone()], &[a.key()]).is_err());
    }

    #[test]
    fn guards_do_not_depend_only_on_localized_titles() {
        for title in [
            "UEFI",
            "Mise à jour du micrologiciel",
            "BIOS",
            "Bêta",
            "Aperçu de test",
            "Preview",
        ] {
            assert!(
                Offer {
                    title: title.into(),
                    ..driver()
                }
                .blocked()
                .is_some()
            );
        }
        let mut off = driver();
        assert!(off.recommended());
        off.optional = true;
        assert!(!off.recommended());
        assert!(off.blocked().is_none());
        off.driver.as_mut().unwrap().hardware = r"UEFI\RES_DEVICE".into();
        assert!(off.blocked().is_some());
        off.driver.as_mut().unwrap().class = "Firmware".into();
        off.driver.as_mut().unwrap().hardware = "ACPI".into();
        assert!(resolve(&[off.clone()], &[off.key()]).is_err());
    }
}
