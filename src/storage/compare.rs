use super::*;
use sha2::{Digest, Sha256};
use std::{
    collections::{BinaryHeap, HashMap},
    io::Read,
    time::Instant,
};

#[derive(Debug)]
pub struct Change {
    pub name: OsString,
    pub before: u64,
    pub after: u64,
}

#[derive(Debug)]
pub struct Difference {
    pub at: SystemTime,
    pub total_before: Counts,
    pub partial: bool,
    pub changes: Vec<Change>,
    pub count: usize,
}

/// A session reference only keeps first-level totals, not a second file tree.
#[derive(Debug)]
pub struct Snapshot {
    root: PathBuf,
    id: Identity,
    at: SystemTime,
    totals: Counts,
    partial: bool,
    items: HashMap<OsString, u64>,
}

impl Tree {
    pub(super) fn snapshot(&self) -> Option<Snapshot> {
        if self.skipped.cancelled || self.skipped.limited {
            return None;
        }
        let items = self
            .children(0)
            .iter()
            .map(|&i| {
                let node = &self.nodes[i];
                (node.name.clone(), node.size.bytes)
            })
            .collect();
        Some(Snapshot {
            root: self.root.clone(),
            id: self.nodes[0].id,
            at: self.at,
            totals: self.nodes[0].size,
            partial: self.skipped.partial(),
            items,
        })
    }
}

impl Snapshot {
    pub(super) fn difference(&self, before: &Self) -> Option<Difference> {
        if self.root != before.root || self.id != before.id {
            return None;
        }
        let mut count = 0;
        let mut top = BinaryHeap::new();
        let current = self
            .items
            .iter()
            .map(|(name, &n)| (name, before.items.get(name).copied().unwrap_or(0), n));
        let gone = before
            .items
            .iter()
            .filter(|(name, _)| !self.items.contains_key(*name))
            .map(|(name, &n)| (name, n, 0));
        for (name, old, new) in current.chain(gone) {
            if old == new {
                continue;
            }
            count += 1;
            top.push((std::cmp::Reverse(new.abs_diff(old)), name, old, new));
            if top.len() > 100 {
                top.pop();
            }
        }
        let changes = top
            .into_sorted_vec()
            .into_iter()
            .map(|(_, name, before, after)| Change {
                name: name.clone(),
                before,
                after,
            })
            .collect();
        Some(Difference {
            at: before.at,
            total_before: before.totals,
            partial: self.partial || before.partial,
            changes,
            count,
        })
    }
}

impl Tree {
    pub(super) fn checked(&self, i: usize, read: bool) -> io::Result<(PathBuf, Option<File>)> {
        let node = self
            .nodes
            .get(i)
            .ok_or_else(|| io::Error::other("Entrée introuvable."))?;
        let path = self.path(i);
        if node.folder.is_some() {
            check_directory(&path)?;
        } else {
            check_directory(
                path.parent()
                    .ok_or_else(|| io::Error::other("Parent manquant."))?,
            )?;
        }
        let meta = fs::symlink_metadata(&path)?;
        if excluded(&meta) || !(meta.is_dir() || meta.is_file()) {
            return Err(io::Error::other("Fichier lié ou indisponible."));
        }
        let (info, file) = native::info(&path, read)?;
        if info.id != node.id
            || info.modified != node.modified
            || info.directory != node.folder.is_some()
            || (!info.directory && info.len != node.size.bytes)
            || (read && (info.directory || info.links != 1))
        {
            return Err(io::Error::other(
                "La cible a changé ou possède plusieurs liens. Relancez l’analyse.",
            ));
        }
        Ok((path, file))
    }

    pub fn reveal(&self, i: usize) -> Result<(), String> {
        let (path, _) = self.checked(i, false).map_err(|e| e.to_string())?;
        native::reveal(&path)
    }

    fn reader(&self, i: usize) -> io::Result<File> {
        self.checked(i, true)?
            .1
            .ok_or_else(|| io::Error::other("Lecture impossible."))
    }
}

#[derive(Debug, Default)]
pub struct Matches {
    pub folder: usize,
    pub groups: Vec<Vec<usize>>,
    pub extra_bytes: u64,
    pub skipped: u32,
    pub cancelled: bool,
    pub limited: bool,
}

const CHUNK: usize = 128 * 1024;
const MAX_GROUPS: usize = 500;
const MAX_COPIES: usize = 10_000;

struct Reader<'a> {
    tree: &'a Tree,
    control: &'a Control,
    report: &'a mut dyn FnMut(Progress),
    last: Instant,
    progress: Progress,
    first: Vec<u8>,
    second: Vec<u8>,
}

impl Reader<'_> {
    fn checkpoint(&mut self, n: u64) -> io::Result<()> {
        self.progress.bytes = self.progress.bytes.saturating_add(n);
        if self.last.elapsed() >= Duration::from_millis(150) {
            (self.report)(self.progress);
            self.last = Instant::now();
        }
        if self.control.proceed() {
            Ok(())
        } else {
            Err(io::Error::other("Arrêt demandé."))
        }
    }

    fn digest(&mut self, i: usize) -> io::Result<[u8; 32]> {
        let mut file = self.tree.reader(i)?;
        let mut hash = Sha256::new();
        let mut left = self.tree.nodes[i].size.bytes;
        while left > 0 {
            self.checkpoint(0)?;
            let n = left.min(CHUNK as u64) as usize;
            file.read_exact(&mut self.first[..n])?;
            hash.update(&self.first[..n]);
            self.checkpoint(n as u64)?;
            left -= n as u64;
        }
        self.progress.files += 1;
        Ok(hash.finalize().into())
    }

    fn equal(&mut self, a: usize, b: usize) -> io::Result<bool> {
        if self.tree.nodes[a].id == self.tree.nodes[b].id {
            return Ok(false);
        }
        let mut first = self.tree.reader(a)?;
        let mut second = self.tree.reader(b)?;
        let mut left = self.tree.nodes[a].size.bytes;
        while left > 0 {
            self.checkpoint(0)?;
            let n = left.min(CHUNK as u64) as usize;
            first.read_exact(&mut self.first[..n])?;
            second.read_exact(&mut self.second[..n])?;
            self.checkpoint(2 * n as u64)?;
            if self.first[..n] != self.second[..n] {
                return Ok(false);
            }
            left -= n as u64;
        }
        Ok(first.read(&mut [0])? == 0 && second.read(&mut [0])? == 0)
    }
}

