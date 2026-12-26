use super::compare::Snapshot;
use super::*;
use iced::{Task, futures::channel::mpsc};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Folders,
    Largest,
    Changes,
    Duplicates,
    Games,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Work {
    Volumes,
    Pick,
    Scan,
    Filter,
    Games,
    Duplicates,
    Reveal,
    SaveList,
    SavePreview,
    Prepare,
    Change,
}

impl Work {
    pub fn label(self) -> &'static str {
        match self {
            Self::Volumes => "Lecture des volumes",
            Self::Pick => "Sélection du dossier",
            Self::Scan => "Analyse du stockage",
            Self::Filter => "Filtrage des fichiers",
            Self::Games => "Classement des dossiers de jeux",
            Self::Duplicates => "Comparaison des fichiers",
            Self::Reveal => "Ouverture de l’emplacement",
            Self::SaveList => "Lecture des copies de parties",
            Self::SavePreview => "Vérification des sauvegardes",
            Self::Prepare => "Vérification du fichier",
            Self::Change => "Opération sur les fichiers",
        }
    }

    pub fn stoppable(self) -> bool {
        matches!(
            self,
            Self::Scan | Self::Duplicates | Self::Filter | Self::Games | Self::SavePreview
        )
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    Refresh,
    Pick,
    Path(String),
    Scan,
    Drive(usize),
    Pause,
    Stop,
    Visit(usize),
    Select(usize),
    Reveal(usize),
    Prepare(usize, Action),
    Saves,
    BrowseDisk,
    PreviewBackup,
    PreviewRestore(usize, bool),
    RevealCopy,
    Confirm,
    Cancel,
    Tab(Tab),
    Page(usize),
    Extension(String),
    Minimum(String),
    Age(String),
    GamesQuery(String),
    KnownGames(bool),
    GameDetails(usize),
    Apply,
    Compare,
    Progress(Progress),
    Finish(Result<Outcome, String>),
}

#[derive(Debug, Clone)]
pub enum Outcome {
    Volumes(Vec<Volume>),
    Picked(Option<PathBuf>),
    Scanned(Arc<Tree>, Option<Arc<Snapshot>>, Option<Arc<Difference>>),
    Largest(Vec<usize>),
    Games(Arc<Library>),
    Compared(Arc<Matches>),
    Revealed,
    Prepared(Option<Plan>),
    Copies(Vec<saves::Copy>),
    SavePlan(Arc<saves::Plan>),
    Copied(PathBuf, saves::Mode),
    Changed(String),
}

#[derive(Default)]
pub struct Panel {
    pub volumes: Vec<Volume>,
    pub input: String,
    pub tree: Option<Arc<Tree>>,
    pub changes: Option<Arc<Difference>>,
    baseline: Option<Arc<Snapshot>>,
    pub matches: Option<Arc<Matches>>,
    pub folder: usize,
    pub selected: Option<usize>,
    pub tab: Tab,
    pub page: usize,
    pub extension: String,
    pub minimum: String,
    pub age: String,
    pub largest: Vec<usize>,
    pub games: Option<Arc<Library>>,
    pub games_query: String,
    pub known_games: bool,
    pub game_rows: Vec<usize>,
    pub game_details: Option<usize>,
    pub filtered: bool,
    pub work: Option<Work>,
    pub progress: Progress,
    pub paused: bool,
    pub error: Option<String>,
    pub plan: Option<Plan>,
    pub saves_open: bool,
    pub save_input: String,
    pub copies: Vec<saves::Copy>,
    pub save_plan: Option<Arc<saves::Plan>>,
    pub last_copy: Option<PathBuf>,
    pub result: Option<String>,
    control: Arc<Control>,
}

impl Drop for Panel {
    fn drop(&mut self) {
        self.control.stop();
    }
}

#[derive(Debug)]
struct Filter {
    extension: String,
    bytes: u64,
    age: Duration,
}

impl Filter {
    fn parse(panel: &Panel) -> Result<Self, String> {
        let amount = |value: &str, unit: u64| {
            if value.trim().is_empty() {
                return Ok(0);
            }
            value
                .trim()
                .parse::<u64>()
                .ok()
                .and_then(|n| n.checked_mul(unit))
                .ok_or_else(|| {
                    "Saisissez des nombres entiers positifs pour la taille et l’âge.".to_string()
                })
        };
        Ok(Self {
            extension: panel
                .extension
                .trim()
                .trim_start_matches('.')
                .to_lowercase(),
            bytes: amount(&panel.minimum, 1024 * 1024)?,
            age: Duration::from_secs(amount(&panel.age, 86_400)?),
        })
    }

