use super::*;
use std::{
    collections::HashSet,
    sync::{
        Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};

// Bound memory even on a very large or actively changing filesystem.
const MAX_ITEMS: usize = 1_000_000;
const MAX_NAMES: usize = 64 * 1024 * 1024;
const MAX_DEPTH: usize = 192;

#[derive(Debug, Default)]
pub struct Control {
    cancel: AtomicBool,
    paused: Mutex<bool>,
    wake: Condvar,
}

impl Control {
    pub fn pause(&self, value: bool) {
        *self.paused.lock().unwrap() = value;
        self.wake.notify_all();
    }

    pub fn stop(&self) {
        self.cancel.store(true, Ordering::Release);
        self.pause(false);
    }

    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Acquire)
    }

    pub(super) fn proceed(&self) -> bool {
        let _guard = self
            .wake
            .wait_while(self.paused.lock().unwrap(), |p| *p && !self.cancelled())
            .unwrap();
        !self.cancelled()
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Progress {
    pub files: u32,
    pub folders: u32,
    pub bytes: u64,
    pub skipped: Skipped,
}

impl Skipped {
    fn error(&mut self, e: io::Error) {
        // windows-rs may wrap ERROR_ACCESS_DENIED as its HRESULT.
        if e.kind() == io::ErrorKind::PermissionDenied
            || e.raw_os_error() == Some(0x80070005u32 as i32)
        {
            self.denied += 1;
        } else {
            self.unavailable += 1;
        }
    }
}

impl Tree {
    fn finish_folder(&mut self, index: usize) {
        let end = self.nodes.len();
        let mut dir = self.nodes[index].folder.take().unwrap();
        dir.end = end;
        dir.children.sort_unstable_by(|&a, &b| {
            let (a, b) = (&self.nodes[a], &self.nodes[b]);
            b.size
                .bytes
                .cmp(&a.size.bytes)
                .then_with(|| a.name.cmp(&b.name))
        });
        let mut sum = Counts::default();
        for &id in &dir.children {
            let v = self.nodes[id].size;
            sum.bytes = sum.bytes.saturating_add(v.bytes);
            sum.allocated = sum.allocated.saturating_add(v.allocated);
            sum.files += v.files;
        }
        self.nodes[index].size = sum;
        self.nodes[index].folder = Some(dir);
    }
}

pub fn scan(
    root: PathBuf,
    control: &Control,
    progress: impl FnMut(Progress),
) -> Result<Tree, String> {
    inventory(root, control, progress, MAX_ITEMS)
}

pub(super) fn inventory(
    root: PathBuf,
    control: &Control,
    progress: impl FnMut(Progress),
    limit: usize,
) -> Result<Tree, String> {
    filtered_inventory(root, control, progress, limit, |_| true)
}

fn totals_skipped(skipped: &Skipped) -> usize {
    (skipped.aliases + skipped.unavailable + skipped.denied + skipped.excluded) as usize
}

pub(super) fn filtered_inventory(
    root: PathBuf,
    control: &Control,
    mut progress: impl FnMut(Progress),
    limit: usize,
    visit_folder: impl Fn(&std::ffi::OsStr) -> bool,
) -> Result<Tree, String> {
    let start = Instant::now();
    check_directory(&root).map_err(|e| e.to_string())?;
    let (info, _) = native::info(&root, false).map_err(|e| e.to_string())?;
    if !info.directory {
        return Err("Le dossier a changé.".into());
    }
    let entries = fs::read_dir(&root).map_err(|e| format!("Lecture impossible : {e}"))?;
    let mut path = root.clone();
    let mut tree = Tree {
        at: SystemTime::now(),
        elapsed: Duration::ZERO,
        nodes: vec![Node {
            name: root.as_os_str().to_owned(),
            parent: 0,
            id: info.id,
            modified: info.modified,
            size: Counts::default(),
            folder: Some(Box::default()),
        }],
        root,
        skipped: Skipped::default(),
    };
    let mut stack = vec![(0, entries)];
    let mut hardlinks = HashSet::new();
    let mut totals = Progress {
        folders: 1,
        ..Progress::default()
    };
    let mut name_bytes = 0;
    let mut last = start;
    progress(totals);

    // Keep only one directory iterator per level. Children are completed
    // before visiting siblings, even when a scan is stopped halfway through.
    while let Some((parent, entries)) = stack.last_mut() {
        if !control.proceed() {
            tree.skipped.cancelled = true;
            break;
        }
        if last.elapsed() >= Duration::from_millis(150) {
            totals.skipped = tree.skipped;
            progress(totals);
            last = Instant::now();
        }
        let Some(entry) = entries.next() else {
            tree.finish_folder(*parent);
            stack.pop();
            path.pop();
            continue;
        };
        let parent = *parent;
        if tree.nodes.len() + totals_skipped(&tree.skipped) >= limit {
            tree.skipped.limited = true;
            break;
        }
        let entry = match entry {
            Ok(entry) => entry,
            Err(e) => {
                tree.skipped.error(e);
                continue;
            }
        };
        let meta = match entry.metadata() {
            Ok(meta) => meta,
            Err(e) => {
                tree.skipped.error(e);
                continue;
            }
        };
        if excluded(&meta) || !(meta.is_dir() || meta.is_file()) {
            tree.skipped.excluded += 1;
            continue;
        }
        let name = entry.file_name();
        if meta.is_dir() && !visit_folder(&name) {
            tree.skipped.excluded += 1;
            continue;
        }
        name_bytes += name.len();
        if name_bytes > MAX_NAMES {
            tree.skipped.limited = true;
            break;
        }
        path.push(&name);
        let info = match native::info(&path, false) {
            Ok((info, _)) if info.directory == meta.is_dir() => info,
            Ok(_) => {
                tree.skipped.unavailable += 1;
                path.pop();
                continue;
            }
            Err(e) => {
                tree.skipped.error(e);
                path.pop();
                continue;
            }
        };
        if !info.directory && info.links > 1 && !hardlinks.insert(info.id) {
            tree.skipped.aliases += 1;
            path.pop();
            continue;
        }
        let index = tree.nodes.len();
        let (size, folder) = if info.directory {
            totals.folders += 1;
            (Counts::default(), Some(Box::default()))
        } else {
            totals.files += 1;
            totals.bytes = totals.bytes.saturating_add(info.len);
            (
                Counts {
                    bytes: info.len,
                    allocated: info.allocated,
                    files: 1,
                },
                None,
            )
        };
        tree.nodes.push(Node {
            name,
            parent,
            size,
            id: info.id,
            modified: info.modified,
            folder,
        });
        tree.nodes[parent]
            .folder
            .as_mut()
            .unwrap()
            .children
            .push(index);
        if info.directory {
            if stack.len() >= MAX_DEPTH {
                tree.skipped.limited = true;
            } else {
                match fs::read_dir(&path) {
                    Ok(entries) => {
                        stack.push((index, entries));
                        continue;
                    }
                    Err(e) => tree.skipped.error(e),
                }
            }
            tree.finish_folder(index);
        }
        path.pop();
    }
    while let Some((i, _)) = stack.pop() {
        tree.finish_folder(i);
    }
    tree.elapsed = start.elapsed();
    Ok(tree)
}
