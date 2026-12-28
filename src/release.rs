//! Public stable releases only. Never take a filename, host or command
//! from the network: derive the expected asset from a canonical x.y.z tag.
use serde::Deserialize;

// GitHub redirects the old name after a rename. Pin the repository ID for
// both metadata and downloads instead. Never follow a repository redirect.
pub const LATEST: &str = "/repositories/1309076352/releases/latest";
pub const ASSETS: &str = "/repositories/1309076352/releases/assets/";
#[derive(Deserialize)]
struct GitHub {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    id: u64,
    url: String,
    name: String,
    browser_download_url: String,
    digest: Option<String>,
    size: u64,
    state: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub asset_id: u64,
    pub version: String,
    pub bytes: u64,
    pub sha256: String,
}

// Coalesce overlapping read-only probes, without caching a previous result.
// The actual download/installation must always do its own fresh verification.
#[cfg(any(test, windows))]
pub(crate) mod probes {
    use super::Release;
    use std::sync::{Arc, Mutex, OnceLock, Weak};

    type Response = Result<Option<Release>, String>;

    #[derive(Default)]
    pub(crate) struct Probes(Mutex<Weak<OnceLock<Response>>>);

    impl Probes {
        fn join(&self) -> Arc<OnceLock<Response>> {
            let mut active = self.0.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(request) = active.upgrade() {
                return request;
            }
            let request = Arc::new(OnceLock::new());
            *active = Arc::downgrade(&request);
            request
        }

        pub(crate) fn read(&self, lookup: impl FnOnce() -> Response) -> Response {
            self.join().get_or_init(lookup).clone()
        }
    }

    #[test]
    fn overlapping_queries_share_only_the_in_flight_response() {
        let probes = Probes::default();
        let first = probes.join();
        let other = probes.join();
        assert!(Arc::ptr_eq(&first, &other));
        first.set(Err("hors ligne".into())).unwrap();
        assert_eq!(
            probes.read(|| panic!("second request")),
            Err("hors ligne".into())
        );
        drop(first);
        drop(other);
        assert_eq!(probes.read(|| Ok(None)), Ok(None));
        assert_eq!(
            probes.read(|| Err("nouvelle vérification".into())),
            Err("nouvelle vérification".into())
        );
    }
}

/// A failed or skipped catalogue query is not proof that Sentinel is current.
#[derive(Clone, Debug, Default)]
pub enum Lookup {
    #[default]
    Unverified,
    Current,
    Available(Release),
}

/// Background version check (on opening or during a long session). Explicit searches supersede it.
/// A background reply is never an instruction to download or launch anything.
#[derive(Debug, Default, PartialEq, Eq)]
pub enum Startup {
    #[default]
    Idle,
    Checking,
    Offered,
    /// Keep a verified offer visible while the next automatic check runs.
    Refreshing,
    Offline,
}

impl Startup {
    pub fn checking(&self) -> bool {
        matches!(self, Self::Checking | Self::Refreshing)
    }

    pub fn offered(&self) -> bool {
        matches!(self, Self::Offered | Self::Refreshing)
    }

    pub fn complete(&mut self, found: Result<Option<Release>, String>) -> Option<Release> {
        if !self.checking() {
            return None;
        }
        match found {
            Ok(Some(release)) => {
                *self = Self::Offered;
                Some(release)
            }
            Ok(None) => {
                *self = Self::Idle;
                None
            }
            Err(_) => {
                *self = if self.offered() {
                    Self::Offered
                } else {
                    Self::Offline
                };
                None
            }
        }
    }
}
#[test]
fn offline_refresh_retains_an_offer_but_cannot_create_one() {
    for (mut startup, expected) in [
        (Startup::Checking, Startup::Offline),
        (Startup::Refreshing, Startup::Offered),
    ] {
        assert!(startup.complete(Err("hors ligne".into())).is_none());
        assert_eq!(startup, expected);
    }
}

impl Release {
    pub fn file(&self) -> String {
        format!("Sentinel-Setup-{}-x64.exe", self.version)
    }
    pub fn path(&self) -> String {
        format!("{ASSETS}{}", self.asset_id)
    }
}

// Check the owner and consistency of the two human-readable URLs, but
// never use either of them to choose a download host, repository or path.
fn valid_source(asset: &Asset, version: &str) -> bool {
    let Some((repo, suffix)) = asset
        .browser_download_url
        .strip_prefix("https://github.com/mathmart-AI/")
        .and_then(|path| path.split_once('/'))
    else {
        return false;
    };
    asset.id != 0
        && (1..=100).contains(&repo.len())
        && !matches!(repo, "." | "..")
        && repo
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
        && suffix == format!("releases/download/v{version}/{}", asset.name)
        && asset.url
            == format!(
                "https://api.github.com/repos/mathmart-AI/{repo}/releases/assets/{}",
                asset.id
            )
}

pub(crate) fn numbers(value: &str) -> Option<[u32; 3]> {
    let mut result = [0; 3];
    let mut parts = value.split('.');
    for item in &mut result {
        let token = parts.next()?;
        *item = token.parse().ok()?;
        if item.to_string() != token {
            return None;
        }
    }
    parts.next().is_none().then_some(result)
}