impl Tree {
    /// Explicit second pass only. Size eliminates unique candidates without
    /// opening them. Even a matching digest never suffices to declare a copy.
    pub fn duplicates(
        &self,
        folder: usize,
        control: &Control,
        mut report: impl FnMut(Progress),
    ) -> Matches {
        let mut result = Matches {
            folder,
            ..Matches::default()
        };
        let mut candidates = Vec::new();
        for i in self.range(folder) {
            if !control.proceed() {
                result.cancelled = true;
                return result;
            }
            let node = &self.nodes[i];
            if node.folder.is_none() && node.size.bytes > 0 {
                candidates.push(i);
            }
        }
        let size = |i: &usize| self.nodes[*i].size.bytes;
        candidates.sort_unstable_by_key(|i| (std::cmp::Reverse(size(i)), *i));
        let mut reader = Reader {
            tree: self,
            control,
            report: &mut report,
            last: Instant::now(),
            progress: Progress::default(),
            first: vec![0; CHUNK],
            second: vec![0; CHUNK],
        };
        let mut count = 0;
        'sizes: for chunk in candidates.chunk_by(|a, b| size(a) == size(b)) {
            if !control.proceed() {
                break;
            }
            if chunk.len() < 2 {
                continue;
            }
            let mut hashes = HashMap::<_, (usize, Option<usize>)>::new();
            for &i in chunk {
                if !control.proceed() {
                    break 'sizes;
                }
                let Ok(hash) = reader.digest(i) else {
                    result.skipped += 1;
                    continue;
                };
                let (first, group) = hashes.entry(hash).or_insert((i, None));
                if *first == i {
                    continue;
                }
                if !reader.equal(*first, i).unwrap_or(false) {
                    result.skipped += 1;
                    continue;
                }
                if (group.is_none() && result.groups.len() >= MAX_GROUPS)
                    || count + 1 + usize::from(group.is_none()) > MAX_COPIES
                {
                    result.limited = true;
                    break 'sizes;
                }
                let group = *group.get_or_insert_with(|| {
                    result.groups.push(vec![*first]);
                    count += 1;
                    result.groups.len() - 1
                });
                result.groups[group].push(i);
                result.extra_bytes = result.extra_bytes.saturating_add(size(&i));
                count += 1;
            }
        }
        result.cancelled = control.cancelled();
        result.groups.sort_unstable_by_key(|g| {
            std::cmp::Reverse(size(&g[0]).saturating_mul((g.len() - 1) as u64))
        });
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(items: HashMap<OsString, u64>) -> Snapshot {
        Snapshot {
            root: PathBuf::from("Sample"),
            id: Identity(1, 2),
            at: SystemTime::now(),
            totals: Counts::default(),
            partial: false,
            items,
        }
    }

    #[test]
    fn large_snapshot_keeps_only_the_hundred_largest_absolute_deltas() {
        let first = snapshot(
            (0..50_000)
                .map(|k| (OsString::from(format!("a{k}")), k + 1))
                .collect(),
        );
        let next = snapshot(
            (0..50_000)
                .map(|k| (OsString::from(format!("b{k}")), 2 * (k + 1)))
                .collect(),
        );
        let diff = next.difference(&first).unwrap();
        assert_eq!(diff.count, 100_000);
        assert_eq!(diff.changes.len(), 100);
        assert_eq!(diff.changes[0].after, 100_000);
        assert_eq!(diff.changes[99].after, 99_802);
        assert!(
            diff.changes
                .windows(2)
                .all(|pair| pair[0].after > pair[1].after)
        );
    }

    #[test]
    fn refuses_changed_identity_or_timestamp_even_with_equal_length() {
        let dir = tempfile::tempdir().unwrap();
        #[cfg(unix)]
        let root = dir.path().canonicalize().unwrap();
        #[cfg(windows)]
        let root = dir.path().to_path_buf();
        let file = root.join("original.bin");
        fs::write(&file, b"1234").unwrap();
        let tree = scan(root.clone(), &Control::default(), |_| {}).unwrap();
        assert!(tree.checked(1, false).is_ok());
        fs::rename(&file, root.join("backup.bin")).unwrap();
        fs::write(&file, b"abcd").unwrap();
        File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(tree.nodes[1].modified)
            .unwrap();
        assert!(tree.checked(1, false).is_err());
        let tree = scan(root, &Control::default(), |_| {}).unwrap();
        let i = tree
            .nodes
            .iter()
            .position(|n| n.name == "original.bin")
            .unwrap();
        File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(tree.nodes[i].modified - Duration::from_secs(60))
            .unwrap();
        assert!(tree.checked(i, false).is_err());
    }
}
