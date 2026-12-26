//! A view of one explicitly chosen branch of the existing inventory.
//! Never read launchers' files, execute commands or infer ownership.
use super::{Control, Tree, Volume};
use std::{ffi::OsStr, path::Path};

const MAX_FOLDERS: usize = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Steam,
    Epic,
    Gog,
    Xbox,
    Shared,
    Unknown,
    Mixed,
}

impl Kind {
    pub fn reason(self) -> &'static str {
        match self {
            Self::Steam => {
                "Sous-dossier de steamapps / common. Des outils ou démos peuvent aussi y figurer."
            }
            Self::Epic => "Dossier .egstore présent à la racine.",
            Self::Gog => {
                "Fichier goggame-<numéro>.info trouvé. Un contenu additionnel peut également en laisser un."
            }
            Self::Xbox => "MicrosoftGame.config présent à la racine ou dans Content.",
            Self::Shared => "Nom habituel d’un outil ou dossier partagé. Hors total.",
            Self::Unknown => "Aucun indice reconnu à ce niveau. Hors total.",
            Self::Mixed => "Plusieurs lanceurs possibles pour le même dossier. Hors total.",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Steam => "Steam",
            Self::Epic => "Epic Games",
            Self::Gog => "GOG",
            Self::Xbox => "Microsoft / Xbox",
            Self::Shared => "Partagé / outils",
            Self::Unknown => "À vérifier",
            Self::Mixed => "Plusieurs indices",
        }
    }

    pub fn known(self) -> bool {
        matches!(self, Self::Steam | Self::Epic | Self::Gog | Self::Xbox)
    }
}

#[derive(Debug)]
pub struct Item {
    pub index: usize,
    pub kind: Kind,
}

#[derive(Debug, Default)]
pub struct Library {
    pub folder: usize,
    pub items: Vec<Item>,
    pub known: usize,
    pub measured: u64,
    pub total: usize,
}

fn named(name: &OsStr, key: &str) -> bool {
    name.eq_ignore_ascii_case(key)
}

fn ends(path: &Path, key: &str) -> bool {
    path.file_name().is_some_and(|s| named(s, key))
}

fn drive(path: &Path) -> Option<char> {
    let raw = path.as_os_str().as_encoded_bytes();
    (raw.len() >= 3
        && raw[0].is_ascii_alphabetic()
        && raw[1] == b':'
        && matches!(raw[2], b'\\' | b'/'))
    .then(|| raw[0].to_ascii_uppercase() as char)
}

impl Item {
    /// Estimated remaining bytes, or the shortfall. No I/O or launcher commands.
    pub fn space(&self, tree: &Tree, volumes: &[Volume]) -> Vec<(char, Result<u64, u64>)> {
        let Some(source) = drive(&tree.root) else {
            return vec![];
        };
        let s = tree.skipped;
        if s.partial() || s.aliases != 0 || s.excluded != 0 {
            return vec![];
        }
        let size = tree.nodes[self.index].size;
        let needed = size.bytes.max(size.allocated);
        if needed == 0 {
            return vec![];
        }
        volumes
            .iter()
            .filter_map(|v| {
                let id = drive(&v.root)?;
                if id == source || v.total == 0 || v.free > v.total {
                    return None;
                }
                Some((
                    id,
                    v.free.checked_sub(needed).ok_or_else(|| needed - v.free),
                ))
            })
            .collect()
    }
}

fn gog_manifest(name: &OsStr) -> bool {
    let bytes = name.as_encoded_bytes();
    bytes.len() > 13
        && bytes.len() <= 33
        && bytes[..8].eq_ignore_ascii_case(b"goggame-")
        && bytes[bytes.len() - 5..].eq_ignore_ascii_case(b".info")
        && bytes[8..bytes.len() - 5].iter().all(u8::is_ascii_digit)
}

impl Tree {
    /// Accept a Steam root, steamapps itself or its common subfolder.
    /// Only resolve an unambiguous directory *inside* the chosen tree.
    fn child_directory(&self, parent: usize, name: &str) -> Option<usize> {
        let mut dirs = self.children(parent).iter().copied().filter(|&i| {
            let dir = &self.nodes[i];
            dir.folder.is_some() && named(&dir.name, name)
        });
        let first = dirs.next()?;
        dirs.next().is_none().then_some(first)
    }

