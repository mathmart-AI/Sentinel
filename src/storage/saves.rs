//! Local, opt-in copies of recognized game data. No archive extraction,
//! no automatic discovery and no operation writes into a game's directory.
use super::{Control, Identity, Info, Progress, check_directory, excluded, native};
use serde::Serialize;
use sha2::{Digest, Sha256};
#[cfg(all(test, not(feature = "store")))]
mod tests;
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::SystemTime,
};

const MANIFEST: &str = "sentinel-partie.json";
const MAX_FILES: usize = 512;
const MAX_ENTRIES: usize = 4096;
const MAX_BYTES: u64 = 2 << 30;
const MAX_MANIFEST: u64 = 1 << 20;
const CHANGED: &str = "Les fichiers ont changé. Fermez le jeu et refaites l’aperçu.";
const UNSAFE: &str =
    "Emplacement cloud, lié ou non local. Choisissez un dossier local hors synchronisation.";
const INCOMPLETE: &str = "Copie incomplète ou modifiée. Choisissez une autre sauvegarde.";
const STOPPED: &str = "Aperçu interrompu. Aucune copie créée.";
pub const FORMATS: &str = ".sav, .save, .ess, .fos, .sl2, .rpgsave, .sgd";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Backup,
    Restore,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Roots {
    pub local: PathBuf,
    pub saved: Option<PathBuf>,
    pub games: Option<PathBuf>,
}

fn roots() -> Result<Roots, String> {
    if crate::store::ENABLED {
        return Err(crate::store::READ_ONLY.into());
    }
    #[cfg(windows)]
    {
        native::game_roots()
    }
    #[cfg(not(windows))]
    {
        Err("Windows requis.".into())
    }
}

impl Roots {
    fn vault(&self, mode: Mode) -> PathBuf {
        self.local.join("SentinelMaintenance").join(match mode {
            Mode::Backup => "Parties",
            Mode::Restore => "Restaurations",
        })
    }

    fn accepts_game(&self, path: &Path) -> bool {
        let below = |root: &PathBuf| path != root && path.starts_with(root);
        let unreal = path.strip_prefix(&self.local).is_ok_and(|rel| {
            let v: Vec<_> = rel.iter().collect();
            v.len() >= 3
                && !v[0].eq_ignore_ascii_case("SentinelMaintenance")
                && v[1].eq_ignore_ascii_case("Saved")
                && v[2].eq_ignore_ascii_case("SaveGames")
        });
        !path.starts_with(self.local.join("SentinelMaintenance"))
            && (self.saved.as_ref().is_some_and(below)
                || self.games.as_ref().is_some_and(below)
                || unreal)
    }

    fn game_name(&self, path: &Path) -> Option<String> {
        let name = [self.saved.as_ref(), self.games.as_ref(), Some(&self.local)]
            .into_iter()
            .flatten()
            .find_map(|dir| path.strip_prefix(dir).ok()?.iter().next())?
            .to_str()?;
        let label = name
            .chars()
            .filter(|c| c.is_alphanumeric() || " _-".contains(*c))
            .take(40)
            .collect::<String>();
        Some(if label.trim().is_empty() {
            "Jeu".into()
        } else {
            label.trim().into()
        })
    }

    fn accepts_backup(&self, path: &Path) -> bool {
        path.parent().is_some_and(|p| p == self.vault(Mode::Backup)) && copy_name(path).is_some()
    }
}

pub fn copy_name(path: &Path) -> Option<&str> {
    let (stamp, game) = path
        .file_name()?
        .to_str()?
        .strip_prefix("Partie-")?
        .split_once('-')?;
    (stamp.len() == 23
        && stamp.bytes().all(|c| c.is_ascii_digit())
        && !game.is_empty()
        && game.chars().count() <= 40
        && game
            .chars()
            .all(|c| c.is_alphanumeric() || " _-".contains(c)))
    .then_some(game)
}

