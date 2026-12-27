//! Local inventory; nothing found here is executed, opened as a shortcut
//! or forwarded to another account. Optional sources can fail independently.
mod change;
mod tasks;
use super::{
    events,
    inventory::{field, query},
    known_folder, trust,
};
use crate::{
    cleanup::is_link,
    model::{Level, Progress, ResultSet},
    startup::{
        Item, Metrics, Report, Source, State, clean, executable, fixed_path, metric_key, signal,
    },
};
use ::windows::{
    Win32::{
        Storage::FileSystem::GetDriveTypeW,
        System::Environment::ExpandEnvironmentStringsW,
        UI::Shell::{FOLDERID_CommonStartup, FOLDERID_Profile, FOLDERID_Startup},
    },
    core::HSTRING,
};
use std::{collections::HashMap, fs, io::ErrorKind, path::Path};
use winreg::{RegKey, RegValue, enums::*};
use wmi::WMIConnection;

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const ONCE: &str = r"Software\Microsoft\Windows\CurrentVersion\RunOnce";
const POLICY: &str = r"Software\Microsoft\Windows\CurrentVersion\Policies\Explorer\Run";
const MAX_ENTRIES: usize = 1500;
const LIMIT: &str = "Certaines entrées dépassent la limite de lecture.";
const UNREADABLE: &str = "Certaines entrées du registre ne sont pas lisibles.";

fn approved_path(source: Source) -> Option<&'static str> {
    match source {
        Source::Account | Source::Machine => {
            Some(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run")
        }
        Source::Machine32 => {
            Some(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run32")
        }
        Source::Folder | Source::CommonFolder => Some(
            r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder",
        ),
        _ => None,
    }
}

fn command(raw: &RegValue<'_>) -> Option<String> {
    if !matches!(raw.vtype, REG_SZ | REG_EXPAND_SZ)
        || raw.bytes.len() > 8192
        || !raw.bytes.len().is_multiple_of(2)
    {
        return None;
    }
    let words = raw
        .bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|p| u16::from_le_bytes([p[0], p[1]]))
        .collect::<Vec<_>>();
    let v = String::from_utf16(words.strip_suffix(&[0])?).ok()?;
    (!v.is_empty() && !v.contains('\0')).then_some(v)
}

fn expand(value: &str) -> String {
    if !value.contains('%') {
        return value.into();
    }
    let mut buffer = [0; 1024];
    let len =
        unsafe { ExpandEnvironmentStringsW(&HSTRING::from(value), Some(&mut buffer)) } as usize;
    if len == 0 || len > buffer.len() {
        return String::new();
    }
    String::from_utf16(&buffer[..len - 1]).unwrap_or_default()
}

fn on_disk(path: &Path) -> bool {
    let Some(text) = path.to_str().filter(|s| fixed_path(s)) else {
        return false;
    };
    // DRIVE_FIXED. Do not query targets on removable or mapped network drives.
    let drive = HSTRING::from(&text[..3]);
    (unsafe { GetDriveTypeW(&drive) }) == 3
        && !text[3..].split('\\').any(|part| {
            let base = part
                .split('.')
                .next()
                .unwrap_or("")
                .trim_end()
                .to_ascii_uppercase();
            matches!(
                base.as_str(),
                "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
            ) || ((base.starts_with("COM") || base.starts_with("LPT")) && base.chars().count() == 4)
        })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Local {
    File,
    Folder,
    Missing,
}

// Walk from the disk root, stopping before any reparse point.
fn local_kind(path: &Path) -> Option<Local> {
    if !on_disk(path) {
        return None;
    }
    for entry in path.ancestors().collect::<Vec<_>>().into_iter().rev() {
        let meta = match fs::symlink_metadata(entry) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Some(Local::Missing),
            Err(_) => return None,
            Ok(meta) => meta,
        };
        if is_link(&meta) || (entry != path && !meta.is_dir()) {
            return None;
        }
        if entry == path {
            return if meta.is_file() {
                Some(Local::File)
            } else if meta.is_dir() {
                Some(Local::Folder)
            } else {
                None
            };
        }
    }
    None
}

