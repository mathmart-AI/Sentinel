//! Windows log metadata only. Numeric event IDs are local to the provider.
use crate::model::{Finding, FollowUp, Level, ResultSet};
use std::collections::BTreeMap;
use time::{OffsetDateTime, UtcOffset};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Channel {
    System,
    Applications,
    Security,
    Defender,
    Updates,
}

impl Channel {
    pub const ALL: [Self; 5] = [
        Self::System,
        Self::Applications,
        Self::Security,
        Self::Defender,
        Self::Updates,
    ];
    pub fn path(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Applications => "Application",
            Self::Security => "Security",
            Self::Defender => "Microsoft-Windows-Windows Defender/Operational",
            Self::Updates => "Microsoft-Windows-WindowsUpdateClient/Operational",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::System => "Système",
            Self::Applications => "Application",
            Self::Security => "Sécurité",
            Self::Defender => "Defender",
            Self::Updates => "Windows Update",
        }
    }
    pub fn filter(self) -> &'static str {
        match self {
            // An audit event can have level zero; use explicit IDs.
            Self::Security => {
                "EventID=1102 or EventID=4625 or EventID=4719 or EventID=4740 or EventID=4720 or EventID=4732"
            }
            Self::Defender => {
                "Level=1 or Level=2 or Level=3 or EventID=1002 or EventID=1116 or EventID=1117 or EventID=5001 or EventID=5010 or EventID=5012"
            }
            Self::Updates | Self::System => "Level=1 or Level=2 or Level=3",
            Self::Applications => "Level=1 or Level=2",
        }
    }
}

#[derive(Clone)]
pub struct Record {
    pub provider: String,
    pub id: u16,
    pub level: u8,
    pub when: OffsetDateTime,
}

#[derive(Default)]
struct Group {
    count: usize,
    urgent: bool,
    latest: Option<OffsetDateTime>,
}

pub const LIMIT: usize = 256;

// Query these IDs separately: a busy System log could otherwise push a
// serious disk warning out of the general 256-event sample.
pub const STORAGE_FILTER: &str =
    "(Level=1 or Level=2 or Level=3) and (EventID=7 or EventID=55 or EventID=98 or EventID=140)";

pub fn storage_clearance(events: &[Record]) -> Result<(), String> {
    for event in events {
        // NTFS 98 also describes *healthy* volumes at the information level.
        // Never block a disk on the source/ID pair alone.
        if !matches!(event.level, 1..=3) {
            continue;
        }
        if matches!(
            advice(Channel::System, &event.provider, event.id, 1),
            Some((Level::Critical, _, FollowUp::Maintenance))
        ) {
            return Err(format!(
                "Alerte de stockage récente · {} #{}. Volume concerné non identifié. Sauvegardez vos fichiers et vérifiez cet événement avant d’optimiser.",
                event.provider, event.id
            ));
        }
    }
    if events.len() > LIMIT {
        return Err("Historique des erreurs de stockage trop chargé pour être vérifié. Consultez le journal Système.".into());
    }
    Ok(())
}

pub fn routine_dcom(source: &str, id: u16) -> bool {
    id == 10016
        && (source.eq_ignore_ascii_case("Microsoft-Windows-DistributedCOM")
            || source.eq_ignore_ascii_case("DistributedCOM"))
}