fn cloud(path: &Path) -> bool {
    path.iter().any(|n| {
        let name = n.to_string_lossy().to_ascii_lowercase();
        [
            "onedrive",
            "dropbox",
            "icloud",
            "google drive",
            "googledrive",
            "syncthing",
            "nextcloud",
        ]
        .iter()
        .any(|prefix| name.starts_with(prefix))
            || matches!(
                name.as_str(),
                "remote"
                    | "steamapps"
                    | "userdata"
                    | "wgs"
                    | "steam cloud"
                    | "steamcloud"
                    | "cloud"
                    | "cloudsaves"
            )
    })
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn pin(dir: &Path) -> Result<(Identity, Vec<File>), String> {
    if cloud(dir) || dir.components().count() > 64 || dir.to_str().is_none() {
        return Err(UNSAFE.into());
    }
    check_directory(dir).map_err(err)?;
    let (info, _) = native::info(dir, false).map_err(err)?;
    if !info.directory {
        return Err(UNSAFE.into());
    }
    #[cfg(windows)]
    let held = {
        let mut held = Vec::new();
        native::pin_directory(dir, info.id, &mut held)?;
        held
    };
    #[cfg(not(windows))]
    let held = vec![File::open(dir).map_err(err)?];
    Ok((info.id, held))
}

fn data_file(path: &Path) -> Result<(Info, File), String> {
    let meta = fs::symlink_metadata(path).map_err(err)?;
    if !meta.is_file() || excluded(&meta) || !native::writable(path, &meta) {
        return Err("Fichier spécial, chiffré, protégé ou lié. Aucune copie possible.".into());
    }
    let (info, file) = native::info(path, true).map_err(err)?;
    let file = file.ok_or(CHANGED)?;
    if info.directory
        || info.links != 1
        || info.len != meta.len()
        || !native::writable(path, &file.metadata().map_err(err)?)
    {
        return Err("Fichier remplacé, lié ou non disponible.".into());
    }
    Ok((info, file))
}

fn recognised(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| FORMATS.split(", ").any(|s| s[1..].eq_ignore_ascii_case(e)))
}