pub fn check(raw: &[u8], current: &str) -> Result<Option<Release>, String> {
    let doc: GitHub = serde_json::from_slice(raw).map_err(|_| "Réponse GitHub non reconnue.")?;
    let version = doc
        .tag_name
        .strip_prefix('v')
        .ok_or("Tag de version absent.")?;
    if doc.draft || doc.prerelease {
        return Err("Version instable.".into());
    }
    // Only the local build may be a preview. An official release of the
    // same numeric version must supersede it. Remote tags stay strictly x.y.z.
    let remote = numbers(version).ok_or("Version invalide.")?;
    let (base, preview) = match current.split_once("-preview.") {
        Some((base, n)) if n.parse::<u32>().is_ok_and(|v| v > 0 && v.to_string() == n) => {
            (base, true)
        }
        _ => (current, false),
    };
    let local = numbers(base).ok_or("Version locale invalide.")?;
    if remote < local || (remote == local && !preview) {
        return Ok(None);
    }
    let mut release = Release {
        asset_id: 0,
        version: version.into(),
        bytes: 0,
        sha256: String::new(),
    };
    let name = release.file();
    let mut found = doc.assets.into_iter().filter(|a| a.name == name);
    let asset = found.next().ok_or("Setup x64 non publié.")?;
    if found.next().is_some()
        || asset.state != "uploaded"
        || !valid_source(&asset, version)
        || !(100_000..=100_000_000).contains(&asset.size)
    {
        return Err("Setup non vérifiable.".into());
    }
    release.asset_id = asset.id;
    release.bytes = asset.size;
    release.sha256 = asset
        .digest
        .as_deref()
        .and_then(|s| s.strip_prefix("sha256:"))
        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or("Empreinte GitHub indisponible.")?
        .to_ascii_lowercase();
    Ok(Some(release))
}

#[test]
fn release_checks_origin_version_digest_and_size() {
    use serde_json::json;
    let new = Release {
        asset_id: 123,
        version: "5.10.0".into(),
        bytes: 2_500_000,
        sha256: "1a".repeat(32),
    };
    assert_eq!(LATEST, "/repositories/1309076352/releases/latest");
    assert_eq!(new.path(), "/repositories/1309076352/releases/assets/123");
    let asset = json!({
        "id":123, "url":"https://api.github.com/repos/mathmart-AI/Sentinel/releases/assets/123",
        "name":new.file(),
        "browser_download_url":format!("https://github.com/mathmart-AI/Sentinel/releases/download/v5.10.0/{}",new.file()),
        "size":new.bytes,"state":"uploaded","digest":format!("sha256:{}",new.sha256)
    });
    let candidate = json!({"tag_name":"v5.10.0","prerelease":false,"draft":false,"assets":[asset]});
    let parse = |doc: &serde_json::Value| check(doc.to_string().as_bytes(), "5.9.9");
    assert_eq!(parse(&candidate), Ok(Some(new.clone())));
    assert_eq!(
        check(candidate.to_string().as_bytes(), "5.10.0-preview.1"),
        Ok(Some(new.clone()))
    );
    assert_eq!(
        check(candidate.to_string().as_bytes(), "5.11.0-preview.1"),
        Ok(None)
    );
    for invalid in [
        "5.10.0-preview.0",
        "5.10.0-preview.01",
        "5.10.0-alpha",
        "5.10.0-preview.",
    ] {
        assert!(check(candidate.to_string().as_bytes(), invalid).is_err());
    }
    let changed_name = |repo: &str| {
        let doc = candidate.to_string().replace("mathmart-AI/Sentinel/", repo);
        check(doc.as_bytes(), "5.9.9")
    };
    assert_eq!(changed_name("mathmart-AI/Next.Name-2/"), Ok(Some(new)));
    for other in [
        "other/Sentinel/",
        "mathmart-AI/../",
        "mathmart-AI/Sentinel/extra/",
        "mathmart-AI/Test?other/",
    ] {
        assert!(changed_name(other).is_err());
    }
    assert_eq!(check(candidate.to_string().as_bytes(), "5.10.0"), Ok(None));
    assert_eq!(check(candidate.to_string().as_bytes(), "6.0.0"), Ok(None));
    for (field, invalid) in [
        ("prerelease", json!(true)),
        ("draft", json!(true)),
        ("tag_name", json!("v05.10.0")),
        ("tag_name", json!("v5.10.0-alpha")),
        ("tag_name", json!("v6.2.0/..")),
    ] {
        let mut doc = candidate.clone();
        doc[field] = invalid;
        assert!(parse(&doc).is_err());
    }
    for (field, invalid) in [
        ("name", json!("other.exe")),
        (
            "url",
            json!("https://api.github.com/repos/mathmart-AI/Other/releases/assets/123"),
        ),
        ("id", json!(124)),
        ("id", json!(-1)),
        ("id", json!("123")),
        (
            "browser_download_url",
            json!("https://example.com/Setup.exe"),
        ),
        ("size", json!(1_000_000_000)),
        ("state", json!("deleted")),
        ("digest", json!(null)),
        ("digest", json!("sha256:00")),
    ] {
        let mut doc = candidate.clone();
        doc["assets"][0][field] = invalid;
        assert!(parse(&doc).is_err());
    }
    let mut duplicate = candidate.clone();
    duplicate["assets"].as_array_mut().unwrap().push(asset);
    assert!(parse(&duplicate).is_err());
}