#[rustfmt::skip]
fn advice(channel:Channel, source:&str, id:u16, n:usize) -> Option<(Level, &'static str, FollowUp)> {
    use FollowUp::*;
    use Level::*;
    let repeated = if n>=3 { Warning } else { Info };
    let provider=source.to_ascii_lowercase();
    let result=match (channel, provider.as_str(), id) {
        (Channel::System, "disk",7) => (Critical, "Bloc signalé défectueux. Sauvegardez vos fichiers et vérifiez le disque avant tout entretien.",Maintenance),
        (Channel::System, "disk",51|153) => (Warning, "Erreur ou nouvelle tentative d’entrée/sortie. Vérifiez le disque, sa connexion et son pilote ; sauvegardez d’abord.",Maintenance),
        (Channel::System, "disk",157) => (Warning, "Disque déconnecté de façon imprévue. Contrôlez connexion et alimentation.",Maintenance),
        (Channel::System, "ntfs"|"microsoft-windows-ntfs",55|98|140) => (Critical,"Erreur du système de fichiers. Sauvegardez avant de vérifier le volume concerné. N’optimisez pas un disque suspect.",Maintenance),
        (Channel::System, "storahci"|"stornvme"|"iastora"|"iastorac"|"storport",129) => (Warning, "Délai du contrôleur de stockage. Vérifiez sa connexion, son pilote et la santé du support.",Updates),
        (Channel::System,"microsoft-windows-kernel-power",41) | (Channel::System,"eventlog",6008) => (Warning, "Arrêt inattendu. Vérifiez les événements juste avant l’arrêt, l’alimentation et les températures. La cause n’est pas déterminée.",Reliability),
        (Channel::System,"microsoft-windows-whea-logger",1) => (Warning,"Erreur matérielle WHEA. Sauvegardez vos fichiers puis consultez le détail de cet événement. Ce numéro seul ne désigne ni un composant ni la cause d’un arrêt.",Logs),
        (Channel::System,"microsoft-windows-whea-logger",_) => (Warning,"Signal matériel WHEA. Vérifiez les détails, le refroidissement et la stabilité avec les réglages constructeur.",Logs),
        (Channel::System,_,_) if routine_dcom(source,id) => (Info,"Souvent attendu sous Windows. Sans symptôme associé, ne modifiez pas les autorisations DCOM.",Logs),
        (Channel::System,"microsoft-windows-dns-client"|"dns client events",1014) => (repeated,"Délai de résolution d’un nom réseau. Si les coupures persistent, vérifiez la connexion, le VPN et le service DNS avant tout changement.",Logs),
        (Channel::System,"microsoft-windows-tpm-wmi"|"tpm-wmi",1801) => (Warning,"Certificats de démarrage sécurisé à vérifier. Consultez Windows Update et les consignes du fabricant avant toute intervention sur le firmware. N’effacez pas le TPM.",Updates),
        (Channel::System,"microsoft-windows-wer-systemerrorreporting"|"bugcheck",1001) => (Warning,"Erreur d’arrêt Windows. Comparez les dates avec les modifications de pilotes ou de matériel.",Reliability),
        (Channel::System,"display",4101) => (Warning,"Le pilote graphique a cessé de répondre. Vérifiez les versions proposées et la stabilité de la carte.",Updates),
        (Channel::System,"service control manager",7000|7001|7009|7011|7023|7031|7034) => (repeated,"Service en erreur. Identifiez le service concerné avant d’intervenir ; vérifiez Windows si les erreurs sont répétées.",Logs),
        (Channel::Applications,"application error",1000) | (Channel::Applications,"application hang",1002) | (Channel::Applications,".net runtime",1026) => (repeated,"Application bloquée ou fermée. Identifiez-la dans l’historique de fiabilité puis vérifiez ses mises à jour.",Reliability),
        (Channel::System|Channel::Updates,"microsoft-windows-windowsupdateclient",20|25|31) => (Warning,"Échec de mise à jour signalé. Comparez avec l’historique Windows Update avant de relancer une recherche.",Updates),
        (Channel::Updates,"microsoft-windows-windowsupdateclient",_) => (repeated,"Vérifiez le détail dans l’historique Windows Update.",Updates),
        (Channel::Security,"microsoft-windows-eventlog",1102) => (Warning,"Le journal d’audit a été effacé. Vérifiez si un administrateur l’a fait volontairement.",Logs),
        (Channel::Security,"microsoft-windows-security-auditing",4625) => (if n>=10{Warning}else{Info},"Échecs d’ouverture de session. Vérifiez les tentatives et les tâches avec identifiants périmés. Ce nombre ne prouve pas une intrusion.",Logs),
        (Channel::Security,"microsoft-windows-security-auditing",4740) => (Warning,"Verrouillage de compte. Confirmez le contexte auprès du titulaire ou de l’administrateur.",Logs),
        (Channel::Security,"microsoft-windows-security-auditing",4719) => (Info,"Politique d’audit modifiée. Vérifiez les changements administratifs attendus.",Logs),
        (Channel::Security,"microsoft-windows-security-auditing",4720|4732) => (Info,"Création de compte ou ajout à un groupe local. Vérifiez que cette opération était prévue.",Logs),
        (Channel::Defender,"microsoft-windows-windows defender",1002) => (Warning,"Analyse arrêtée avant la fin. Vérifiez la dernière analyse terminée puis relancez une analyse rapide si nécessaire. Ce n’est pas une détection.",Security),
        (Channel::Defender,"microsoft-windows-windows defender",1116|1118|1119) => (Warning,"Détection ou traitement en erreur dans l’historique. Vérifiez les menaces actuelles et lancez une analyse. Cet événement ne prouve pas une infection active.",Security),
        (Channel::Defender,"microsoft-windows-windows defender",1117) => (Info,"Action antivirus enregistrée. Consultez le résultat ; une action n’implique pas que la menace soit supprimée.",Security),
        (Channel::Defender,"microsoft-windows-windows defender",5001|5010|5012) => (Warning,"Une protection a été désactivée à cette date. Vérifiez l’état actuel de Defender ou de votre antivirus.",Security),
        (Channel::Defender,"microsoft-windows-windows defender",_) => (repeated,"Vérifiez l’état actuel, les signatures et l’historique de la protection.",Security),
        _=>return None,
    };
    Some(result)
}

