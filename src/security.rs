//! Interpret the runtime provider separately from the registry policy audit.
//! Neither absent properties nor a passive Defender validate active protection.
use crate::model::{Level, ResultSet};
use serde_json::Value;

fn property<'a>(row: &'a Value, name: &str) -> &'a Value {
    row.as_object()
        .and_then(|fields| fields.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)))
        .map_or(&Value::Null, |(_, value)| value)
}

pub fn features(out: &mut ResultSet, row: &Value) {
    for (field, title, expected) in [
        (
            "IsTamperProtected",
            "Protection contre les falsifications",
            true,
        ),
        (
            "BehaviorMonitorEnabled",
            "Surveillance des comportements",
            true,
        ),
        ("IoavProtectionEnabled", "Analyse des téléchargements", true),
        ("OnAccessProtectionEnabled", "Protection à l’accès", true),
        ("NISEnabled", "Inspection réseau", true),
        ("AMServiceEnabled", "Service antimalware", true),
        (
            "DefenderSignaturesOutOfDate",
            "Fraîcheur des signatures selon Defender",
            false,
        ),
    ] {
        let (level, desc) = match property(row, field).as_bool() {
            Some(v) if v == expected => (
                Level::Ok,
                if expected {
                    "Active selon Defender."
                } else {
                    "Définitions indiquées à jour."
                },
            ),
            Some(_) => (
                Level::Warning,
                if expected {
                    "Non active selon Defender. Consultez Sécurité Windows."
                } else {
                    "Définitions obsolètes selon Defender."
                },
            ),
            None => (
                Level::Info,
                "Indisponible sur cette version ou non communiqué.",
            ),
        };
        out.push(level, title, desc);
    }
    for (key, title) in [
        ("QuickScanOverdue", "Analyse rapide en retard"),
        ("FullScanOverdue", "Analyse complète en retard"),
    ] {
        match property(row, key).as_bool() {
            Some(true) => out.push(
                Level::Warning,
                title,
                "Defender signale un retard. Planifiez l’analyse lorsque le PC est disponible.",
            ),
            Some(false) => out.push(
                Level::Info,
                title,
                "Aucun retard signalé. Ce statut ne prouve pas l’absence de menace.",
            ),
            None => out.push(Level::Info, title, "État non communiqué."),
        }
    }
}

pub const PREFS: [&str; 8] = [
    "PUAProtection",
    "EnableControlledFolderAccess",
    "EnableNetworkProtection",
    "MAPSReporting",
    "DisableScriptScanning",
    "DisableArchiveScanning",
    "DisableBlockAtFirstSeen",
    "DisableScanningNetworkFiles",
];

pub fn preferences(out: &mut ResultSet, row: &Value) {
    for (field, title) in [
        ("PUAProtection", "Applications potentiellement indésirables"),
        (
            "EnableControlledFolderAccess",
            "Accès contrôlé aux dossiers",
        ),
        ("EnableNetworkProtection", "Protection réseau"),
        ("MAPSReporting", "Protection fournie par le cloud"),
    ] {
        let (level, desc) = match (field, property(row, field).as_u64()) {
            (_, None) => (Level::Info, "Mode de protection non communiqué."),
            ("MAPSReporting", Some(1 | 2)) => (
                Level::Info,
                "Participation configurée. Connectivité au service non vérifiée.",
            ),
            ("EnableControlledFolderAccess", Some(3)) => (
                Level::Info,
                "Blocage des modifications de secteurs du disque uniquement.",
            ),
            ("EnableControlledFolderAccess", Some(4)) => (
                Level::Info,
                "Audit des modifications de secteurs du disque uniquement.",
            ),
            ("EnableControlledFolderAccess", Some(0)) => (
                Level::Info,
                "Non configuré en blocage. Vérifiez la compatibilité des applications avant activation.",
            ),
            ("EnableNetworkProtection", Some(0)) => (
                Level::Info,
                "Désactivée. La disponibilité dépend de la configuration de Defender.",
            ),
            ("EnableNetworkProtection", Some(6)) => (Level::Info, "Mode avertissement."),
            (_, Some(0)) => (
                Level::Warning,
                "Désactivé selon le fournisseur. Vérifiez les paramètres de l’antivirus et la politique du PC.",
            ),
            (_, Some(1)) => (Level::Ok, "Blocage configuré."),
            (_, Some(2)) => (
                Level::Info,
                "Audit uniquement. Aucun blocage par cette règle.",
            ),
            (_, Some(_)) => (
                Level::Info,
                "Mode non reconnu. Vérifiez dans Sécurité Windows.",
            ),
        };
        out.push(level, title, desc);
    }
    for (field, title) in [
        ("DisableScriptScanning", "Analyse des scripts"),
        ("DisableArchiveScanning", "Analyse des archives"),
        ("DisableBlockAtFirstSeen", "Blocage à la première détection"),
        ("DisableScanningNetworkFiles", "Analyse des fichiers réseau"),
    ] {
        let (level, desc) = match property(row, field).as_bool() {
            Some(true) => (
                Level::Warning,
                "Désactivé dans les préférences Defender. Vérifiez la politique du PC.",
            ),
            Some(false) => (
                Level::Info,
                "Non désactivé dans les préférences. L’état effectif dépend des autres protections.",
            ),
            None => (Level::Info, "Préférence non communiquée."),
        };
        out.push(level, title, desc);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn provider_casing_does_not_hide_status() {
        let mut out = ResultSet::default();
        features(&mut out, &json!({"IOAVProtectionEnabled": true}));
        assert!(
            out.findings
                .iter()
                .any(|f| f.title == "Analyse des téléchargements" && f.level == Level::Ok)
        );
    }
    #[test]
    fn unavailable_defender_properties_do_not_pass() {
        let mut out = ResultSet::default();
        features(&mut out, &Value::Null);
        preferences(&mut out, &Value::Null);
        assert!(out.findings.iter().all(|f| f.level == Level::Info));
        assert_eq!(out.findings.len(), PREFS.len() + 9);
    }
    #[test]
    fn audit_modes_are_not_blocks_and_negative_options_are_inverted() {
        let mut out = ResultSet::default();
        features(
            &mut out,
            &json!({"IsTamperProtected":false,"DefenderSignaturesOutOfDate":true}),
        );
        preferences(
            &mut out,
            &json!({"PUAProtection":2,"EnableControlledFolderAccess":2,"EnableNetworkProtection":2,"DisableScriptScanning":true,"DisableArchiveScanning":false,"MAPSReporting":2}),
        );
        assert_eq!(
            out.findings
                .iter()
                .filter(|f| f.level == Level::Warning)
                .count(),
            3
        );
        assert_eq!(
            out.findings
                .iter()
                .filter(|f| f.detail.starts_with("Audit uniquement"))
                .count(),
            3
        );
        assert!(!out.findings.iter().any(|f| f.level == Level::Ok));
    }
}
