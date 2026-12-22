//! Fixed registry probes. A policy is evidence about its configuration,
//! not proof of the run-time state, and an absent value is not a failure.
use crate::model::{Finding, Level, ResultSet};
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Hive {
    Machine,
    User,
}

impl Hive {
    pub fn label(self) -> &'static str {
        match self {
            Self::Machine => "HKLM",
            Self::User => "HKCU",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reading {
    Value(u32),
    Missing,
    Invalid,
    Inaccessible,
}

#[derive(Clone, Copy, Debug)]
enum Check {
    /// Compare a documented binary switch with a security recommendation.
    Prefer(u32),
    /// Descriptive only: a choice, not a vulnerability.
    Toggle,
    Elevation,
    UserElevation,
    RunAsPpl,
    AutoRunMask,
    Msi,
    Service,
    Zone,
    AntivirusAttachment,
    Hags,
    NtResponse,
    Timeout,
    Rdp,
    NetworkAuth,
}

#[derive(Clone, Copy, Debug)]
pub struct Rule {
    pub hive: Hive,
    pub path: &'static str,
    pub name: &'static str,
    pub title: &'static str,
    check: Check,
    note: &'static str,
}

const UAC: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System";
const LSA: &str = r"SYSTEM\CurrentControlSet\Control\Lsa";
const SMB_SERVER: &str = r"SYSTEM\CurrentControlSet\Services\LanmanServer\Parameters";
const SMB_CLIENT: &str = r"SYSTEM\CurrentControlSet\Services\LanmanWorkstation\Parameters";
const WINRM_C: &str = r"SOFTWARE\Policies\Microsoft\Windows\WinRM\Client";
const WINRM_S: &str = r"SOFTWARE\Policies\Microsoft\Windows\WinRM\Service";
const INSTALLER: &str = r"SOFTWARE\Policies\Microsoft\Windows\Installer";
const AUTO: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\Explorer";
const ATTACHMENTS: &str = r"Software\Microsoft\Windows\CurrentVersion\Policies\Attachments";
const TERMINAL: &str = r"SYSTEM\CurrentControlSet\Control\Terminal Server";
const RDP_POL: &str = r"SOFTWARE\Policies\Microsoft\Windows NT\Terminal Services";
const UPDATE: &str = r"SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate";
pub const AUTOPLAY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\AutoplayHandlers";
pub const EXPLORER: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";

use Check::*;
use Hive::*;

const fn rule(
    hive: Hive,
    path: &'static str,
    name: &'static str,
    title: &'static str,
    check: Check,
    note: &'static str,
) -> Rule {
    Rule {
        hive,
        path,
        name,
        title,
        check,
        note,
    }
}

#[rustfmt::skip]
pub const SECURITY: &[Rule] = &[
    rule(Machine,UAC,"EnableLUA","UAC · contrôle de compte",Prefer(1),"Vérifier l’activation du contrôle de compte utilisateur."),
    rule(Machine,UAC,"ConsentPromptBehaviorAdmin","UAC · accord administrateur",Elevation,"Éviter l’élévation silencieuse."),
    rule(Machine,UAC,"ConsentPromptBehaviorUser","UAC · compte standard",UserElevation,""),
    rule(Machine,UAC,"PromptOnSecureDesktop","UAC · bureau sécurisé",Prefer(1),"Préférer les confirmations sur le bureau sécurisé."),
    rule(Machine,UAC,"EnableSecureUIAPaths","UAC · applications UIAccess",Prefer(1),"Limiter les applications UIAccess aux emplacements sécurisés."),
    rule(Machine,UAC,"EnableUIADesktopToggle","UAC · exceptions UIAccess",Prefer(0),"Limiter les exceptions au bureau sécurisé."),
    rule(Machine,UAC,"EnableInstallerDetection","UAC · détection des installations",Toggle,"Selon l’édition de Windows et les règles de déploiement."),
    rule(Machine,UAC,"FilterAdministratorToken","UAC · administrateur intégré",Toggle,"Pertinent uniquement si le compte intégré est utilisé."),
    rule(Machine,UAC,"LocalAccountTokenFilterPolicy","Accès administratif distant",Prefer(0),"Vérifier la nécessité des droits distants des comptes locaux."),
    rule(Machine,UAC,"InactivityTimeoutSecs","Session · délai de verrouillage",Timeout,"Un verrouillage par d’autres moyens reste possible."),
    rule(Machine,UAC,"DontDisplayLastUserName","Session · masquer le dernier compte",Toggle,"Option de confidentialité sur PC partagé."),
    rule(Machine,LSA,"LimitBlankPasswordUse","Comptes · mot de passe vide",Prefer(1),"Limiter ces comptes à la console locale."),
    rule(Machine,LSA,"NoLMHash","Comptes · ancien format LM",Prefer(1),"Éviter le stockage au format LM après changement de mot de passe."),
    rule(Machine,LSA,"RestrictAnonymousSAM","Comptes · énumération anonyme",Prefer(1),"Limiter l’énumération anonyme des comptes."),
    rule(Machine,LSA,"RestrictAnonymous","Comptes · accès anonyme et partages",Toggle,"Vérifier les exigences du réseau avant tout changement."),
    rule(Machine,LSA,"EveryoneIncludesAnonymous","Comptes · accès du groupe Tout le monde",Prefer(0),"Ne pas étendre ces autorisations aux connexions anonymes."),
    rule(Machine,LSA,"RunAsPPL","LSA · processus protégé",RunAsPpl,"Vérifier la protection effective dans Sécurité Windows."),
    rule(Machine,LSA,"LmCompatibilityLevel","Réseau · compatibilité de connexion",NtResponse,"Vérifier la compatibilité des équipements avec NTLMv2."),
    rule(Machine,r"SYSTEM\CurrentControlSet\Control\SecurityProviders\WDigest","UseLogonCredential","Comptes · WDigest",Prefer(0),"Vérifier la mise en mémoire des informations de connexion."),
    rule(Machine,INSTALLER,"AlwaysInstallElevated","MSI · stratégie ordinateur",Msi,"Réexaminer les stratégies Windows Installer."),
    rule(User,INSTALLER,"AlwaysInstallElevated","MSI · stratégie utilisateur",Msi,"La règle ordinateur est également requise."),
    rule(Machine,SMB_SERVER,"SMB1","Partages · serveur SMB 1",Prefer(0),"Vérifier le composant SMB 1 dans les fonctionnalités Windows."),
    rule(Machine,r"SYSTEM\CurrentControlSet\Services\mrxsmb10","Start","Partages · pilote client SMB 1",Service,"Vérifier les appareils anciens avant toute modification."),
    rule(Machine,SMB_SERVER,"RequireSecuritySignature","Partages · signature SMB entrante",Prefer(1),"Exigence non configurée ici. Vérifier la stratégie SMB effective."),
    rule(Machine,SMB_CLIENT,"RequireSecuritySignature","Partages · signature SMB sortante",Prefer(1),"Vérifier la politique et la compatibilité du NAS."),
    rule(Machine,SMB_SERVER,"RestrictNullSessAccess","Partages · sessions anonymes",Prefer(1),"Restreindre les sessions anonymes."),
    rule(Machine,r"SOFTWARE\Policies\Microsoft\Windows\LanmanWorkstation","AllowInsecureGuestAuth","Partages · invité non sécurisé",Prefer(0),"Préférer les partages authentifiés."),
    rule(Machine,r"SOFTWARE\Policies\Microsoft\Windows NT\DNSClient","EnableMulticast","Résolution locale · LLMNR",Prefer(0),"Vérifier le besoin de découverte locale sur ce réseau."),
    rule(Machine,WINRM_C,"AllowBasic","WinRM · authentification de base client",Prefer(0),"Vérifier la méthode d’authentification distante."),
    rule(Machine,WINRM_S,"AllowBasic","WinRM · authentification de base service",Prefer(0),"Vérifier la méthode d’authentification distante."),
    rule(Machine,WINRM_C,"AllowUnencryptedTraffic","WinRM · trafic non chiffré client",Prefer(0),"Exiger une protection des échanges."),
    rule(Machine,WINRM_S,"AllowUnencryptedTraffic","WinRM · trafic non chiffré service",Prefer(0),"Exiger une protection des échanges."),
    rule(Machine,WINRM_S,"AllowAutoConfig","WinRM · gestion à distance",Toggle,"La stratégie ne permet pas de déduire l’exposition réseau."),
    rule(Machine,WINRM_S,"AllowCredSSP","WinRM · délégation service",Toggle,"Vérifier si la délégation est nécessaire."),
    rule(Machine,WINRM_C,"AllowCredSSP","WinRM · délégation client",Toggle,"Vérifier si la délégation est nécessaire."),
    rule(Machine,TERMINAL,"fDenyTSConnections","Bureau à distance · réglage local",Rdp,"La stratégie ordinateur est prioritaire."),
    rule(Machine,RDP_POL,"fDenyTSConnections","Bureau à distance · stratégie",Rdp,"Ne prouve pas une exposition sur Internet."),
    rule(Machine,RDP_POL,"UserAuthentication","Bureau à distance · stratégie NLA",NetworkAuth,"La connexion peut être désactivée."),
    rule(Machine,r"SYSTEM\CurrentControlSet\Control\Terminal Server\WinStations\RDP-Tcp","UserAuthentication","Bureau à distance · NLA locale",NetworkAuth,"La stratégie ordinateur est prioritaire."),
    rule(Machine,RDP_POL,"DisablePasswordSaving","Bureau à distance · ne pas enregistrer les mots de passe",Toggle,""),
    rule(Machine,r"SOFTWARE\Policies\Microsoft\Windows\System","EnableSmartScreen","SmartScreen · stratégie Explorateur",Prefer(1),"Vérifier la protection fondée sur la réputation."),
    rule(User,ATTACHMENTS,"SaveZoneInformation","Téléchargements · marquage d’origine",Zone,"Conserver les informations de provenance des fichiers."),
    rule(User,ATTACHMENTS,"ScanWithAntiVirus","Pièces jointes · notification antivirus",AntivirusAttachment,"Ne décrit pas l’état de l’antivirus."),
    rule(Machine,AUTO,"NoDriveTypeAutoRun","Supports · lecture automatique ordinateur",AutoRunMask,""),
    rule(User,AUTO,"NoDriveTypeAutoRun","Supports · lecture automatique utilisateur",AutoRunMask,""),
    rule(Machine,AUTO,"NoAutorun","Supports · bloquer les commandes AutoRun",Prefer(1),"Examiner la politique de lecture automatique."),
    rule(Machine,r"SOFTWARE\Policies\Microsoft\Windows\Explorer","NoAutoplayfornonVolume","Supports · bloquer la lecture des périphériques sans volume",Toggle,""),
    rule(User,AUTOPLAY,"DisableAutoplay","Supports · lecture automatique du compte",Prefer(1),"Désactivation proposée dans les corrections du compte."),
    rule(User,EXPLORER,"HideFileExt","Explorateur · extensions masquées",Prefer(0),"Afficher les extensions pour identifier le type réel des fichiers."),
    rule(Machine,r"SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU","NoAutoUpdate","Windows Update · mises à jour automatiques bloquées",Prefer(0),"Vérifier la gestion des correctifs Windows."),
    rule(Machine,UPDATE,"ExcludeWUDriversInQualityUpdate","Windows Update · exclusion des pilotes",Toggle,"Peut expliquer l’absence de certains pilotes."),
    rule(Machine,UPDATE,"DoNotConnectToWindowsUpdateInternetLocations","Windows Update · accès public bloqué",Toggle,"Une source de mises à jour d’entreprise peut être prévue."),
    rule(Machine,r"SOFTWARE\Policies\Microsoft\Windows\SystemRestore","DisableSR","Restauration système · désactivation par stratégie",Prefer(0),"Vérifier la protection du système avant un pilote."),
];

#[rustfmt::skip]
pub const TUNING: &[Rule] = &[
    rule(User,r"Software\Microsoft\GameBar","AutoGameModeEnabled","Jeux · mode Jeu",Toggle,"Se modifie dans Profils."),
    rule(User,r"Software\Microsoft\Windows\CurrentVersion\GameDVR","AppCaptureEnabled","Jeux · capture Xbox",Toggle,"Choisir Jeu + capture pour conserver les préférences."),
    rule(User,r"System\GameConfigStore","GameDVR_Enabled","Jeux · enregistrement Game DVR",Toggle,"Désactivable avec le profil Jeu."),
    rule(User,r"Software\Microsoft\Windows\CurrentVersion\GameDVR","HistoricalCaptureEnabled","Jeux · enregistrement en arrière-plan",Toggle,"À vérifier si des saccades surviennent pendant les captures."),
    rule(Machine,r"SOFTWARE\Policies\Microsoft\Windows\GameDVR","AllowGameDVR","Jeux · autorisation de capture par stratégie",Toggle,"La stratégie peut primer sur les choix du compte."),
    rule(Machine,r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers","HwSchMode","Graphiques · planification GPU",Hags,"Confirmer la compatibilité dans les paramètres graphiques."),
    rule(User,r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize","EnableTransparency","Interface · transparence",Toggle,"Le profil Autonomie peut la désactiver."),
    rule(Machine,r"SYSTEM\CurrentControlSet\Control\Session Manager\Power","HiberbootEnabled","Alimentation · démarrage rapide",Toggle,"Dépend de la veille prolongée. Un redémarrage complet peut aider après une mise à jour."),
    rule(Machine,r"SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management","ClearPageFileAtShutdown","Mémoire · vider le fichier d’échange à l’arrêt",Toggle,"Peut allonger l’arrêt. Respecter les règles de confidentialité."),
    rule(Machine,r"SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management","DisablePagingExecutive","Mémoire · pagination du noyau désactivée",Toggle,"Ne pas modifier sans diagnostic précis."),
    rule(Machine,r"SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management","LargeSystemCache","Mémoire · cache système étendu",Toggle,"Aucun gain universel pour les jeux."),
    rule(Machine,r"SOFTWARE\Policies\Microsoft\Windows\StorageSense","AllowStorageSenseGlobal","Stockage · assistant autorisé par stratégie",Toggle,"Vérifier les délais de nettoyage dans Windows."),
];

fn render_value(check: Check, v: u32) -> (Level, String) {
    use Level::*;
    let (level, meaning) = match check {
        Prefer(want) if v <= 1 => {
            if v == want {
                return (Ok, format!("Valeur attendue · {v}."));
            }
            return (Warning, format!("Valeur · {v} ; recommandée · {want}."));
        }
        Toggle if v == 0 => (Info, "Désactivé"),
        Toggle if v == 1 => (Info, "Activé"),
        Elevation if v == 0 => (Critical, "Élévation sans confirmation"),
        Elevation if (1..=5).contains(&v) => {
            (Ok, "Confirmation ou identifiants selon l’application")
        }
        UserElevation if v == 0 => (Info, "Élévation refusée automatiquement"),
        UserElevation if v == 1 || v == 3 => (Info, "Identifiants demandés"),
        Msi if v == 0 => (Ok, "Installation élevée non demandée"),
        Msi if v == 1 => (Warning, "Installation élevée demandée dans cette stratégie"),
        Rdp if v == 0 => (Info, "Connexions autorisées par ce réglage"),
        Rdp if v == 1 => (Info, "Connexions refusées par ce réglage"),
        NetworkAuth if v == 0 => (Info, "NLA non exigée par ce réglage"),
        NetworkAuth if v == 1 => (Info, "NLA exigée par ce réglage"),
        AutoRunMask if v == 255 => (Ok, "Tous les types de lecteurs sont exclus"),
        AutoRunMask if v < 255 => (Info, "Tous les types ne sont pas exclus par ce masque"),
        RunAsPpl if v == 1 || v == 2 => (
            Info,
            "Protection demandée ; activation effective non vérifiée",
        ),
        RunAsPpl if v == 0 => (Warning, "Protection non demandée ici"),
        NtResponse if v < 3 => (Warning, "Compatibilité avec d’anciens protocoles"),
        NtResponse if v <= 5 => (Ok, "Réponses NTLMv2 demandées"),
        Service if v == 4 => (Ok, "Démarrage désactivé"),
        Service if v < 4 => (Info, "Démarrage possible ; composant actif non confirmé"),
        Zone if v == 1 => (Warning, "Conservation de la zone désactivée"),
        Zone if v == 2 => (Ok, "Conservation de la zone demandée"),
        AntivirusAttachment if v == 3 => (Info, "Notification demandée"),
        AntivirusAttachment if v == 1 || v == 2 => (Info, "Vérifier la politique de notification"),
        Hags if v == 0 => (Info, "Choix par défaut"),
        Hags if v == 1 => (Info, "Désactivation demandée"),
        Hags if v == 2 => (Info, "Activation demandée"),
        Timeout if v == 0 => (Info, "Aucun délai configuré par ce réglage"),
        Timeout if v <= 599940 => return (Info, format!("Verrouillage après {v} secondes.")),
        _ => (Warning, "Valeur non reconnue ; interprétation impossible"),
    };
    (level, format!("{meaning} · {v}."))
}

impl Rule {
    pub fn finding(self, reading: Reading) -> Finding {
        let (level, message) = match reading {
            Reading::Missing => (
                Level::Info,
                "Non défini ici. Valeur effective non déduite.".to_string(),
            ),
            Reading::Invalid => (
                Level::Warning,
                "Type ou longueur inattendus ; DWORD requis.".to_string(),
            ),
            Reading::Inaccessible => (
                Level::Error,
                "Lecture impossible. État inconnu.".to_string(),
            ),
            Reading::Value(v) => render_value(self.check, v),
        };
        let note = if level == Level::Ok || !matches!(reading, Reading::Value(_)) {
            ""
        } else {
            self.note
        };
        Finding::new(
            level,
            self.title,
            format!(
                "{message} {note}\n{}\\{} · {}",
                self.hive.label(),
                self.path,
                self.name
            ),
        )
    }
}

pub fn inspect(rules: &[Rule], read: impl Fn(&Rule) -> Reading) -> Vec<Finding> {
    let mut readings = BTreeMap::new();
    let mut findings = Vec::new();
    for rule in rules {
        let value = read(rule);
        readings.insert((rule.hive, rule.path, rule.name), value);
        findings.push(rule.finding(value));
    }
    let get = |hive, key, name| {
        readings
            .get(&(hive, key, name))
            .copied()
            .unwrap_or(Reading::Missing)
    };
    if get(Machine, INSTALLER, "AlwaysInstallElevated") == Reading::Value(1)
        && get(User, INSTALLER, "AlwaysInstallElevated") == Reading::Value(1)
    {
        findings.push(Finding::new(Level::Critical, "Windows Installer · élévation conjointe",
            "Les stratégies du PC et de ce compte demandent une installation élevée. Faites corriger les deux stratégies par l’administrateur."));
    }
    let effective = |name, local| match get(Machine, RDP_POL, name) {
        Reading::Missing => get(Machine, local, name),
        policy => policy,
    };
    if effective("fDenyTSConnections", TERMINAL) == Reading::Value(0) {
        let state = effective(
            "UserAuthentication",
            r"SYSTEM\CurrentControlSet\Control\Terminal Server\WinStations\RDP-Tcp",
        );
        let (level, msg) = match state {
            Reading::Value(1) => (
                Level::Info,
                "Connexions autorisées avec authentification NLA exigée.",
            ),
            Reading::Value(0) => (
                Level::Warning,
                "Connexions autorisées sans NLA exigée. Activez-la si vous utilisez le Bureau à distance.",
            ),
            _ => (
                Level::Warning,
                "Connexions autorisées, exigence NLA non vérifiable.",
            ),
        };
        findings.push(Finding::new(
            level,
            "Bureau à distance · synthèse des règles",
            msg,
        ));
    }
    findings.sort_by_key(|item| std::cmp::Reverse(item.level));
    findings
}

pub fn registry(out: &mut ResultSet, read: impl Fn(&Rule) -> Reading) {
    out.findings.extend(inspect(SECURITY, read));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn registry_specs_are_distinct_and_never_treat_missing_data_as_validation() {
        let mut keys = BTreeSet::new();
        for r in SECURITY.iter().chain(TUNING) {
            assert!(keys.insert((r.hive, r.path.to_lowercase(), r.name.to_lowercase())));
            assert_eq!(r.finding(Reading::Missing).level, Level::Info);
            assert_eq!(r.finding(Reading::Invalid).level, Level::Warning);
            assert_eq!(r.finding(Reading::Inaccessible).level, Level::Error);
            assert_ne!(r.finding(Reading::Value(u32::MAX)).level, Level::Ok);
            assert!(!r.name.is_empty() && !r.path.is_empty());
        }
        assert!(SECURITY.len() >= 50 && TUNING.len() >= 10);
    }

    #[test]
    fn msi_is_not_reported_as_a_combined_issue_without_both_settings() {
        for (a, b, critical) in [(1, 0, false), (0, 1, false), (1, 1, true), (0, 0, false)] {
            let findings = inspect(SECURITY, |r| {
                if r.name == "AlwaysInstallElevated" {
                    Reading::Value(if r.hive == Machine { a } else { b })
                } else {
                    Reading::Missing
                }
            });
            assert_eq!(findings[0].level == Level::Critical, critical);
        }
    }

    #[test]
    fn rdp_does_not_ignore_policy_or_assume_an_unreadable_policy_is_absent() {
        for (rdp, warn) in [
            (Reading::Value(1), false),
            (Reading::Missing, true),
            (Reading::Inaccessible, false),
        ] {
            let findings = inspect(SECURITY, |r| match r.name {
                "fDenyTSConnections" if r.path == RDP_POL => rdp,
                "fDenyTSConnections" | "UserAuthentication" => Reading::Value(0),
                _ => Reading::Missing,
            });
            assert_eq!(
                findings
                    .iter()
                    .any(|f| f.title.contains("synthèse") && f.level == Level::Warning),
                warn
            );
        }
    }
}