pub fn summarize(channel: Channel, records: &[Record], out: &mut ResultSet) {
    let mut groups = BTreeMap::<(&str, u16), Group>::new();
    for record in records.iter().take(LIMIT) {
        let group = groups.entry((&record.provider, record.id)).or_default();
        group.count += 1;
        group.urgent |= record.level == 1;
        group.latest = Some(group.latest.map_or(record.when, |dt| dt.max(record.when)));
    }
    let mut rows = Vec::new();
    for ((source, id), g) in groups {
        let (mut level, explain, action) = advice(channel, source, id, g.count).unwrap_or((
            if g.count >= 5 {
                Level::Warning
            } else {
                Level::Info
            },
            "Consultez la source et le numéro dans l’Observateur d’événements.",
            FollowUp::Logs,
        ));
        if g.urgent {
            level = level.max(Level::Warning);
        }
        let dt = g.latest.unwrap();
        let latest = UtcOffset::local_offset_at(dt)
            .map(|off| crate::dates::timestamp(dt.to_offset(off)))
            .unwrap_or_else(|_| {
                format!(
                    "{} UTC",
                    crate::dates::timestamp(dt.to_offset(UtcOffset::UTC))
                )
            });
        let item = Finding::new(
            level,
            format!("{} · {source} #{id} × {}", channel.label(), g.count),
            format!("Dernière occurrence · {latest}. {explain}"),
        )
        .suggest(action);
        rows.push(((level, g.count, dt), item));
    }
    // Rank by severity first so even a single critical event is surfaced.
    rows.sort_by_key(|(key, _)| std::cmp::Reverse(*key));
    let limited = records.len() > LIMIT;
    let extra = rows.len().saturating_sub(12);
    let status = if limited || extra > 0 {
        Level::Warning
    } else if rows.is_empty() {
        Level::Ok
    } else {
        Level::Info
    };
    let mut summary = if rows.is_empty() {
        "Aucun événement correspondant dans les données accessibles. La rétention et l’audit Windows limitent la couverture.".to_string()
    } else {
        format!(
            "{} événements retenus · {} groupes.",
            records.len().min(LIMIT),
            rows.len()
        )
    };
    if limited {
        summary.push_str(" Échantillon limité aux 256 plus récents.");
    }
    if extra > 0 {
        summary.push_str(&format!(" {extra} groupes supplémentaires non détaillés."));
    }
    out.push(status, format!("{} · 7 jours", channel.label()), summary);
    out.findings
        .extend(rows.into_iter().take(12).map(|(_, item)| item));
}

