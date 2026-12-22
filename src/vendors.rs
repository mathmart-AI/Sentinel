//! Match only exact, declarative recipes. Never use an installation location,
//! UpdateInfo URL, uninstall command or switch from the registry.
use crate::{
    distribution::{App, Arch, Scope, numeric},
    winget::{Package, Preview},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Route {
    pub app: App,
    pub direct: bool,
}
impl Route {
    pub fn identity(&self) -> String {
        format!(
            "{}:{}",
            if self.direct { "direct" } else { "fallback" },
            self.app.identity()
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installed {
    pub name: String,
    pub publisher: String,
    pub product: String,
    pub version: String,
    pub arch: Arch,
    pub scope: Scope,
    pub language: Option<u16>,
}

impl Installed {
    pub fn matches(&self, a: &App) -> bool {
        let name = self.name.to_ascii_lowercase();
        let base = a.name.to_ascii_lowercase();
        let same_name = name.strip_prefix(&base).is_some_and(|suffix| {
            if suffix.is_empty() {
                return true;
            }
            let Some(mut tail) = suffix.strip_prefix(' ') else {
                return false;
            };
            for label in [
                "(64-bit x64)",
                "(64-bit)",
                "(64 bit)",
                "(x64)",
                "(64 bits)",
                "x64",
            ] {
                if let Some(head) = tail.strip_suffix(label) {
                    if self.arch != Arch::X64 {
                        return false;
                    }
                    tail = head.trim_end();
                    break;
                }
            }
            let v = tail
                .strip_prefix("version ")
                .or_else(|| tail.strip_prefix('v'))
                .unwrap_or(tail);
            tail.is_empty()
                || (numeric(v).is_some()
                    && (numeric(v) == numeric(&self.version)
                        || self
                            .version
                            .strip_prefix(v)
                            .is_some_and(|s| s.starts_with('.'))))
        });
        same_name
            && self.publisher.eq_ignore_ascii_case(&a.publisher)
            && self.product.eq_ignore_ascii_case(&a.product)
            && self.arch == a.arch
            && self.scope == a.scope
            && a.language.is_none_or(|lang| self.language == Some(lang))
            && numeric(&self.version).is_some()
    }
}

// WinRAR's translated editions can share the English PE version resource.
// Only its unambiguous language directive is relevant; never read URLs.
pub fn translation(data: &[u8]) -> Option<u16> {
    let (words, tail) = data.strip_prefix(&[255, 254])?.as_chunks::<2>();
    if !tail.is_empty() || data.len() > 1_000_000 {
        return None;
    }
    let text = String::from_utf16(
        &words
            .iter()
            .map(|w| u16::from_le_bytes(*w))
            .collect::<Vec<_>>(),
    )
    .ok()?;
    let mut names = text.lines().filter_map(|line| {
        let (key, value) = line.trim().split_once(char::is_whitespace)?;
        (key == "IDS_LANGNAME").then_some(value.trim())
    });
    let name = names.next()?;
    if names.next().is_some() {
        return None;
    }
    match name {
        "\"French\"" => Some(1036),
        "\"German\"" => Some(1031),
        "\"Italian\"" => Some(1040),
        "\"English\"" => Some(1033),
        _ => None,
    }
}

// WinGet rewrites its spinner and source download progress with CR, not
// newlines. Only discard recognizable progress before an explicit answer.
fn progress_frame(line: &str) -> bool {
    if matches!(line, "-" | "\\" | "|" | "/") {
        return true;
    }
    let Some((bar, value)) = line.split_once(char::is_whitespace) else {
        return false;
    };
    if bar.chars().count() != 30 || !bar.chars().all(|c| matches!(c, '█' | '▒')) {
        return false;
    }
    let value = value.trim();
    if let Some(percent) = value.strip_suffix('%') {
        return percent.parse::<u8>().is_ok_and(|n| n <= 100);
    }
    let quantity = |s: &str| {
        let Some((number, unit)) = s.trim().split_once(char::is_whitespace) else {
            return false;
        };
        matches!(
            unit.trim(),
            "B" | "KB" | "MB" | "GB" | "o" | "Ko" | "Mo" | "Go"
        ) && number.starts_with(|c: char| c.is_ascii_digit())
            && number
                .bytes()
                .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b','))
    };
    value
        .split_once('/')
        .is_some_and(|(a, b)| quantity(a) && quantity(b))
}

// Pin list is local to the account. Unknown translations, failures and
// partial output disable direct packages; WinGet still enforces its own pins.
pub fn unpinned(code: Option<i32>, output: &str) -> bool {
    let mut lines = output
        .split(['\r', '\n'])
        .map(|l| l.trim().trim_start_matches('\u{feff}'))
        .filter(|s| !s.is_empty());
    let last = lines.next_back();
    code == Some(0)
        && matches!(
            last,
            Some(
                "There are no pins configured."
                    | "Es sind keine Pins konfiguriert."
                    | "No hay anclajes configurados."
                    | "Aucune épingle n’est configurée."
                    | "Nessun PIN configurato."
                    | "ピンが構成されていません。"
                    | "구성된 핀이 없습니다."
                    | "Não há martcadores configurados."
                    | "Закрепления не настроены."
                    | "没有已配置包钉。"
                    | "沒有經過設定的釘選。"
                    | "Aucune épingle n'est configurée."
            )
        )
        && lines.all(progress_frame)
}

// A failure before an installer ran is different from an installer failure.
// Never replay after a cancellation, failed integrity check, refusal or success.
pub fn fallback_allowed(code: Option<i32>) -> bool {
    matches!(code.map(|n| n as u32), Some(0x80190194 | 0x8a150006))
}

pub fn enrich(view: &mut Preview, apps: &[App], installed: &[Installed], allow: bool) {
    if !allow {
        return;
    }
    for a in apps {
        let mut candidates = installed
            .iter()
            .filter(|s| s.product.eq_ignore_ascii_case(&a.product));
        let Some(local) = candidates.next() else {
            continue;
        };
        if candidates.next().is_some() || !local.matches(a) {
            continue;
        }
        let Some(current) = numeric(&local.version) else {
            continue;
        };
        let Some(target) = numeric(&a.version) else {
            continue;
        };
        let matches: Vec<_> = view
            .packages
            .iter()
            .enumerate()
            .filter(|(_, p)| p.id.eq_ignore_ascii_case(&a.id))
            .map(|(i, _)| i)
            .collect();
        if let [i] = matches.as_slice() {
            let p = &view.packages[*i];
            if p.source != "winget" || !view.selectable(p) || numeric(&p.current) != Some(current) {
                continue;
            }
            let Some(offered) = numeric(&p.available) else {
                continue;
            };
            if a.language.is_some() && target <= current && offered > current {
                // A higher international version isn't an update for this edition.
                view.packages.remove(*i);
                view.notes.push(format!(
                    "{} : pas de version plus récente dans la langue installée.",
                    a.id
                ));
                continue;
            }
            if target <= current || offered <= current {
                continue;
            }
            if target < offered && a.language.is_none() {
                continue;
            }
            let p = &mut view.packages[*i];
            // Prefer a strictly newer stable vendor release, and use only
            // the edition actually checked when the package is localized.
            let direct = target != offered || a.language.is_some();
            if direct {
                p.id = a.id.clone();
                p.source = "éditeur".into();
                p.available = a.version.clone();
            }
            p.route = Some(Route {
                app: a.clone(),
                direct,
            });
        } else if matches.is_empty()
            && target > current
            && !view.packages.iter().any(|q| {
                q.name.eq_ignore_ascii_case(&local.name)
                    || q.name.eq_ignore_ascii_case(&a.name)
                    || q.id.strip_suffix('…').is_some_and(|s| {
                        a.id.to_ascii_lowercase()
                            .starts_with(&s.to_ascii_lowercase())
                    })
            })
        {
            view.packages.push(Package {
                name: local.name.clone(),
                id: a.id.clone(),
                current: local.version.clone(),
                source: "éditeur".into(),
                available: a.version.clone(),
                route: Some(Route {
                    app: a.clone(),
                    direct: true,
                }),
            });
        }
    }
    view.can_upgrade |= view.packages.iter().any(|p| p.route.is_some());
    view.packages.sort_by_cached_key(|p| p.name.to_lowercase());
}

pub fn check_hub(preview: &mut Preview, file: &str) {
    let Some(active) = numeric(file) else {
        return;
    };
    preview.packages.retain(|p| {
        if p.source == "winget"
            && p.id.eq_ignore_ascii_case("Logitech.GHUB")
            && numeric(&p.available).is_some_and(|v| v <= active)
            && numeric(&p.current).is_some_and(|v| v < active)
        {
            preview.notes.push(format!(
                "G HUB : exécutable signé en version {file} ; entrée Windows plus ancienne ignorée."
            ));
            return false;
        }
        true
    });
}

/// A bulk refresh may discover new WinGet dependencies. It cannot grant
/// permission to a previously unseen vendor file, or change an existing plan.
#[derive(Default)]
pub struct Consent(std::collections::BTreeMap<String, String>);

impl Consent {
    pub fn from_preview(view: Option<&Preview>) -> Self {
        Self(
            view.into_iter()
                .flat_map(|v| v.packages.iter().filter(|p| v.selectable(p)))
                .filter(|p| p.route.is_some())
                .map(|p| (p.key(), p.fingerprint()))
                .collect(),
        )
    }

    pub fn allows(&self, p: &Package) -> bool {
        match self.0.get(&p.key()) {
            Some(key) => *key == p.fingerprint(),
            None => p.route.is_none(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        distribution::{Engine, Location},
        winget::{Options, outcome},
    };

    fn sample() -> (Preview, App, Installed) {
        let app = App {
            id: "e2eSoft.iVCam".into(),
            name: "iVCam".into(),
            publisher: "e2eSoft".into(),
            version: "7.4.2".into(),
            product: "iVCam_is1".into(),
            engine: Engine::Inno,
            scope: Scope::Machine,
            arch: Arch::X64,
            location: Location::Github {
                repository: 256907860,
                asset: 470110570,
            },
            bytes: 46352648,
            language: None,
            signer: "Shanghai Yitu Information Technology Co., Ltd.".into(),
            sha256: "5".repeat(64),
        };
        let local = Installed {
            name: "iVCam 7.0".into(),
            version: "7.0.4".into(),
            publisher: app.publisher.clone(),
            product: app.product.clone(),
            scope: app.scope,
            arch: app.arch,
            language: None,
        };
        let row = Package {
            name: "iVCam".into(),
            id: app.id.clone(),
            current: local.version.clone(),
            available: "7.4".into(),
            source: "winget".into(),
            route: None,
        };
        (
            Preview {
                notes: vec![],
                can_upgrade: true,
                version: "v1.30.0".into(),
                store_pending: false,
                packages: vec![row],
                status: outcome(Some(0), false).0,
            },
            app,
            local,
        )
    }

    #[test]
    fn ivcam_replaces_missing_version_without_double_install_or_reusing_hold() {
        let (mut preview, app, local) = sample();
        let original = preview.packages[0].clone();
        let mut held = crate::winget::Holds::new();
        held.insert(
            original.fingerprint(),
            crate::winget::Attempt::new(&original, Some(0x80190194u32 as i32)),
        );
        enrich(&mut preview, &[app], &[local], true);
        assert_eq!(preview.packages.len(), 1);
        let vendor = &preview.packages[0];
        assert_eq!(vendor.available, "7.4.2");
        assert!(preview.selectable(vendor) && vendor.machine());
        assert_eq!(vendor.key(), original.key());
        assert_ne!(vendor.fingerprint(), original.fingerprint());
        assert!(vendor.command(Options::default()).is_none());
        let approved = Consent::from_preview(Some(&preview));
        assert!(approved.allows(vendor));
        assert!(!approved.allows(&original));
        let mut next = vendor.clone();
        next.route.as_mut().unwrap().app.sha256 = "3".repeat(64);
        assert!(!approved.allows(&next));
        assert!(!Consent::default().allows(vendor));
        let mut passes = crate::winget::Passes::excluding(&held);
        assert_eq!(passes.next(&preview, &[]).len(), 1);
        assert!(passes.next(&preview, &[]).is_empty());
    }

    #[test]
    fn edition_pins_ambiguity_and_architecture_never_guessed() {
        let (original, mut app, local) = sample();
        app.language = Some(1036);
        for bad in [
            local.clone(),
            Installed {
                language: Some(1033),
                ..local.clone()
            },
            Installed {
                language: Some(1036),
                scope: Scope::User,
                ..local.clone()
            },
            Installed {
                language: Some(1036),
                arch: Arch::X86,
                ..local.clone()
            },
            Installed {
                language: Some(1036),
                publisher: "Different".into(),
                ..local.clone()
            },
            Installed {
                language: Some(1036),
                name: "iVCam beta".into(),
                ..local.clone()
            },
            Installed {
                language: Some(1036),
                version: "Unknown".into(),
                ..local.clone()
            },
        ] {
            let mut view = original.clone();
            enrich(&mut view, std::slice::from_ref(&app), &[bad], true);
            assert_eq!(view, original);
        }
        let good = Installed {
            language: Some(1036),
            ..local
        };
        let mut view = original.clone();
        enrich(
            &mut view,
            std::slice::from_ref(&app),
            std::slice::from_ref(&good),
            false,
        );
        assert_eq!(view, original);
        enrich(
            &mut view,
            std::slice::from_ref(&app),
            &[good.clone(), good.clone()],
            true,
        );
        assert_eq!(view, original);
        app.version = good.version.clone();
        enrich(&mut view, &[app], &[good], true);
        assert!(view.packages.is_empty());
    }

    #[test]
    fn no_duplicate_on_truncated_ids_or_another_source() {
        let (original, app, local) = sample();
        for id in ["e2eSoft.iVC…", "Store.Product"] {
            let mut view = original.clone();
            view.packages[0].id = id.into();
            let before = view.clone();
            enrich(
                &mut view,
                std::slice::from_ref(&app),
                std::slice::from_ref(&local),
                true,
            );
            assert_eq!(view, before);
        }
    }

    #[test]
    fn translation_must_be_explicit_and_unambiguous() {
        let decode = |s: &str| {
            let bytes = std::iter::once(0xfeff)
                .chain(s.encode_utf16())
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<_>>();
            translation(&bytes)
        };
        assert_eq!(decode("IDS_LANGNAME   \"French\"\r\n"), Some(1036));
        assert_eq!(decode("IDS_LANGNAME \"German\"\t "), Some(1031));
        assert_eq!(decode("IDS_LANGNAME \"Italian\""), Some(1040));
        for s in [
            "; IDS_LANGNAME \"French\"",
            "IDS_LANGNAME \"French\"\nIDS_LANGNAME \"German\"",
            "IDS_LANGNAME \"Spanish\"",
            "",
        ] {
            assert_eq!(decode(s), None);
        }
        assert!(translation(b"IDS_LANGNAME \"French\"").is_none());
    }

    #[test]
    fn do_not_confuse_channels_or_local_versions() {
        let (_, app, mut local) = sample();
        for name in ["iVCam (x64)", "iVCam 7.0.4 (64-bit)", "iVCam version 7.0.4"] {
            local.name = name.into();
            assert!(local.matches(&app));
        }
        for name in [
            "iVCam (Preview)",
            "iVCam 7.0.4 beta",
            "iVCam (x86)",
            "iVCam 7.3.2",
            "iVCam 7.0.4 Portable",
            "iVCam Viewer",
        ] {
            local.name = name.into();
            assert!(!local.matches(&app));
        }
    }

    #[test]
    fn exact_fallback_and_user_context() {
        let (mut preview, mut app, mut local) = sample();
        app.id = "Nvidia.GeForceNow".into();
        app.name = "NVIDIA GeForce NOW".into();
        local.name = app.name.clone();
        local.scope = Scope::User;
        app.scope = Scope::User;
        app.version = "2.0.91.121".into();
        preview.packages[0].available = app.version.clone();
        preview.packages[0].id = app.id.clone();
        preview.packages[0].current = "2.0.69.149".into();
        local.version = preview.packages[0].current.clone();
        enrich(&mut preview, &[app], &[local], true);
        let p = &preview.packages[0];
        assert!(!p.machine() && !p.route.as_ref().unwrap().direct);
        let args = p.command(Options::default()).unwrap();
        assert!(args.windows(2).any(|s| s == ["--scope", "user"]));
        for code in [0x80190194u32, 0x8a150006] {
            assert!(fallback_allowed(Some(code as i32)));
        }
        for code in [
            0,
            3010,
            1602,
            0x8a150011u32,
            0x8a150010,
            0x8a150068,
            0x8a150101,
        ] {
            assert!(!fallback_allowed(Some(code as i32)));
        }
        assert!(!fallback_allowed(None));
    }

    #[test]
    fn winget_first_run_progress_does_not_mask_pins_or_errors() {
        let first = concat!(
            "\r   - \r          \r\r  ███████▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒  1024 KB / 4.10 MB",
            "\r  ██████████████████████████████  4.10 MB / 4.10 MB",
            "\r  ██████████████████████████████  100%\r     \r\r   - \r  \r",
            "There are no pins configured.\r\n"
        );
        assert!(unpinned(Some(0), first));
        assert!(unpinned(
            Some(0),
            "\r - \r    \rThere are no pins configured.\r\n"
        ));
        assert!(unpinned(
            Some(0),
            "\r  ██████████████████████████████  4,10 Mo / 4,10 Mo\rAucune épingle n’est configurée.\r\n"
        ));
        for preceding in [
            "Some.App    Blocking",
            "------",
            "Failed to open source",
            "█ Header",
            "",
        ] {
            assert!(!unpinned(Some(0), &format!("{preceding}\r  - \r")));
            if !preceding.is_empty() {
                assert!(!unpinned(Some(0), &format!("{preceding}{first}")));
            }
        }
        assert!(!unpinned(Some(0), &format!("{first}Some.App")));
        assert!(!unpinned(Some(-1), first));
    }

    #[test]
    fn no_route_from_registry_alone_or_on_unknown_pin_status() {
        assert!(!unpinned(Some(0), ""));
        assert!(!unpinned(
            Some(0),
            "Pin list:\n-----\nAucune épingle n’est configurée."
        ));
        assert!(!unpinned(Some(1), "There are no pins configured."));
        assert!(unpinned(Some(0), "Aucune épingle n’est configurée.\r\n"));
        assert!(unpinned(Some(0), "Es sind keine Pins konfiguriert."));
        let (mut view, app, local) = sample();
        view.packages.clear();
        view.can_upgrade = false;
        enrich(&mut view, &[], std::slice::from_ref(&local), true);
        assert!(view.packages.is_empty());
        enrich(&mut view, &[app], &[local], true);
        assert!(view.selectable(&view.packages[0]));
    }
    #[test]
    fn hub_no_false_success_or_unrelated_suppression() {
        let (mut preview, _, _) = sample();
        preview.packages[0].id = "Logitech.GHUB".into();
        preview.packages[0].current = "2023.3.396302".into();
        preview.packages[0].available = "2026.8.1032159".into();
        for file in ["2026.8.2159.0", "unreadable", "2023.3.396302"] {
            check_hub(&mut preview, file);
            assert_eq!(preview.packages.len(), 1);
        }
        check_hub(&mut preview, "2026.8.1032159");
        assert!(preview.packages.is_empty());
    }
}