fn name(path: &Path) -> Result<String, String> {
    let n = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("Nom non Unicode.")?;
    if n.len() > 640
        || n.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        || n.chars()
            .any(|c| c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
    {
        return Err("Nom de sauvegarde ambigu.".into());
    }
    Ok(n.to_string())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copy {
    pub path: PathBuf,
    pub created: SystemTime,
}

pub fn list() -> Result<Vec<Copy>, String> {
    list_at(&roots()?)
}

pub fn reveal(path: &Path) -> Result<(), String> {
    let roots = roots()?;
    if !roots.accepts_backup(path)
        && !path
            .parent()
            .is_some_and(|p| p == roots.vault(Mode::Restore))
    {
        return Err(UNSAFE.into());
    }
    let (_id, _guard) = pin(path)?;
    native::reveal(path)
}

fn list_at(roots: &Roots) -> Result<Vec<Copy>, String> {
    let vault = roots.vault(Mode::Backup);
    let mut list = Vec::new();
    let (_id, _pins) = pin(&roots.local)?;
    for folder in [vault.parent().unwrap(), &vault] {
        match fs::symlink_metadata(folder) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(list),
            Err(e) => return Err(err(e)),
            Ok(m) if !m.is_dir() || excluded(&m) => return Err(UNSAFE.into()),
            _ => (),
        }
    }
    let (_, _locked) = pin(&vault)?;
    for (i, item) in fs::read_dir(&vault).map_err(err)?.enumerate() {
        if i >= MAX_ENTRIES {
            return Err("Trop de dossiers de sauvegarde.".into());
        }
        let path = item.map_err(err)?.path();
        if !roots.accepts_backup(&path) {
            continue;
        }
        let Ok((_id, _guard)) = pin(&path) else {
            continue;
        };
        let Ok((info, _)) = data_file(&path.join(MANIFEST)) else {
            continue;
        };
        if info.len <= MAX_MANIFEST {
            list.push(Copy {
                path,
                created: info.modified,
            });
        }
    }
    list.sort_unstable_by(|a, b| b.path.cmp(&a.path));
    Ok(list)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    id: Identity,
    pub modified: SystemTime,
    pub bytes: u64,
    hash: [u8; 32],
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Inventory {
    directory: Identity,
    files: BTreeMap<String, Item>,
    bytes: u64,
    ignored: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub game: String,
    pub mode: Mode,
    pub source: PathBuf,
    pub target: PathBuf,
    inventory: Inventory,
    compare: Option<(PathBuf, Inventory)>,
    local: Identity,
}

type Report<'a> = &'a dyn Fn(Progress);

fn stream(
    file: &mut File,
    size: u64,
    mut dest: impl Write,
    control: &Control,
    report: Report,
    mut p: Progress,
) -> Result<[u8; 32], String> {
    let mut sha = Sha256::new();
    let mut buf = vec![0; 128 * 1024];
    let mut done = 0;
    while done < size {
        if !control.proceed() {
            return Err(STOPPED.into());
        }
        let n = (size - done).min(buf.len() as u64) as usize;
        file.read_exact(&mut buf[..n]).map_err(err)?;
        sha.update(&buf[..n]);
        dest.write_all(&buf[..n]).map_err(err)?;
        done += n as u64;
        p.bytes += n as u64;
        if done % (8 << 20) == 0 {
            report(p)
        }
    }
    if file.read(&mut buf[..1]).map_err(err)? != 0 {
        return Err(CHANGED.into());
    }
    Ok(sha.finalize().into())
}

fn inventory(
    dir: &Path,
    backup: bool,
    control: &Control,
    report: Report,
) -> Result<Inventory, String> {
    let (directory, _guard) = pin(dir)?;
    let mut files = BTreeMap::new();
    let mut bytes = 0;
    let mut ignored = 0;
    let mut names = std::collections::BTreeSet::new();
    for (i, item) in fs::read_dir(dir).map_err(err)?.enumerate() {
        if !control.proceed() {
            return Err(STOPPED.into());
        }
        if i >= MAX_ENTRIES {
            return Err("Choisissez un dossier contenant moins de 4 096 entrées.".into());
        }
        let path = item.map_err(err)?.path();
        if !recognised(&path) {
            if backup {
                if path.file_name().is_none_or(|n| n != MANIFEST) {
                    return Err(INCOMPLETE.into());
                }
            } else {
                ignored += 1;
            }
            continue;
        }
        let key = name(&path)?;
        if !names.insert(key.to_lowercase()) {
            return Err("Noms de fichiers ambigus.".into());
        }
        let (info, mut file) = data_file(&path)?;
        if files.len() >= MAX_FILES || info.len > MAX_BYTES - bytes {
            return Err("Limite de 512 parties ou 2 Gio dépassée. Aucune copie partielle.".into());
        }
        let mut p = Progress {
            bytes,
            files: files.len() as u32,
            ..Progress::default()
        };
        let hash = stream(&mut file, info.len, io::sink(), control, report, p)?;
        bytes += info.len;
        files.insert(
            key,
            Item {
                id: info.id,
                modified: info.modified,
                bytes: info.len,
                hash,
            },
        );
        p.files += 1;
        p.bytes = bytes;
        report(p);
    }
    Ok(Inventory {
        directory,
        files,
        bytes,
        ignored,
    })
}

impl Inventory {
    // Compare canonical bytes, never deserialize user-controlled paths.
    fn manifest(&self) -> Result<Vec<u8>, String> {
        #[derive(Serialize)]
        struct Entry<'a> {
            name: &'a str,
            bytes: u64,
            sha256: String,
        }
        let entries = self
            .files
            .iter()
            .map(|(name, item)| Entry {
                name,
                bytes: item.bytes,
                sha256: item.hash.iter().map(|b| format!("{b:02x}")).collect(),
            })
            .collect::<Vec<_>>();
        let data = serde_json::to_vec(&("sentinel-parties-v1", entries)).map_err(err)?;
        if data.len() as u64 > MAX_MANIFEST {
            return Err("Inventaire trop volumineux.".into());
        }
        Ok(data)
    }

    fn verify(&self, dir: &Path) -> Result<(), String> {
        let (info, file) = data_file(&dir.join(MANIFEST)).map_err(|_| INCOMPLETE)?;
        let mut data = Vec::new();
        if info.len > MAX_MANIFEST
            || file.take(MAX_MANIFEST + 1).read_to_end(&mut data).is_err()
            || data != self.manifest()?
        {
            return Err(INCOMPLETE.into());
        }
        Ok(())
    }
}

impl Plan {
    pub fn preview(
        source: PathBuf,
        compare: Option<PathBuf>,
        mode: Mode,
        control: &Control,
        report: Report,
    ) -> Result<Self, String> {
        Self::at(&roots()?, source, compare, mode, control, report)
    }

    fn at(
        roots: &Roots,
        source: PathBuf,
        compare: Option<PathBuf>,
        mode: Mode,
        control: &Control,
        report: Report,
    ) -> Result<Self, String> {
        if crate::store::ENABLED {
            return Err(crate::store::READ_ONLY.into());
        }
        if !control.proceed() {
            return Err(STOPPED.into());
        }
        let restore = mode == Mode::Restore;
        if restore && !roots.accepts_backup(&source) {
            return Err("Choisissez une copie créée par Sentinel.".into());
        }
        if (!restore && (!roots.accepts_game(&source) || compare.is_some()))
            || compare.as_ref().is_some_and(|p| !roots.accepts_game(p))
        {
            return Err("Choisissez le sous-dossier d’un jeu dans Saved Games, Documents\\My Games ou LocalAppData\\<jeu>\\Saved\\SaveGames.".into());
        }
        let (local, _local) = pin(&roots.local)?;
        let (_, _source) = pin(&source)?;
        let game = if restore {
            copy_name(&source).map(str::to_owned)
        } else {
            roots.game_name(&source)
        }
        .ok_or(UNSAFE)?;
        if compare.as_ref().is_some_and(|p| {
            roots
                .game_name(p)
                .is_none_or(|n| !n.eq_ignore_ascii_case(&game))
        }) {
            return Err("Le dossier choisi porte un autre nom de jeu. Utilisez « Aperçu » pour une restauration isolée.".into());
        }
        let inventory = inventory(&source, restore, control, report)?;
        if inventory.files.is_empty() {
            return Err("Aucune partie reconnue directement dans ce dossier. Choisissez le dossier contenant les fichiers.".into());
        }
        if restore {
            inventory.verify(&source)?
        }
        let compare = if let Some(path) = compare {
            let other = self::inventory(&path, false, control, report)?;
            Some((path, other))
        } else {
            None
        };
        let target = roots.vault(mode);
        Ok(Self {
            game,
            mode,
            source,
            target,
            inventory,
            compare,
            local,
        })
    }

    pub fn files(&self) -> &BTreeMap<String, Item> {
        &self.inventory.files
    }
    pub fn bytes(&self) -> u64 {
        self.inventory.bytes
    }
    pub fn ignored(&self) -> usize {
        self.inventory.ignored
    }
    pub fn comparison(&self) -> Option<&Path> {
        self.compare.as_ref().map(|(dir, _)| dir.as_path())
    }

    pub fn status(&self, name: &str) -> Option<&'static str> {
        let local = &self.compare.as_ref()?.1;
        Some(match local.files.get(name) {
            None => "Absent",
            Some(other) if other.hash == self.files().get(name)?.hash => "Identique",
            Some(_) => "Différent",
        })
    }

    pub fn extra(&self) -> usize {
        self.compare.as_ref().map_or(0, |(_, local)| {
            local
                .files
                .keys()
                .filter(|n| !self.files().contains_key(*n))
                .count()
        })
    }

    pub fn apply(&self, report: Report) -> Result<PathBuf, String> {
        self.copy_at(&roots()?, report)
    }

    fn copy_at(&self, roots: &Roots, report: Report) -> Result<PathBuf, String> {
        let control = Control::default();
        let fresh = Self::at(
            roots,
            self.source.clone(),
            self.comparison().map(Path::to_owned),
            self.mode,
            &control,
            report,
        )?;
        if *self != fresh {
            return Err(CHANGED.into());
        }
        let (source, _pinned) = pin(&self.source)?;
        let (local, _local) = pin(&roots.local)?;
        if source != self.inventory.directory || local != self.local {
            return Err(CHANGED.into());
        }
        #[cfg(windows)]
        if native::available_space(&roots.local).is_none_or(|free| free < self.bytes() + (16 << 20))
        {
            return Err(
                "Espace disponible insuffisant ou inconnu. Gardez au moins 16 Mio de marge.".into(),
            );
        }
        let _parent = ensure_folder(self.target.parent().ok_or(UNSAFE)?)?;
        let _vault = ensure_folder(&self.target)?;
        let folder = format!(
            "Partie-{}-{}",
            crate::dates::stamp(crate::dates::local_now()),
            self.game
        );
        let dest = self.target.join(folder);
        fs::create_dir(&dest).map_err(err)?;
        self.write_copy(&dest,report).map_err(|why|format!(
            "{why} Copie non validée, des fichiers peuvent rester dans {}. L’original est intact.",dest.display()
        ))?;
        Ok(dest)
    }

    fn write_copy(&self, dest: &Path, report: Report) -> Result<(), String> {
        let (_, _locked) = pin(dest)?;
        let mut p = Progress::default();
        let control = Control::default();
        for (name, item) in self.files() {
            let (info, mut input) = data_file(&self.source.join(name))?;
            if info.id != item.id || info.len != item.bytes || info.modified != item.modified {
                return Err(CHANGED.into());
            }
            let mut out = fresh(&dest.join(name))?;
            if stream(&mut input, info.len, &mut out, &control, report, p)? != item.hash {
                return Err(CHANGED.into());
            }
            out.sync_all().map_err(err)?;
            p.files += 1;
            p.bytes += item.bytes;
            report(p);
        }
        let expected = self.inventory.manifest()?;
        let verified = inventory(dest, true, &control, report)?;
        if verified.manifest()? != expected {
            return Err(INCOMPLETE.into());
        }
        // Publish the manifest last. An interrupted copy is not restorable.
        if self.mode == Mode::Backup {
            let mut marker = fresh(&dest.join(MANIFEST))?;
            marker.write_all(&expected).map_err(err)?;
            marker.sync_all().map_err(err)?;
            drop(marker);
            verified.verify(dest)?;
        }
        Ok(())
    }
}

fn ensure_folder(dir: &Path) -> Result<Vec<File>, String> {
    match fs::create_dir(dir) {
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(err(e)),
        _ => (),
    }
    pin(dir).map(|p| p.1)
}

fn fresh(path: &Path) -> Result<File, String> {
    let mut options = OpenOptions::new();
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(0);
    }
    options.write(true).create_new(true).open(path).map_err(err)
}