#[cfg(test)]
mod tests {
    use super::*;
    fn record(provider: &str, id: u16) -> Record {
        Record {
            provider: provider.into(),
            id,
            level: 2,
            when: OffsetDateTime::UNIX_EPOCH,
        }
    }
    #[test]
    fn storage_gate_filters_by_provider_and_refuses_incomplete_evidence() {
        for level in 0..=5 {
            let mut ntfs = record("Microsoft-Windows-Ntfs", 98);
            ntfs.level = level;
            assert_eq!(storage_clearance(&[ntfs]).is_err(), matches!(level, 1..=3));
        }
        let unrelated = record("Application", 7);
        assert!(storage_clearance(&[]).is_ok());
        assert!(storage_clearance(std::slice::from_ref(&unrelated)).is_ok());
        assert!(storage_clearance(&vec![unrelated; LIMIT + 1]).is_err());
        for (source, id) in [
            ("Disk", 7),
            ("NTFS", 55),
            ("Microsoft-Windows-Ntfs", 98),
            ("Ntfs", 140),
        ] {
            assert!(STORAGE_FILTER.contains(&format!("EventID={id}")));
            assert!(storage_clearance(&[record(source, id)]).is_err());
        }
    }
    #[test]
    fn ids_must_match_log_and_provider_and_history_does_not_assert_active_threats() {
        assert!(advice(Channel::System, "unexpected application", 7, 1).is_none());
        assert!(advice(Channel::Applications, "disk", 7, 1).is_none());
        assert_eq!(
            advice(Channel::System, "DiSk", 7, 1).unwrap().0,
            Level::Critical
        );
        for id in [1116, 1117, 1118, 1119, 5001, 5010, 5012] {
            let (level, _, action) = advice(
                Channel::Defender,
                "Microsoft-Windows-Windows Defender",
                id,
                1,
            )
            .unwrap();
            assert!(level <= Level::Warning);
            assert_eq!(action, FollowUp::Security);
        }
        let audit = "Microsoft-Windows-Security-Auditing";
        assert_eq!(
            advice(Channel::Security, audit, 4625, 9).unwrap().0,
            Level::Info
        );
        assert_eq!(
            advice(Channel::Security, audit, 4625, 10).unwrap().0,
            Level::Warning
        );
    }
    #[test]
    fn distinguish_interrupted_scan_and_hardware_signals_from_routine_dcom() {
        assert!(Channel::Defender.filter().contains("EventID=1002"));
        let scan = advice(
            Channel::Defender,
            "Microsoft-Windows-Windows Defender",
            1002,
            1,
        )
        .unwrap();
        assert_eq!((scan.0, scan.2), (Level::Warning, FollowUp::Security));
        assert!(scan.1.contains("arrêtée"));
        let hang = advice(Channel::Applications, "Application Hang", 1002, 1).unwrap();
        assert_eq!(hang.2, FollowUp::Reliability);
        assert_eq!(
            advice(
                Channel::System,
                "Microsoft-Windows-DistributedCOM",
                10016,
                50
            )
            .unwrap()
            .0,
            Level::Info
        );
        assert_eq!(
            advice(Channel::System, "Microsoft-Windows-WHEA-Logger", 1, 1)
                .unwrap()
                .0,
            Level::Warning
        );
        assert_eq!(
            advice(Channel::System, "Microsoft-Windows-TPM-WMI", 1801, 1)
                .unwrap()
                .2,
            FollowUp::Updates
        );
        assert_eq!(
            advice(Channel::System, "Microsoft-Windows-DNS-Client", 1014, 4)
                .unwrap()
                .0,
            Level::Warning
        );
    }

    #[test]
    fn cap_group_rank_and_disclose_partial_logs() {
        let mut rows = vec![record("disk", 7)];
        rows.extend((1..=15).map(|i| record("other", i)));
        rows.extend(vec![record("other", 42); LIMIT]);
        let mut out = ResultSet::default();
        summarize(Channel::System, &rows, &mut out);
        assert_eq!(out.findings.len(), 13);
        assert!(out.findings[0].detail.contains("256"));
        assert!(out.findings[0].detail.contains("non détaillés"));
        assert_eq!(out.findings[1].level, Level::Critical);
        assert!(out.findings[2].title.contains("× 240"));
        assert_eq!(out.findings[1].follow_up, Some(FollowUp::Maintenance));
    }
}

/// GetSystemTimes includes idle time in kernel. Reject inconsistent samples.
pub fn cpu(before: [u64; 3], after: [u64; 3]) -> Option<u32> {
    let [idle, kernel, user] = std::array::from_fn(|i| after[i].checked_sub(before[i]));
    let delta = kernel?.checked_add(user?)?;
    let used = delta.checked_sub(idle?)?;
    (delta != 0 && idle? <= kernel?).then(|| ((u128::from(used) * 100) / u128::from(delta)) as u32)
}

#[test]
fn processor_usage_ignores_invalid_or_zero_length_samples() {
    assert_eq!(cpu([0, 0, 0], [30, 40, 60]), Some(70));
    assert_eq!(cpu([100, 100, 100], [300, 300, 100]), Some(0));
    assert_eq!(cpu([0, 0, 0], [0, 0, 0]), None);
    assert_eq!(cpu([100, 200, 300], [99, 200, 500]), None);
    assert_eq!(cpu([0, 0, 0], [200, 100, 100]), None);
}