fn item(name: &str, source: Source, target: String, state: State) -> Item {
    let review = signal(&target);
    Item {
        name: clean(name, 140),
        source,
        target: clean(&target, 1024),
        state,
        publisher: None,
        review,
        detail: None,
        metrics: Metrics::default(),
        change: None,
    }
}

fn registry(report: &mut Report, root: &RegKey, path: &str, source: Source, view: u32) {
    let key = match root.open_subkey_with_flags(path, KEY_QUERY_VALUE | view) {
        Ok(key) => key,
        Err(e) if e.kind() == ErrorKind::NotFound => return,
        Err(_) => {
            report.partial(UNREADABLE);
            return;
        }
    };
    for (index, value) in key.enum_values().enumerate() {
        if index >= 256 || report.items.len() >= MAX_ENTRIES {
            report.partial(LIMIT);
            break;
        }
        let Ok((name, raw)) = value else {
            report.partial(UNREADABLE);
            continue;
        };
        let state = change::status(root, source, &name);
        let cmd = command(&raw);
        let target = cmd
            .as_deref()
            .and_then(executable)
            .map(expand)
            .unwrap_or_default();
        let mut row = item(&name, source, target, state);
        if row.target.is_empty() {
            row.review = Some("Commande indirecte ou chemin ambigu · non exécuté");
        } else if matches!(
            source,
            Source::Account | Source::Machine | Source::Machine32 | Source::Once
        ) {
            let path = Path::new(&row.target);
            match local_kind(path) {
                Some(Local::File) if index < 100 => {
                    if let Ok((_file, org)) = trust::signed_file(path) {
                        if !crate::store::ENABLED
                            && source == Source::Account
                            && row.review.is_none()
                            && name == row.name
                        {
                            row.change = change::offer(root, &name, &raw, &row.target, &org);
                        }
                        row.publisher = Some(clean(&org, 120));
                    } else {
                        row.review.get_or_insert(
                            "Signature non confirmée localement · vérifiez l’éditeur",
                        );
                    }
                }
                Some(Local::Missing | Local::Folder) => {
                    row.review = Some("Exécutable local introuvable")
                }
                _ => row.detail = Some("Chemin ou signature non vérifié"),
            }
        }
        report.items.push(row);
    }
}

fn folders(report: &mut Report) {
    for (id, source, hive) in [
        (FOLDERID_Startup, Source::Folder, HKEY_CURRENT_USER),
        (
            FOLDERID_CommonStartup,
            Source::CommonFolder,
            HKEY_LOCAL_MACHINE,
        ),
    ] {
        let root = RegKey::predef(hive);
        let path = known_folder(&id)
            .ok()
            .filter(|dir| local_kind(dir) == Some(Local::Folder));
        let Some(files) = path.and_then(|dir| fs::read_dir(dir).ok()) else {
            report.partial("Un dossier de démarrage est absent, redirigé ou inaccessible.");
            continue;
        };
        for (index, entry) in files.enumerate() {
            if index >= 256 || report.items.len() >= MAX_ENTRIES {
                report.partial(LIMIT);
                break;
            }
            let Ok(entry) = entry else {
                report.partial("Dossier de démarrage incomplet.");
                continue;
            };
            let name = entry.file_name().to_string_lossy().to_string();
            if name.eq_ignore_ascii_case("desktop.ini")
                || !entry.file_type().is_ok_and(|t| t.is_file())
            {
                continue;
            }
            let mut row = item(
                &name,
                source,
                entry.path().to_string_lossy().to_string(),
                change::status(&root, source, &name),
            );
            if name.to_lowercase().ends_with(".lnk") {
                row.detail = Some("Raccourci local · cible non ouverte");
            }
            report.items.push(row);
        }
    }
}

