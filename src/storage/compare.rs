use super::*;
use sha2::{Digest, Sha256};
use std::{collections::HashMap, io::Read, time::Instant};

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

impl Tree {
    /// Compare direct children, including the recursive size of each folder.
    /// The previous tree can be dropped as soon as these rows are computed.
    pub fn difference(&self, before: &Tree) -> Option<Difference> {
        if self.root != before.root
            || self.nodes[0].id != before.nodes[0].id
            || self.skipped.cancelled
            || before.skipped.cancelled
        {
            return None;
        }
        let mut old: HashMap<_, _> = before
            .children(0)
            .iter()
            .map(|&i| {
                let item = &before.nodes[i];
                (&item.name, item.size.bytes)
            })
            .collect();
        let mut changes = Vec::new();
        for &i in self.children(0) {
            let item = &self.nodes[i];
            let then = old.remove(&item.name).unwrap_or_default();
            if then != item.size.bytes {
                changes.push(Change {
                    name: item.name.clone(),
                    before: then,
                    after: item.size.bytes,
                });
            }
        }
        changes.extend(
            old.into_iter()
                .filter(|(_, n)| *n > 0)
                .map(|(name, before)| Change {
                    name: name.clone(),
                    before,
                    after: 0,
                }),
        );
        let count = changes.len();
        changes.sort_unstable_by(|a, b| {
            b.after
                .abs_diff(b.before)
                .cmp(&a.after.abs_diff(a.before))
                .then_with(|| a.name.cmp(&b.name))
        });
        changes.truncate(100);
        Some(Difference {
            at: before.at,
            total_before: before.nodes[0].size,
            partial: self.skipped.partial() || before.skipped.partial(),
            changes,
            count,
        })
    }

    fn checked(&self, i: usize, read: bool) -> io::Result<(PathBuf, Option<File>)> {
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
                if (group.is_none() && result.groups.len() >= MAX_GROUPS) || count + 2 > MAX_COPIES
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