    fn largest(&self, tree: &Tree, folder: usize, control: &Control) -> Vec<usize> {
        let mut files = Vec::new();
        for i in tree.range(folder) {
            if control.cancelled() {
                return Vec::new();
            }
            let item = &tree.nodes[i];
            if item.folder.is_some()
                || item.size.bytes < self.bytes
                || tree.at.duration_since(item.modified).unwrap_or_default() < self.age
            {
                continue;
            }
            if !self.extension.is_empty()
                && !Path::new(&item.name)
                    .extension()
                    .is_some_and(|s| s.to_string_lossy().to_lowercase() == self.extension)
            {
                continue;
            }
            files.push(i);
        }
        let order = |&i: &usize| (std::cmp::Reverse(tree.nodes[i].size.bytes), i);
        if files.len() > 100 {
            files.select_nth_unstable_by_key(100, order);
            files.truncate(100);
        }
        files.sort_unstable_by_key(order);
        files
    }
}

pub const PAGE_SIZE: usize = 12;

impl Panel {
    fn reset_games(&mut self) {
        self.games = None;
        self.game_details = None;
        self.games_query.clear();
        self.known_games = false;
        self.game_rows.clear();
    }

    fn filter_games(&mut self) {
        self.game_details = None;
        self.page = 0;
        self.game_rows.clear();
        if let (Some(tree), Some(library)) = (&self.tree, &self.games) {
            let query = self.games_query.trim().to_lowercase();
            for (row, item) in library.items.iter().enumerate() {
                if (!self.known_games || item.kind.known())
                    && (query.is_empty()
                        || item.kind.label().to_lowercase().contains(&query)
                        || tree.nodes[item.index]
                            .name
                            .to_string_lossy()
                            .to_lowercase()
                            .contains(&query))
                {
                    self.game_rows.push(row);
                }
            }
        }
    }

    pub fn running(&self) -> bool {
        self.work.is_some()
    }

    pub fn previewing(&self) -> bool {
        self.plan.is_some() || self.save_plan.is_some()
    }

    pub fn dismiss(&mut self) -> bool {
        self.plan.take().is_some() | self.save_plan.take().is_some()
    }

    pub fn stopping(&self) -> bool {
        self.running() && self.control.cancelled()
    }

    pub fn cancel(&self) {
        self.control.stop();
    }

    pub fn rows(&self) -> usize {
        let Some(tree) = self.tree.as_ref() else {
            return 0;
        };
        match self.tab {
            Tab::Folders => tree.children(self.folder).len(),
            Tab::Largest if !self.filtered => 0,
            Tab::Largest => self.largest.len(),
            Tab::Changes => self.changes.as_ref().map_or(0, |diff| diff.changes.len()),
            Tab::Duplicates => self.matches.as_ref().map_or(0, |m| m.groups.len()),
            Tab::Games => self.game_rows.len(),
        }
    }

