use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Move,
    Recycle,
}

/// Never accept a path or command from persisted data or an action message.
/// The source is reconstructed from the still-active tree and inspected twice.
#[derive(Clone, Debug)]
pub struct Plan {
    pub source: PathBuf,
    pub target: Option<PathBuf>,
    pub id: Identity,
    pub parent_id: Identity,
    pub target_dir_id: Option<Identity>,
    pub bytes: u64,
    pub modified: SystemTime,
}

fn allowed(path: &Path, roots: &[PathBuf]) -> bool {
    if !roots
        .iter()
        .any(|r| r.parent().is_some() && path.starts_with(r) && path != r)
    {
        return false;
    }
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    if name.starts_with('.') || name.contains([':', '\n', '\r']) {
        return false;
    }
    let Some(relative) = roots.iter().find_map(|r| path.strip_prefix(r).ok()) else {
        return false;
    };
    for part in relative.components() {
        if matches!(part, Component::ParentDir) {
            return false;
        }
        let Component::Normal(value) = part else {
            continue;
        };
        let Some(value) = value.to_str() else {
            return false;
        };
        if value.starts_with('.')
            || value.starts_with('$')
            || value.ends_with([' ', '.'])
            || value.chars().any(|c| {
                c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
            })
        {
            return false;
        }
        let value = value.to_lowercase();
        if value.starts_with("onedrive")
            || matches!(
                value.as_str(),
                "windows"
                    | "system32"
                    | "program files"
                    | "program files (x86)"
                    | "programdata"
                    | "appdata"
                    | "windowsapps"
                    | "system volume information"
                    | "steamapps"
                    | "userdata"
                    | "my games"
                    | "mes jeux"
                    | "saved games"
                    | "games"
                    | "jeux"
                    | "saves"
                    | "save"
                    | "savegames"
                    | "sauvegardes"
                    | "backup"
                    | "backups"
                    | "config"
                    | "dropbox"
                    | "google drive"
                    | "icloud drive"
                    | "icloudrive"
                    | "iclouddrive"
            )
        {
            return false;
        }
    }
    // Limit this first version to single, identifiable personal data files.
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "7z" | "zip"
                    | "rar"
                    | "tar"
                    | "gz"
                    | "iso"
                    | "mp4"
                    | "mkv"
                    | "avi"
                    | "mov"
                    | "webm"
                    | "m4v"
                    | "mp3"
                    | "flac"
                    | "ogg"
                    | "wav"
                    | "m4a"
                    | "jpg"
                    | "jpeg"
                    | "png"
                    | "webp"
                    | "gif"
                    | "heic"
                    | "bmp"
                    | "tiff"
                    | "raw"
                    | "pdf"
                    | "txt"
                    | "csv"
                    | "doc"
                    | "docx"
                    | "xlsx"
                    | "pptx"
                    | "odt"
                    | "ods"
                    | "odp"
            )
        })
}

fn parent(path: &Path) -> Result<Identity, String> {
    let dir = path.parent().ok_or("Dossier parent absent.")?;
    check_directory(dir).map_err(|e| e.to_string())?;
    let (info, _) = native::info(dir, false).map_err(|e| e.to_string())?;
    if !info.directory {
        return Err("Le dossier a changé.".into());
    }
    Ok(info.id)
}

impl Tree {
    pub fn prepare(&self, index: usize, target_dir: Option<PathBuf>) -> Result<Plan, String> {
        self.plan(index, target_dir, &native::personal())
    }

    fn plan(
        &self,
        index: usize,
        target_dir: Option<PathBuf>,
        roots: &[PathBuf],
    ) -> Result<Plan, String> {
        let item = self.nodes.get(index).ok_or("Sélection absente.")?;
        if item.folder.is_some() {
            return Err("Les dossiers restent en lecture seule.".into());
        }
        let source = self.path(index);
        let target = target_dir.map(|dir| dir.join(&item.name));
        let plan = Plan {
            id: item.id,
            bytes: item.size.bytes,
            modified: item.modified,
            parent_id: self.nodes[item.parent].id,
            target_dir_id: target.as_deref().map(parent).transpose()?,
            source,
            target,
        };
        plan.validate(roots)?;
        Ok(plan)
    }
}

impl Plan {
    pub fn matches(&self, info: &Info) -> bool {
        !info.directory
            && info.id == self.id
            && info.links == 1
            && info.len == self.bytes
            && info.modified == self.modified
    }