fn processes(report: &mut Report, measures: &mut HashMap<String, Metrics>) {
    let Ok(cim) = WMIConnection::new() else {
        report.partial("Services et mesures de mémoire indisponibles.");
        return;
    };
    match query(
        &cim,
        "SELECT Name,DisplayName,PathName FROM Win32_Service WHERE StartMode='Auto'",
    ) {
        Ok(rows) => {
            for entry in rows {
                if report.items.len() >= MAX_ENTRIES {
                    report.partial(LIMIT);
                    break;
                }
                let name = field(&entry, "DisplayName");
                let name = if name.is_empty() {
                    field(&entry, "Name")
                } else {
                    name
                };
                let target = executable(&field(&entry, "PathName"))
                    .map(expand)
                    .unwrap_or_default();
                report
                    .items
                    .push(item(&name, Source::Service, target, State::Enabled));
            }
        }
        Err(_) => report.partial("Services automatiques non accessibles."),
    }
    match query(
        &cim,
        "SELECT ExecutablePath,WorkingSetSize FROM Win32_Process",
    ) {
        Ok(rows) => {
            for entry in rows {
                let Some(key) = metric_key(&field(&entry, "ExecutablePath")) else {
                    continue;
                };
                if let Some(size) = entry["WorkingSetSize"]
                    .as_u64()
                    .or_else(|| field(&entry, "WorkingSetSize").parse().ok())
                {
                    let n = measures.entry(key).or_default().memory.get_or_insert(0);
                    *n = n.saturating_add(size);
                }
            }
        }
        Err(_) => report.partial("Mesure de mémoire indisponible."),
    }
}

pub(super) fn inspect(out: &mut ResultSet, progress: &Progress) {
    let mut report = Report::default();
    progress("Lancements du compte, signatures et dossiers locaux".into());
    let user = RegKey::predef(HKEY_CURRENT_USER);
    let machine = RegKey::predef(HKEY_LOCAL_MACHINE);
    for (root, source, view) in [
        (&user, Source::Account, KEY_WOW64_64KEY),
        (&machine, Source::Machine, KEY_WOW64_64KEY),
        (&machine, Source::Machine32, KEY_WOW64_32KEY),
    ] {
        registry(&mut report, root, RUN, source, view);
        registry(&mut report, root, ONCE, Source::Once, view);
        if view == KEY_WOW64_64KEY {
            registry(&mut report, root, POLICY, Source::Policy, view);
        }
    }
    folders(&mut report);
    progress("Tâches de démarrage et d’ouverture de session".into());
    if tasks::collect(&mut report).is_err() {
        report.partial("Planificateur de tâches partiellement accessible.");
    }
    progress("Services automatiques, temps de démarrage et mémoire".into());
    let mut measurements = HashMap::new();
    processes(&mut report, &mut measurements);
    if events::startup_times(&mut measurements).is_err() {
        report.partial("Journal de démarrage inaccessible · temps non mesurés ou partiels.");
    }
    progress("Comparaison locale avec les fichiers signalés par Defender".into());
    match super::protection::active_files() {
        Ok(paths) => {
            let count = report.mark_active(&paths);
            if count != 0 {
                out.push(Level::Critical, "Démarrage et Defender",format!("{count} entrée(s) associée(s) à une menace active. Consultez Sécurité Windows."));
            }
        }
        Err(_) => report
            .partial("Liste des menaces actives Defender inaccessible. Vérifiez votre antivirus."),
    }
    report.sort(&measurements);
    #[cfg(not(feature = "store"))]
    match change::backup_count(&user) {
        None => report.partial("Sauvegardes de démarrage non vérifiables."),
        Some(n) if n > report.restorable().count() => report.partial(
            "Des sauvegardes ne correspondent plus à une entrée compatible. Aucune restauration forcée."
        ),
        _ => ()
    }
    if let Ok(profile) = known_folder(&FOLDERID_Profile) {
        for row in &mut report.items {
            if let Ok(tail) = Path::new(&row.target).strip_prefix(&profile) {
                row.target = format!(r"%USERPROFILE%\{}", tail.display());
            }
        }
    }
    let review = report.items.iter().filter(|i| i.review.is_some()).count();
    let timed = report
        .items
        .iter()
        .filter(|i| i.metrics.boot_ms.is_some())
        .count();
    out.push(Level::Info,"Démarrage du PC", format!("{} entrée(s) · {review} à examiner · {timed} avec durée mesurée. Aucun diagnostic de virus sur cette seule base.",report.items.len()));
    for note in &report.notes {
        out.push(Level::Info, "Lecture partielle", *note);
    }
    out.startup_report = Some(report);
}

pub(super) fn apply(change: &crate::startup::Change) -> Result<(), String> {
    change::apply(change)
}