    pub(super) fn games(&self, parent: usize, control: &Control) -> Result<Library, String> {
        use std::{cmp::Reverse, collections::BinaryHeap};
        let path = self.path(parent);
        let common = if ends(&path, "steamapps") {
            self.child_directory(parent, "common")
        } else {
            self.child_directory(parent, "steamapps")
                .and_then(|i| self.child_directory(i, "common"))
        };
        let steam = common.is_some()
            || (ends(&path, "common") && path.parent().is_some_and(|p| ends(p, "steamapps")));
        let folder = common.unwrap_or(parent);
        let mut view = Library {
            folder,
            ..Default::default()
        };
        // Keep only the largest entries even for a directory with a million children.
        let mut largest = BinaryHeap::new();
        for &i in self.children(folder) {
            if control.cancelled() {
                return Err("Classement interrompu.".into());
            }
            let node = &self.nodes[i];
            if node.folder.is_none() {
                continue;
            }
            view.total += 1;
            largest.push(Reverse((
                node.size.allocated,
                node.size.bytes,
                Reverse(&node.name),
                i,
            )));
            if largest.len() > MAX_FOLDERS {
                largest.pop();
            }
        }
        for Reverse((allocated, _, _, index)) in largest.into_sorted_vec() {
            let kind = self.game_kind(index, steam, control);
            if control.cancelled() {
                return Err("Classement interrompu.".into());
            }
            if kind.known() {
                view.known += 1;
                view.measured = view.measured.saturating_add(allocated);
            }
            view.items.push(Item { index, kind });
        }
        Ok(view)
    }

    fn game_kind(&self, i: usize, steam: bool, control: &Control) -> Kind {
        let name = &self.nodes[i].name;
        if [
            "Steamworks Shared",
            "_CommonRedist",
            ".egstore",
            "Launcher",
            "DirectXRedist",
        ]
        .iter()
        .any(|label| named(name, label))
        {
            return Kind::Shared;
        }
        let mut kind = if steam { Kind::Steam } else { Kind::Unknown };
        for &child in self.children(i) {
            if control.cancelled() {
                break;
            }
            let node = &self.nodes[child];
            let marker = if node.folder.is_some() && named(&node.name, ".egstore") {
                Kind::Epic
            } else if node.folder.is_none() && gog_manifest(&node.name) {
                Kind::Gog
            } else if (node.folder.is_none() && named(&node.name, "MicrosoftGame.config"))
                || (node.folder.is_some()
                    && named(&node.name, "Content")
                    && self
                        .children(child)
                        .iter()
                        .take_while(|_| !control.cancelled())
                        .any(|&k| {
                            let f = &self.nodes[k];
                            f.folder.is_none() && named(&f.name, "MicrosoftGame.config")
                        }))
            {
                Kind::Xbox
            } else {
                continue;
            };
            if kind != Kind::Unknown && kind != marker {
                return Kind::Mixed;
            }
            kind = marker;
        }
        kind
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::{Counts, Folder, Identity, Node, Skipped};
    use std::time::{Duration, SystemTime};

    #[test]
    fn keeps_the_largest_folders_when_the_library_is_truncated() {
        let last = MAX_FOLDERS + 2;
        let mut tree = Tree {
            root: "Exemple".into(),
            at: SystemTime::UNIX_EPOCH,
            elapsed: Duration::ZERO,
            skipped: Skipped::default(),
            nodes: (0..=last)
                .map(|i| Node {
                    name: format!("Dossier {i}").into(),
                    parent: 0,
                    id: Identity(1, i as u64),
                    modified: SystemTime::UNIX_EPOCH,
                    size: Counts {
                        allocated: i as u64,
                        ..Default::default()
                    },
                    folder: Some(Box::default()),
                })
                .collect(),
        };
        tree.nodes[0].folder = Some(Box::new(Folder {
            end: last + 1,
            children: (1..=last).collect(),
        }));
        let view = tree.games(0, &Control::default()).unwrap();
        assert_eq!(view.items.len(), MAX_FOLDERS);
        assert_eq!(view.total, last);
        assert_eq!(view.items[0].index, last);
        assert_eq!(view.items.last().unwrap().index, 3);
    }
}
