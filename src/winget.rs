//! Fixed WinGet commands. Text from packages is never reused as arguments.
use crate::model::{Finding, Level};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    pub unknown: bool,
    pub pinned: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            unknown: true,
            pinned: true,
        }
    }
}

impl Options {
    pub fn args(self, install: bool) -> Vec<&'static str> {
        let mut args = vec!["upgrade"];
        if install {
            args.push("--all");
        }
        if self.unknown {
            args.push("--include-unknown");
        }
        if self.pinned {
            args.push("--include-pinned");
        }
        if install {
            args.extend([
                "--accept-source-agreements",
                "--accept-package-agreements",
                "--silent",
            ]);
        }
        args.push("--disable-interactivity");
        args
    }

    pub fn community_preview(self) -> Vec<&'static str> {
        let mut args = self.args(false);
        args.extend(["--source", "winget"]);
        args
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview {
    pub version: String,
    pub packages: Vec<String>,
    pub status: Finding,
    pub can_upgrade: bool,
}

pub fn needs_agreement(code: Option<i32>) -> bool {
    matches!(code.map(|n| n as u32), Some(0x8A150041 | 0x8A150046))
}

pub fn can_upgrade(code: Option<i32>) -> bool {
    code == Some(0) || needs_agreement(code)
}

pub fn version(text: &str) -> Option<String> {
    let v = text
        .trim()
        .trim_start_matches('\u{feff}')
        .trim_start_matches('v');
    (v.len() <= 50
        && v.starts_with(|c: char| c.is_ascii_digit())
        && v.contains('.')
        && v.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b".-+".contains(&c)))
    .then(|| format!("v{v}"))
}

// Only display rows below a table divider. No reliance on translated headings,
// free-form error messages, ANSI terminal codes or localized package counts.
pub fn rows(text: &str) -> Vec<String> {
    let mut table = false;
    let mut rows = Vec::new();
    for line in text.split(['\n', '\r']).map(str::trim) {
        if line.len() >= 10 && line.bytes().all(|c| c == b'-') {
            table = true;
        } else if table && !line.is_empty() {
            let fields: Vec<_> = line.split_whitespace().collect();
            if fields.len() < 4 || !line.contains("  ") {
                table = false;
                continue;
            }
            if line.chars().any(|c| {
                c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
            }) || line.contains("://")
                || line.contains('\\')
                || line.contains('@')
            {
                continue;
            }
            rows.push(fields.join(" ").chars().take(180).collect());
            if rows.len() == 50 {
                break;
            }
        }
    }
    rows
}

pub fn outcome(code: Option<i32>, install: bool) -> (Finding, bool) {
    use Level::*;
    let (level, detail, restart) = match code.map(|c| c as u32) {
        Some(0) if install => (
            Ok,
            "Commande terminée. Actualisez pour vérifier les applications restantes.",
            false,
        ),
        Some(0) => (
            Info,
            "Recherche terminée. La liste peut dépendre des sources disponibles.",
            false,
        ),
        Some(0x8A150014 | 0x8A15002B) => (
            Info,
            "Aucune mise à jour applicable signalée par WinGet.",
            false,
        ),
        _ if !install && needs_agreement(code) => (
            Warning,
            "Une source demande votre accord. La liste est incomplète ; vous pouvez autoriser le lot à la confirmation.",
            false,
        ),
        Some(0x8A150002) => (
            Error,
            "Options non prises en charge. Actualisez « Programme d’installation d’application » dans le Microsoft Store.",
            false,
        ),
        Some(0x8A150109 | 0x8A15010A | 3010) => (
            Warning,
            "Redémarrage demandé. Contrôlez les installations après le redémarrage.",
            true,
        ),
        _ if install => (
            Error,
            "Mise à jour incomplète. Certaines applications peuvent avoir été installées. Actualisez avant de réessayer.",
            false,
        ),
        _ => (
            Warning,
            "Liste indisponible. Vérifiez la connexion et les sources WinGet.",
            false,
        ),
    };
    let code = code.map_or_else(|| "interrompu".into(), |n| format!("0x{n:08X}"));
    (
        Finding::new(level, "Applications · WinGet", format!("{detail} ({code})")),
        restart,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn search_never_installs_or_accepts_agreements() {
        let options = Options::default();
        let fallback = options.community_preview();
        assert!(fallback.ends_with(&["--source", "winget"]));
        assert!(
            !fallback
                .iter()
                .any(|arg| arg.starts_with("--accept") || *arg == "--all")
        );
        assert_eq!(
            options.args(false),
            [
                "upgrade",
                "--include-unknown",
                "--include-pinned",
                "--disable-interactivity"
            ]
        );
        assert_eq!(
            options.args(true),
            [
                "upgrade",
                "--all",
                "--include-unknown",
                "--include-pinned",
                "--accept-source-agreements",
                "--accept-package-agreements",
                "--silent",
                "--disable-interactivity"
            ]
        );
        let args = Options {
            unknown: false,
            pinned: false,
        }
        .args(true);
        assert!(args.contains(&"--all") && !args.iter().any(|s| s.contains("include-")));
        for switch in ["--force", "--allow-reboot", "--ignore-security-hash"] {
            assert!(!options.args(true).contains(&switch));
        }
    }

    #[test]
    fn missing_agreements_allow_preview_but_unidentified_failures_do_not_enable_install() {
        for code in [0x8A150041u32, 0x8A150046] {
            let code = Some(code as i32);
            assert!(needs_agreement(code) && can_upgrade(code));
            assert_eq!(outcome(code, false).0.level, Level::Warning);
            assert_eq!(outcome(code, true).0.level, Level::Error);
        }
        assert!(can_upgrade(Some(0)));
        for code in [
            None,
            Some(-1),
            Some(0x8A15002Bu32 as i32),
            Some(0x8A150002u32 as i32),
        ] {
            assert!(!can_upgrade(code));
        }
    }

    #[test]
    fn untrusted_output_is_not_logged_as_a_command_or_error() {
        assert_eq!(version("v1.13.4\r\n").as_deref(), Some("v1.13.4"));
        assert!(version("v1.2\nanother line").is_none());
        let output = "loading\rName   ID     Old New\r\n------------------------\r\nEditeur    Test.Editor  1  2 winget\r\nurl    https://site/?x=y   1  2\r\n1 mise à jour disponible.\r\n";
        assert_eq!(rows(output), ["Editeur Test.Editor 1 2 winget"]);
        assert!(rows("Secret error, no result table").is_empty());
        assert_eq!(
            outcome(Some(0x8A15002Bu32 as i32), true).0.level,
            Level::Info
        );
        assert_ne!(outcome(None, true).0.level, Level::Ok);
        assert!(outcome(Some(3010), true).1);
    }
}
