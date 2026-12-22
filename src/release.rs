//! Public stable releases only. Never take a filename, host or command
//! from the network: derive the expected asset from a canonical x.y.z tag.
use serde::Deserialize;

pub const LATEST: &str = "/repos/mathmart-AI/maintenance-AI/releases/latest";
#[derive(Deserialize)]
struct GitHub {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    digest: Option<String>,
    size: u64,
    state: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub bytes: u64,
    pub sha256: String,
}

/// A failed or skipped catalogue query is not proof that Sentinel is current.
#[derive(Clone, Debug, Default)]
pub enum Lookup {
    #[default]
    Unverified,
    Current,
    Available(Release),
}

/// One opportunistic check per GUI process. Explicit searches supersede it.
/// A background reply is never an instruction to download or launch anything.
#[derive(Debug, Default, PartialEq, Eq)]
pub enum Startup {
    #[default]
    Idle,
    Checking,
    Offered,
    Offline,
}

impl Startup {
    pub fn complete(&mut self, found: Result<Option<Release>, String>) -> Option<Release> {
        if *self != Self::Checking {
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
                *self = Self::Offline;
                None
            }
        }
    }
}
impl Release {
    pub fn file(&self) -> String {
        format!("Sentinel-Setup-{}-x64.exe", self.version)
    }
    pub fn path(&self) -> String {
        format!(
            "/mathmart-AI/maintenance-AI/releases/download/v{}/{}",
            self.version,
            self.file()
        )
    }
}

fn numbers(value: &str) -> Option<[u32; 3]> {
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
    if numbers(version).ok_or("Version invalide.")?
        <= numbers(current).ok_or("Version locale invalide.")?
    {
        return Ok(None);
    }
    let mut release = Release {
        version: version.into(),
        bytes: 0,
        sha256: String::new(),
    };
    let name = release.file();
    let mut found = doc.assets.into_iter().filter(|a| a.name == name);
    let asset = found.next().ok_or("Setup x64 non publié.")?;
    if found.next().is_some()
        || asset.state != "uploaded"
        || asset.browser_download_url != format!("https://github.com{}", release.path())
        || !(100_000..=100_000_000).contains(&asset.size)
    {
        return Err("Setup non vérifiable.".into());
    }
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
        version: "5.10.0".into(),
        bytes: 2_500_000,
        sha256: "1a".repeat(32),
    };
    let asset = json!({"name":new.file(),"browser_download_url":format!("https://github.com{}",new.path()),"size":new.bytes,"state":"uploaded","digest":format!("sha256:{}",new.sha256)});
    let candidate = json!({"tag_name":"v5.10.0","prerelease":false,"draft":false,"assets":[asset]});
    let parse = |doc: &serde_json::Value| check(doc.to_string().as_bytes(), "5.9.9");
    assert_eq!(parse(&candidate), Ok(Some(new)));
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
