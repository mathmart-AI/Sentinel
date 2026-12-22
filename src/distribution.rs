//! Public, signed update data. Nothing here is an installer command.
//! The wire format is "SENTINEL-1 <hex signature>\n" + the exact UTF-8 JSON.
//! Check the bytes before parsing, and reject unknown fields and old versions.
use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::Path;

pub const PERIOD: i64 = 6 * 3600;
const VALIDITY: i64 = 3 * 24 * 3600;
pub const LIMIT: u64 = 2 * 1024 * 1024;
const PUBLIC_KEY: &str = include_str!("../catalog/public-key.hex");
pub const HOST: &str = "raw.githubusercontent.com";
pub const PATH: &str = "/mathmart-AI/Sentinel/catalog-v1/sentinel.v1";

/// Evaluate wall time so waking after sleep doesn't postpone a refresh.
/// A manual scan may reuse a very recent in-flight result.
pub fn due(now: i64, last: i64, failed: bool, expires: Option<i64>, manual: bool) -> bool {
    let interval = if manual {
        30
    } else if failed {
        900
    } else {
        PERIOD
    };
    last == 0
        || last > now
        || now.saturating_sub(last) >= interval
        || (!failed && expires.is_some_and(|end| end <= now))
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Index {
    schema: u32,
    pub issued: i64,
    pub expires: i64,
    pub apps: Vec<App>,
    pub drivers: Vec<crate::drivers::Record>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct App {
    pub id: String,
    pub version: String,
    pub name: String,
    pub publisher: String,
    pub product: String,
    pub scope: Scope,
    pub arch: Arch,
    pub language: Option<u16>,
    pub engine: Engine,
    pub signer: String,
    pub location: Location,
    pub bytes: u64,
    pub sha256: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    User,
    Machine,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Arch {
    X64,
    X86,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Engine {
    Inno,
    Winrar,
    Geforce,
    Nullsoft,
}

// A numeric GitHub project/asset pair has only one allowed redirect. For
// other providers, only fixed HTTPS origins and non-redirecting paths.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "site", rename_all = "snake_case", deny_unknown_fields)]
pub enum Location {
    Github { repository: u64, asset: u64 },
    Rarlab { path: String },
    Nvidia { path: String },
}

impl Location {
    pub fn endpoint(&self) -> (&'static str, String) {
        match self {
            Self::Github { repository, asset } => (
                "api.github.com",
                format!("/repositories/{repository}/releases/assets/{asset}"),
            ),
            Self::Rarlab { path } => ("www.rarlab.com", path.clone()),
            Self::Nvidia { path } => ("ota-downloads.nvidia.com", path.clone()),
        }
    }
}

pub fn safe_path(path: &str) -> bool {
    path.len() < 450
        && path.starts_with('/')
        && !path.contains("..")
        && !path.contains("//")
        && path
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"/_-+.".contains(&c))
}

pub fn numeric(s: &str) -> Option<[u32; 5]> {
    let mut values = [0; 5];
    if s.len() > 55 || !s.contains('.') {
        return None;
    }
    for (i, p) in s.split('.').enumerate() {
        if p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *values.get_mut(i)? = p.parse().ok()?;
    }
    Some(values)
}

pub fn digest(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

impl App {
    fn valid(&self) -> bool {
        let clean = |s: &str| {
            !s.is_empty()
                && s.len() <= 150
                && s == s.trim()
                && s.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b" .,_()-+{}&'".contains(&c))
        };
        let path = self.location.endpoint().1;
        let allowed = match (&self.location, self.engine) {
            (Location::Github { repository, asset }, Engine::Inno | Engine::Nullsoft) => {
                *repository > 0
                    && *asset > 0
                    && *repository != 1309076352
                    && self.scope == Scope::Machine
                    && self.arch == Arch::X64
                    && self.language.is_none()
            }
            (Location::Rarlab { .. }, Engine::Winrar) => {
                self.scope == Scope::Machine
                    && self.arch == Arch::X64
                    && self.language.is_some()
                    && self.signer == "win.rar GmbH"
                    && path.starts_with("/rar/winrar-x64-")
                    && path.ends_with(".exe")
            }
            (Location::Nvidia { .. }, Engine::Geforce) => {
                self.scope == Scope::User
                    && self.arch == Arch::X64
                    && self.signer == "NVIDIA Corporation"
                    && path.starts_with("/ota/GeForceNOW-release_")
                    && path.ends_with(".exe")
            }
            _ => false,
        };
        allowed
            && safe_path(&path)
            && numeric(&self.version).is_some()
            && self.id.contains('.')
            && self.id.len() <= 150
            && self.id.as_bytes()[0].is_ascii_alphanumeric()
            && self
                .id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-+".contains(&c))
            && !self.id.contains("..")
            && [&self.name, &self.publisher, &self.signer, &self.product]
                .into_iter()
                .all(|s| clean(s))
            && (32768..=600_000_000).contains(&self.bytes)
            && digest(&self.sha256)
    }

    pub fn identity(&self) -> String {
        format!(
            "{:x}",
            Sha256::digest(serde_json::to_vec(self).expect("data fields"))
        )
    }
}

fn hex<const N: usize>(s: &str) -> Result<[u8; N], String> {
    let mut result = [0; N];
    if s.len() != N * 2 || !s.is_ascii() {
        return Err("Signature mal formée.".into());
    }
    for (i, b) in result.iter_mut().enumerate() {
        *b = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).map_err(|_| "Signature illisible.")?;
    }
    Ok(result)
}

impl Index {
    pub fn parse(bytes: &[u8], now: i64) -> Result<Self, String> {
        Self::verify(bytes, now, PUBLIC_KEY.trim())
    }

    fn verify(bytes: &[u8], now: i64, key: &str) -> Result<Self, String> {
        const PREFIX: &[u8] = b"SENTINEL-1 ";
        if bytes.len() as u64 > LIMIT
            || !bytes.starts_with(PREFIX)
            || bytes.get(PREFIX.len() + 128) != Some(&b'\n')
        {
            return Err("Format du catalogue refusé.".into());
        }
        let signature = std::str::from_utf8(&bytes[PREFIX.len()..PREFIX.len() + 128])
            .map_err(|_| "Signature illisible.")?;
        let body = &bytes[PREFIX.len() + 129..];
        let public =
            VerifyingKey::from_bytes(&hex(key)?).map_err(|_| "Clé du catalogue indisponible.")?;
        public
            .verify_strict(body, &Signature::from_bytes(&hex(signature)?))
            .map_err(|_| "Signature du catalogue refusée.")?;
        Self::validate(body, now)
    }
    fn validate(body: &[u8], now: i64) -> Result<Self, String> {
        let index: Index =
            serde_json::from_slice(body).map_err(|_| "Données du catalogue invalides.")?;
        if index.schema != 1
            || index.issued < 1_797_000_000
            || index.issued > now.saturating_add(300)
            || index.expires <= now
            || index.expires <= index.issued
            || index.expires.saturating_sub(index.issued) > VALIDITY
        {
            return Err("Catalogue périmé, horloge incorrecte ou format inconnu.".into());
        }
        let mut items = std::collections::BTreeSet::new();
        if index.apps.is_empty()
            || index.drivers.is_empty()
            || index.apps.len() > 1024
            || index.apps.iter().any(|a| {
                !a.valid()
                    || !items.insert((
                        a.id.to_ascii_lowercase(),
                        a.language,
                        a.arch as u8,
                        a.scope as u8,
                    ))
            })
            || !crate::drivers::valid_records(&index.drivers)
        {
            return Err("Fiche absente, invalide ou ambiguë dans le catalogue.".into());
        }
        Ok(index)
    }
}

pub fn read(path: &Path) -> Result<Vec<u8>, String> {
    let error = "Cache du catalogue inaccessible.";
    let meta = std::fs::symlink_metadata(path).map_err(|_| error)?;
    if !meta.is_file() || meta.len() > LIMIT || crate::cleanup::is_link(&meta) {
        return Err(error.into());
    }
    let mut buffer = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(LIMIT + 1).read_to_end(&mut buffer))
        .map_err(|_| error)?;
    Ok(buffer)
}

pub fn store(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let parent = path.parent().ok_or(std::io::ErrorKind::InvalidInput)?;
    std::fs::create_dir_all(parent)?;
    if crate::cleanup::is_link(&std::fs::symlink_metadata(parent)?) {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    temp.persist(path)?;
    Ok(())
}

pub fn github_asset(path: &str) -> Option<u64> {
    let (repo, asset) = path
        .strip_prefix("/repositories/")?
        .split_once("/releases/assets/")?;
    let number = |s: &str| {
        s.parse::<u64>()
            .ok()
            .filter(|n| *n != 0 && n.to_string() == s)
    };
    number(asset)?;
    number(repo)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    use serde_json::json;

    const NOW: i64 = 1_798_000_000;
    #[test]
    fn refresh_every_six_hours_after_sleep_or_on_request() {
        let last = NOW;
        let tick =
            |delta, failed, manual| due(last + delta, last, failed, Some(last + VALIDITY), manual);
        assert!(due(last, 0, false, None, false));
        assert!(!tick(21599, false, false));
        assert!(tick(21600, false, false));
        assert!(tick(7 * 3600, false, false));
        assert!(tick(-600, false, false));
        assert!(!tick(899, true, false));
        assert!(tick(900, true, false));
        assert!(!tick(29, false, true));
        assert!(tick(30, false, true));
        assert!(due(last + 59, last, false, Some(last + 59), false));
        assert!(!due(last + 59, last, true, Some(last + 59), false));
    }
    fn payload() -> serde_json::Value {
        let drivers: Vec<crate::drivers::Record> =
            serde_json::from_str(include_str!("../catalog/drivers.json")).unwrap();
        let mut apps: Vec<serde_json::Value> =
            serde_json::from_str(include_str!("../catalog/apps.json")).unwrap();
        let mut app = apps.remove(0);
        app.as_object_mut().unwrap().remove("rule");
        app["version"] = json!("7.4.2");
        app["bytes"] = json!(46352648);
        app["sha256"] = json!("a".repeat(64));
        app["location"] = json!({"site":"github","repository":256907860,"asset":470110570});
        json!({"schema":1,"issued":NOW,"expires":NOW+VALIDITY,"apps":[app],"drivers":drivers})
    }

    fn envelope(payload: &serde_json::Value) -> (Vec<u8>, String) {
        // Ephemeral test-only key. Production verification never accepts it.
        let key = SigningKey::from_bytes(&[42; 32]);
        let encode = |b: &[u8]| b.iter().map(|n| format!("{n:02x}")).collect::<String>();
        let text = serde_json::to_string(payload).unwrap();
        let sig = key.sign(text.as_bytes());
        let signed = format!("SENTINEL-1 {}\n{text}", encode(&sig.to_bytes()));
        (signed.into_bytes(), encode(key.verifying_key().as_bytes()))
    }

    #[test]
    fn exact_signature_time_limits_and_cache_bytes() {
        let (buf, key) = envelope(&payload());
        let index = Index::verify(&buf, NOW, &key).unwrap();
        assert_eq!(index.drivers.len(), 8);
        assert!(Index::parse(&buf, NOW).is_err());
        assert!(Index::verify(&buf, NOW - 301, &key).is_err());
        assert!(Index::verify(&buf, NOW + VALIDITY, &key).is_err());
        assert!(Index::verify(&buf, NOW + VALIDITY - 1, &key).is_ok());
        for i in [0, 11, 139, 145, buf.len() - 1] {
            let mut changed = buf.clone();
            changed[i] ^= 1;
            assert!(Index::verify(&changed, NOW, &key).is_err());
        }
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("catalog");
        store(&file, b"broken").unwrap();
        assert!(Index::parse(&read(&file).unwrap(), NOW).is_err());
        store(&file, &buf).unwrap();
        assert_eq!(read(&file).unwrap(), buf);
        assert!(Index::verify(&buf[..100], NOW, &key).is_err());
        assert!(Index::verify(&vec![0; LIMIT as usize + 1], NOW, &key).is_err());
    }

    #[test]
    fn even_signed_unexpected_recipes_are_rejected() {
        let base = payload();
        let fails = |p: serde_json::Value| {
            let (buf, key) = envelope(&p);
            assert!(Index::verify(&buf, NOW, &key).is_err());
        };
        let mut v = base.clone();
        v["apps"][0]["args"] = json!("/anything");
        fails(v);
        let mut v = base.clone();
        v["apps"][0]["engine"] = json!("script");
        fails(v);
        let mut v = base.clone();
        v["apps"][0]["location"]["repository"] = json!(0);
        fails(v);
        let mut v = base.clone();
        v["apps"][0]["product"] = json!(r"..\Bad");
        fails(v);
        let mut v = base.clone();
        v["apps"][0]["bytes"] = json!(0);
        fails(v);
        let mut v = base.clone();
        v["apps"][0]["sha256"] = json!("00");
        fails(v);
        let mut v = base.clone();
        v["apps"]
            .as_array_mut()
            .unwrap()
            .push(base["apps"][0].clone());
        fails(v);
        let mut v = base.clone();
        v["expires"] = json!(NOW + VALIDITY + 1);
        fails(v);
        let mut v = base.clone();
        v["drivers"][0]["path"] = json!("//other.org/file.zip");
        fails(v);
        let mut v = base.clone();
        v["drivers"][0]["version"] = json!("1.2.3.4");
        fails(v);
        let mut v = base.clone();
        v["drivers"][1]["models"] = json!([r"PCI\VEN_8086&DEV_2526"]);
        fails(v);
        let mut v = base.clone();
        v["schema"] = json!(2);
        fails(v);
    }

    #[test]
    fn only_numeric_release_assets() {
        assert_eq!(
            github_asset("/repositories/256907860/releases/assets/470110570"),
            Some(256907860)
        );
        for raw in [
            "/repositories/0/releases/assets/33",
            "/repositories/1/releases/assets/+44",
            "/repositories/01/releases/assets/2",
            "/repositories/5/releases/assets/4?x",
            "/repositories/551/releases/assets/6/extra",
            "/repos/abc/def/latest",
        ] {
            assert!(github_asset(raw).is_none());
        }
    }

    #[test]
    #[ignore = "Read-only interoperability with the candidate produced on Windows"]
    fn inspect_candidate() {
        let path = std::env::var_os("SENTINEL_CANDIDATE").unwrap();
        let data = read(Path::new(&path)).unwrap();
        let now = time::OffsetDateTime::now_utc().unix_timestamp();
        let value = if data.starts_with(b"SENTINEL-1 ") {
            let value = Index::parse(&data, now).unwrap();
            let mut changed = data.clone();
            changed[140] ^= 1;
            assert!(Index::parse(&changed, now).is_err());
            assert!(Index::parse(&data, value.expires).is_err());
            value
        } else {
            Index::validate(&data, now).unwrap()
        };
        assert!(!value.apps.is_empty() && !value.drivers.is_empty());
        println!(
            "{} app records · {} components",
            value.apps.len(),
            value.drivers.len()
        );
    }
}