    fn task(
        &mut self,
        work: Work,
        f: impl FnOnce(&Control, &dyn Fn(Progress)) -> Result<Outcome, String> + Send + 'static,
    ) -> Task<Message> {
        let (sender, stream) = mpsc::unbounded();
        self.control = Arc::default();
        self.work = Some(work);
        self.progress = Progress::default();
        self.error = None;
        self.result = None;
        self.paused = false;
        let control = self.control.clone();
        let launch = std::thread::Builder::new()
            .name("sentinel-storage".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    f(&control, &|p| {
                        if sender.unbounded_send(Message::Progress(p)).is_err() {
                            control.stop();
                        }
                    })
                }))
                .unwrap_or_else(|_| Err("Lecture interrompue. Relancez l’analyse.".into()));
                let _ = sender.unbounded_send(Message::Finish(result));
            });
        if let Err(e) = launch {
            self.work = None;
            self.error = Some(e.to_string());
            return Task::none();
        }
        Task::stream(stream)
    }

    fn finish(&mut self, result: Result<Outcome, String>) {
        self.work = None;
        self.paused = false;
        match result {
            Err(e) => self.error = Some(e),
            Ok(Outcome::Volumes(list)) => {
                if self.input.is_empty()
                    && let Some(v) = list.first()
                {
                    self.input = v.root.display().to_string();
                }
                self.volumes = list;
            }
            Ok(Outcome::Picked(Some(path))) if self.saves_open => {
                self.save_input = path.display().to_string()
            }
            Ok(Outcome::Picked(Some(path))) => self.input = path.display().to_string(),
            Ok(Outcome::Picked(None) | Outcome::Revealed) => (),
            Ok(Outcome::Prepared(plan)) => self.plan = plan,
            Ok(Outcome::Copies(copies)) => self.copies = copies,
            Ok(Outcome::SavePlan(plan)) if !self.control.cancelled() => self.save_plan = Some(plan),
            Ok(Outcome::SavePlan(_)) => self.error = Some("Aperçu interrompu.".into()),
            Ok(Outcome::Copied(path, mode)) => {
                if mode == saves::Mode::Backup {
                    self.copies.insert(
                        0,
                        saves::Copy {
                            path: path.clone(),
                            created: SystemTime::now(),
                        },
                    );
                }
                self.result = Some(format!(
                    "Copie vérifiée : {}. Le dossier du jeu est inchangé.",
                    path.display()
                ));
                self.last_copy = Some(path);
            }
            Ok(Outcome::Changed(result)) => {
                self.reset_games();
                self.result = Some(result);
                self.tree = None;
                self.changes = None;
                self.matches = None;
                self.selected = None;
                self.folder = 0;
                self.page = 0;
                self.largest.clear();
                self.filtered = false;
            }
            Ok(Outcome::Scanned(tree, snapshot, changes)) => {
                self.reset_games();
                if snapshot.is_some() {
                    self.baseline = snapshot;
                }
                self.tree = Some(tree);
                self.changes = changes;
                self.folder = 0;
                self.page = 0;
                self.selected = None;
                self.tab = self::Tab::Folders;
                self.matches = None;
                self.filtered = false;
                self.largest.clear();
            }
            Ok(Outcome::Compared(groups)) => {
                self.matches = Some(groups);
                self.page = 0;
                self.selected = None;
            }
            Ok(Outcome::Games(games)) if !self.control.cancelled() => {
                self.games = Some(games);
                self.filter_games();
            }
            Ok(Outcome::Games(_)) => self.error = Some("Classement interrompu.".into()),
            Ok(Outcome::Largest(files)) => {
                self.largest = files;
                self.filtered = !self.control.cancelled();
                self.page = 0;
                self.selected = None;
            }
        }
    }

    pub fn update(&mut self, msg: Message, available: bool) -> Task<Message> {
        use Message::*;
        if crate::store::ENABLED
            && matches!(
                msg,
                Prepare(..)
                    | Confirm
                    | Saves
                    | BrowseDisk
                    | PreviewBackup
                    | PreviewRestore(..)
                    | RevealCopy
            )
        {
            return Task::none();
        }
        if let Some(work) = self.work {
            match msg {
                Pause if matches!(work, Work::Scan | Work::Duplicates) && !self.stopping() => {
                    self.paused = !self.paused;
                    self.control.pause(self.paused);
                }
                Stop if work.stoppable() => {
                    self.paused = false;
                    self.cancel();
                }
                Progress(p) => self.progress = p,
                Finish(result) => self.finish(result),
                _ => (),
            }
            return Task::none();
        }
        if self.save_plan.is_some() {
            match msg {
                Cancel => self.save_plan = None,
                Confirm if available => {
                    let plan = self.save_plan.take().unwrap();
                    return self.task(Work::Change, move |_, report| {
                        let dest = plan.apply(report)?;
                        Ok(Outcome::Copied(dest, plan.mode))
                    });
                }
                _ => (),
            }
            return Task::none();
        }
        if self.plan.is_some() {
            match msg {
                Cancel => self.plan = None,
                Confirm if available => {
                    let plan = self.plan.take().unwrap();
                    return self.task(Work::Change,move |_,_| {
                        plan.apply()?;
                        Ok(Outcome::Changed(match plan.target {
                            Some(path) => format!("Fichier déplacé vers {}. Relancez l’analyse pour actualiser les tailles.",path.display()),
                            None => "Fichier envoyé à la corbeille Windows. Il reste récupérable et occupe encore de l’espace.".into()
                        }))
                    });
                }
                _ => (),
            }
            return Task::none();
        }
        let folder = self.folder;
        match msg {
            Saves if available => {
                if !self.saves_open {
                    self.save_input.clear();
                    self.saves_open = true;
                }
                self.copies.clear();
                return self.task(Work::SaveList, |_, _| saves::list().map(Outcome::Copies));
            }
            BrowseDisk if self.saves_open => {
                self.saves_open = false;
                self.result = None;
                self.error = None;
            }
            PreviewBackup | PreviewRestore(..) if available && self.saves_open => {
                let path = PathBuf::from(self.save_input.trim());
                let (source, compare, mode) = match msg {
                    PreviewRestore(i, compare) => {
                        let Some(copy) = self.copies.get(i) else {
                            return Task::none();
                        };
                        (
                            copy.path.clone(),
                            compare.then_some(path),
                            saves::Mode::Restore,
                        )
                    }
                    _ => (path, None, saves::Mode::Backup),
                };
                return self.task(Work::SavePreview, move |control, report| {
                    saves::Plan::preview(source, compare, mode, control, report)
                        .map(Arc::new)
                        .map(Outcome::SavePlan)
                });
            }
            RevealCopy if available && self.saves_open => {
                if let Some(copy) = self.last_copy.clone() {
                    return self.task(Work::Reveal, move |_, _| {
                        saves::reveal(&copy)?;
                        Ok(Outcome::Revealed)
                    });
                }
            }
            Path(s) if self.saves_open => self.save_input = s,
            Refresh if available => {
                return self.task(Work::Volumes, |_, _| {
                    Ok(Outcome::Volumes(native::volumes()))
                });
            }
            Pick if available => {
                return self.task(Work::Pick, |_, _| native::pick().map(Outcome::Picked));
            }
            Path(s) => self.input = s,
            Drive(i) => {
                if let Some(v) = self.volumes.get(i) {
                    self.input = v.root.display().to_string();
                }
            }
            Scan if available && !self.input.trim().is_empty() => {
                let root = PathBuf::from(self.input.trim());
                let previous = self.baseline.clone();
                return self.task(Work::Scan, move |control, report| {
                    let tree = scan(root, control, report)?;
                    let snapshot = tree.snapshot().map(Arc::new);
                    let changes = snapshot
                        .as_ref()
                        .zip(previous.as_ref())
                        .and_then(|(current, old)| current.difference(old))
                        .map(Arc::new);
                    Ok(Outcome::Scanned(Arc::new(tree), snapshot, changes))
                });
            }
            Visit(i)
                if self
                    .tree
                    .as_ref()
                    .is_some_and(|t| t.nodes.get(i).is_some_and(|n| n.folder.is_some())) =>
            {
                self.folder = i;
                self.reset_games();
                self.tab = self::Tab::Folders;
                self.page = 0;
                self.selected = None;
                self.filtered = false;
                self.matches = None;
                self.largest.clear();
            }
            Select(i)
                if self.tab != self::Tab::Games
                    && self.tree.as_ref().is_some_and(|t| i < t.nodes.len()) =>
            {
                self.selected = (self.selected != Some(i)).then_some(i);
            }
            Reveal(i) if available && self.selected == Some(i) => {
                if let Some(tree) = self.tree.clone() {
                    return self.task(Work::Reveal, move |_, _| {
                        tree.reveal(i).map(|_| Outcome::Revealed)
                    });
                }
            }
            Prepare(i, action)
                if available && self.tab != self::Tab::Games && self.selected == Some(i) =>
            {
                if let Some(tree) = self.tree.clone() {
                    return self.task(Work::Prepare, move |_, _| {
                        let destination = if action == Action::Move {
                            let Some(dir) = native::pick()? else {
                                return Ok(Outcome::Prepared(None));
                            };
                            Some(dir)
                        } else {
                            None
                        };
                        tree.prepare(i, destination)
                            .map(|p| Outcome::Prepared(Some(p)))
                    });
                }
            }
            Page(p) if p < self.rows().div_ceil(PAGE_SIZE) => {
                self.game_details = None;
                self.page = p;
                self.selected = None;
            }
            Tab(tab) => {
                self.game_details = None;
                self.page = 0;
                self.tab = tab;
                self.selected = None;
                if tab == self::Tab::Largest && !self.filtered {
                    return self.update(Apply, available);
                }
                if tab == self::Tab::Games
                    && self.games.is_none()
                    && available
                    && let Some(tree) = self.tree.clone()
                {
                    return self.task(Work::Games, move |control, _| {
                        tree.games(folder, control)
                            .map(Arc::new)
                            .map(Outcome::Games)
                    });
                }
            }
            GamesQuery(s) if self.tab == self::Tab::Games => {
                self.games_query = s.chars().take(100).collect();
                self.filter_games();
            }
            KnownGames(known) if self.tab == self::Tab::Games => {
                self.known_games = known;
                self.filter_games();
            }
            GameDetails(row)
                if self.tab == self::Tab::Games
                    && self
                        .game_rows
                        .iter()
                        .skip(self.page * PAGE_SIZE)
                        .take(PAGE_SIZE)
                        .any(|&i| i == row) =>
            {
                self.game_details = (self.game_details != Some(row)).then_some(row);
            }
            Extension(s) => {
                self.extension = s.chars().take(255).collect();
                self.filtered = false;
            }
            Minimum(s) => {
                self.minimum = s.chars().take(24).collect();
                self.filtered = false;
            }
            Age(s) => {
                self.age = s.chars().take(24).collect();
                self.filtered = false;
            }
            Apply if self.tab == self::Tab::Largest => {
                if let Some(tree) = self.tree.clone() {
                    match Filter::parse(self) {
                        Ok(filter) => {
                            return self.task(Work::Filter, move |control, _| {
                                Ok(Outcome::Largest(filter.largest(&tree, folder, control)))
                            });
                        }
                        Err(e) => self.error = Some(e),
                    }
                }
            }
            Compare if available && self.tab == self::Tab::Duplicates => {
                if let Some(tree) = self.tree.clone() {
                    return self.task(Work::Duplicates, move |control, report| {
                        Ok(Outcome::Compared(Arc::new(
                            tree.duplicates(folder, control, report),
                        )))
                    });
                }
            }
            _ => (),
        }
        Task::none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn top_100_scoped_to_folder_respects_filters_and_rejects_overflow() {
        let temp = tempfile::tempdir().unwrap();
        #[cfg(unix)]
        let root = temp.path().canonicalize().unwrap();
        #[cfg(windows)]
        let root = temp.path().to_path_buf();
        let sub = root.join("sub");
        fs::create_dir(&sub).unwrap();
        for n in 1..=105 {
            fs::write(sub.join(format!("{n}.bin")), vec![1; n]).unwrap();
        }
        let big = File::create(root.join("image.ISO")).unwrap();
        big.set_len(2 * 1024 * 1024).unwrap();
        big.set_modified(SystemTime::now() - Duration::from_secs(3 * 86_400))
            .unwrap();
        drop(big);
        let control = Control::default();
        let tree = scan(root, &control, |_| {}).unwrap();
        let mut panel = Panel::default();
        let all = Filter::parse(&panel).unwrap().largest(&tree, 0, &control);
        assert_eq!(all.len(), 100);
        assert_eq!(tree.nodes[all[0]].name, "image.ISO");
        let index = tree.nodes.iter().position(|n| n.name == "sub").unwrap();
        let sub = Filter::parse(&panel)
            .unwrap()
            .largest(&tree, index, &control);
        assert_eq!(tree.nodes[sub[0]].name, "105.bin");
        assert_eq!(tree.nodes[sub[99]].name, "6.bin");
        panel.extension = ".iso".into();
        panel.age = "2".into();
        panel.minimum = "2".into();
        assert_eq!(
            Filter::parse(&panel).unwrap().largest(&tree, 0, &control),
            vec![all[0]]
        );
        panel.age = "4".into();
        assert!(
            Filter::parse(&panel)
                .unwrap()
                .largest(&tree, 0, &control)
                .is_empty()
        );
        panel.age = u64::MAX.to_string();
        assert!(Filter::parse(&panel).is_err());
    }
}