    pub fn validate(&self, roots: &[PathBuf]) -> Result<(), String> {
        if !allowed(&self.source, roots) || self.target.as_ref().is_some_and(|t| !allowed(t, roots))
        {
            return Err("Lecture seule : choisissez un document, une archive ou un média dans un dossier personnel local, hors zones protégées.".into());
        }
        if parent(&self.source)? != self.parent_id {
            return Err("Le dossier d’origine a changé.".into());
        }
        let meta = fs::symlink_metadata(&self.source).map_err(|e| e.to_string())?;
        if !meta.is_file()
            || excluded(&meta)
            || meta.permissions().readonly()
            || !native::writable(&self.source, &meta)
        {
            return Err("Fichier ou volume protégé, lié ou indisponible.".into());
        }
        let (info, _) = native::info(&self.source, false).map_err(|e| e.to_string())?;
        if !self.matches(&info) {
            return Err("Fichier modifié, remplacé ou lié. Relancez l’analyse.".into());
        }
        if let Some(target) = &self.target {
            let new_parent = parent(target)?;
            if self.target_dir_id != Some(new_parent)
                || new_parent.0 != self.id.0
                || self.source.file_name() != target.file_name()
                || self.source == *target
                || self.source.components().next() != target.components().next()
            {
                return Err("Choisissez un autre dossier local sur le même disque.".into());
            }
            if !matches!(fs::symlink_metadata(target),Err(e) if e.kind()==io::ErrorKind::NotFound) {
                return Err(
                    "La destination existe déjà ou ne peut pas être vérifiée. Aucun écrasement."
                        .into(),
                );
            }
        }
        Ok(())
    }

    pub fn apply(&self) -> Result<(), String> {
        self.validate(&native::personal())?;
        native::change(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn protected_and_unknown_content_never_enter_a_plan() {
        let root = PathBuf::from("sample/Documents");
        let roots = [root.clone()];
        for item in [
            "../elsewhere.txt",
            "AppData/cache.txt",
            "My Games/demo/data.zip",
            "Saved Games/a.pdf",
            "Windows/file.jpg",
            "Program Files/old.zip",
            "SteamApps/x.iso",
            "OneDrive - Work/data.pdf",
            "Saves/x.txt",
            "data.sav",
            "data.exe",
            "file.lnk",
            "hidden.txt:extra",
            "test\u{202e}.txt",
            "foo/.temp.mp4",
        ] {
            assert!(!allowed(&root.join(item), &roots), "{item}");
        }
        assert!(!allowed(Path::new("other/Documents/archive.zip"), &roots));
        assert!(allowed(&root.join("films/Vidéo.MP4"), &roots));
    }

    #[test]
    fn preview_rechecks_identity_directory_and_links_before_any_change() {
        let temp = tempfile::Builder::new()
            .prefix("SentinelFixture-")
            .tempdir()
            .unwrap();
        #[cfg(unix)]
        let root = temp.path().canonicalize().unwrap();
        #[cfg(windows)]
        let root = temp.path().to_path_buf();
        let roots = [root.clone()];
        let dest = root.join("destination");
        fs::create_dir(&dest).unwrap();
        let file = root.join("doc.pdf");
        fs::write(&file, b"original").unwrap();
        let tree = scan(root.clone(), &Control::default(), |_| {}).unwrap();
        let i = tree.nodes.iter().position(|n| n.name == "doc.pdf").unwrap();
        let plan = tree.plan(i, Some(dest.clone()), &roots).unwrap();
        assert!(plan.validate(&roots).is_ok());
        assert!(tree.plan(0, None, &roots).is_err());
        assert!(tree.plan(i, None, &[]).is_err());
        fs::rename(&dest, root.join("first")).unwrap();
        fs::create_dir(&dest).unwrap();
        assert!(plan.validate(&roots).is_err());
        let plan = tree.plan(i, None, &roots).unwrap();
        fs::hard_link(&file, root.join("other.pdf")).unwrap();
        assert!(plan.validate(&roots).is_err());
        fs::rename(&file, root.join("old.pdf")).unwrap();
        fs::write(&file, b"replaced").unwrap();
        assert!(plan.validate(&roots).is_err());
        assert_eq!(fs::read(file).unwrap(), b"replaced");
    }
}
