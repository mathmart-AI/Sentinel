//! Disk inventory is read-only. File actions require a separate frozen preview.
mod actions;
mod compare;
mod games;
mod panel;
pub(crate) mod saves;
mod scan;
#[cfg(test)]
mod tests;

pub use actions::{Action, Plan};
pub use compare::{Difference, Matches};
pub use games::Library;
pub use panel::{Message, PAGE_SIZE, Panel, Tab, Work};
pub use scan::{Control, Progress, scan};

/// Bounded, read-only measure for local cache and application directories. The
/// cleanup planner independently rechecks candidates with stricter rules.
pub(crate) fn measure_folder(
    path: &Path,
    max: usize,
    visit: impl Fn(&std::ffi::OsStr) -> bool,
) -> Result<Tree, String> {
    scan::filtered_inventory(path.to_path_buf(), &Control::default(), |_| {}, max, visit)
}

pub(crate) fn available_space(path: &Path) -> Option<u64> {
    #[cfg(windows)]
    {
        native::available_space(path)
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        None
    }
}
pub(crate) fn allocation(file: &File) -> io::Result<u64> {
    #[cfg(windows)]
    {
        Ok(native::inspect(file)?.allocated)
    }
    #[cfg(not(windows))]
    {
        use std::os::unix::fs::MetadataExt;
        Ok(file.metadata()?.blocks().saturating_mul(512))
    }
}

#[cfg(not(windows))]
mod native {
    use super::*;
    use std::os::unix::fs::MetadataExt;

    pub fn local(_: &Path) -> bool {
        true
    }
    pub fn offline(_: &fs::Metadata) -> bool {
        false
    }
    pub fn volumes() -> Vec<Volume> {
        vec![]
    }
    pub fn pick() -> Result<Option<PathBuf>, String> {
        Ok(None)
    }
    pub fn reveal(_: &Path) -> Result<(), String> {
        Err("Windows requis.".into())
    }
    pub fn personal() -> Vec<PathBuf> {
        vec![]
    }
    pub fn change(_: &Plan) -> Result<(), String> {
        Err("Windows requis.".into())
    }
    pub fn writable(_: &Path, _: &fs::Metadata) -> bool {
        true
    }

    pub fn info(path: &Path, read: bool) -> io::Result<(Info, Option<File>)> {
        let file = read.then(|| File::open(path)).transpose()?;
        let meta = match &file {
            Some(f) => f.metadata()?,
            None => fs::symlink_metadata(path)?,
        };
        if excluded(&meta) || !(meta.is_dir() || meta.is_file()) {
            return Err(io::Error::other("Entrée ignorée"));
        }
        Ok((
            Info {
                id: Identity(meta.dev(), meta.ino()),
                links: meta.nlink().min(u32::MAX as u64) as u32,
                allocated: meta.blocks().saturating_mul(512),
                len: meta.len(),
                directory: meta.is_dir(),
                modified: meta.modified()?,
            },
            file,
        ))
    }
}

use std::{
    ffi::OsString,
    fs::{self, File},
    io,
    path::{Component, Path, PathBuf},
    time::{Duration, SystemTime},
};

#[cfg(windows)]
use crate::windows::storage as native;

#[derive(Debug, Clone)]
pub struct Volume {
    pub root: PathBuf,
    pub total: u64,
    pub free: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Identity(pub u64, pub u64);

pub struct Info {
    pub directory: bool,
    pub id: Identity,
    pub links: u32,
    pub allocated: u64,
    pub len: u64,
    pub modified: SystemTime,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Counts {
    pub bytes: u64,
    pub allocated: u64,
    pub files: u32,
}

#[derive(Debug, Default)]
pub struct Folder {
    // Preorder guarantees that descendants form one contiguous slice.
    pub end: usize,
    pub children: Vec<usize>,
}

#[derive(Debug)]
pub struct Node {
    pub name: OsString,
    pub parent: usize,
    pub size: Counts,
    pub id: Identity,
    pub modified: SystemTime,
    pub folder: Option<Box<Folder>>,
}

#[derive(Debug, Default, Clone, Copy)]
pub struct Skipped {
    pub denied: u32,
    pub unavailable: u32,
    pub excluded: u32,
    pub aliases: u32,
    pub limited: bool,
    pub cancelled: bool,
}

impl Skipped {
    pub fn partial(self) -> bool {
        self.denied > 0 || self.unavailable > 0 || self.limited || self.cancelled
    }
}

#[derive(Debug)]
pub struct Tree {
    pub root: PathBuf,
    pub nodes: Vec<Node>,
    pub skipped: Skipped,
    pub at: SystemTime,
    pub elapsed: Duration,
}

impl Tree {
    pub fn path(&self, mut i: usize) -> PathBuf {
        let mut parts = Vec::new();
        while i != 0 {
            parts.push(&self.nodes[i].name);
            i = self.nodes[i].parent;
        }
        let mut path = self.root.clone();
        path.extend(parts.into_iter().rev());
        path
    }

    pub fn children(&self, i: usize) -> &[usize] {
        self.nodes[i].folder.as_ref().map_or(&[], |d| &d.children)
    }

    fn range(&self, i: usize) -> std::ops::Range<usize> {
        i..self.nodes[i].folder.as_ref().map_or(i + 1, |d| d.end)
    }
}

fn excluded(meta: &fs::Metadata) -> bool {
    crate::cleanup::is_link(meta) || native::offline(meta)
}

fn check_directory(path: &Path) -> io::Result<()> {
    if !path.is_absolute()
        || path.components().any(|c| matches!(c, Component::ParentDir))
        || !native::local(path)
    {
        return Err(io::Error::other(
            "Choisissez un disque local ou un chemin absolu sans « .. ».",
        ));
    }
    for dir in path.ancestors().collect::<Vec<_>>().into_iter().rev() {
        let meta = fs::symlink_metadata(dir)?;
        if !meta.is_dir() || excluded(&meta) {
            return Err(io::Error::other(
                "Dossier inaccessible, lié ou non disponible localement.",
            ));
        }
    }
    Ok(())
}

/// Read a user-chosen local capture with the same exclusions as duplicate
/// detection. The handle is read-only and denies concurrent writers on Windows.
pub(crate) fn open_capture(path: &Path) -> io::Result<File> {
    let invalid =
        || io::Error::other("Choisissez une capture .csv locale, sans lien ni fichier en ligne.");
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("csv"))
        || !native::local(path)
    {
        return Err(invalid());
    }
    let parent = path.parent().ok_or_else(invalid)?;
    check_directory(parent)?;
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file() || excluded(&meta) {
        return Err(invalid());
    }
    let (info, file) = native::info(path, true)?;
    if info.directory || info.len != meta.len() {
        return Err(invalid());
    }
    file.ok_or_else(invalid)
}
