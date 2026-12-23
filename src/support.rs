//! Explicit, local diagnostic export. Never pass raw logs or user-provided
//! strings to the ZIP writer: build the preview from an allowlist of values.
use crate::{cleanup::safe_directory, dates, history::Entry, model::Level};
use std::{
    fmt::Write as _,
    io::{self, Write},
    path::{Path, PathBuf},
};

#[derive(Debug, Clone)]
pub struct Preview(String);

impl Preview {
    pub fn from_entry(entry: &Entry) -> Self {
        let task = match entry.task.as_str() {
            "Bilan du PC" => "Bilan du PC",
            "Recherche des mises à jour" => "Recherche des mises à jour",
            "Installer la sélection"
            | "Tout mettre à jour"
            | "Installation des mises à jour"
            | "Mise à jour des applications" => "Installation des mises à jour",
            "Version de Sentinel" | "Mettre à jour Sentinel" | "Télécharger Sentinel" => {
                "Version de Sentinel"
            }
            "Inventaire des périphériques" => "Matériel",
            "État de la protection"
            | "Audit de sécurité avancé"
            | "Analyse rapide"
            | "Analyse complète"
            | "Mise à jour des signatures" => "Sécurité",
            "Analyse du démarrage" => "Démarrage",
            "Désinstallation des applications" | "Réparation des applications" => "Applications",
            "Diagnostic complet" | "Journaux Windows · 7 jours" => "Diagnostics",
            "Nettoyage des fichiers temporaires" => "Nettoyage",
            _ => "Autre opération",
        };
        let mut text = format!(
            "Sentinel · résumé de diagnostic\nVersion de l’outil d’export : {}\nJour du rapport : {}\nCatégorie : {task}\nÉtat : {}\nRedémarrage demandé : {}\n",
            env!("CARGO_PKG_VERSION"),
            dates::day(entry.when.date()),
            entry.status.label(),
            if entry.restart { "oui" } else { "non" }
        );
        for level in [
            Level::Info,
            Level::Ok,
            Level::Warning,
            Level::Error,
            Level::Critical,
        ] {
            let count = entry.details.iter().filter(|f| f.level == level).count();
            let _ = writeln!(text, "{} : {count}", level.label());
        }
        if !entry.app_attempts.is_empty() {
            let mut codes = std::collections::BTreeMap::new();
            for attempt in &entry.app_attempts {
                *codes.entry(attempt.code).or_insert(0usize) += 1;
            }
            let _ = writeln!(
                text,
                "Tentatives d’applications : {}",
                entry.app_attempts.len()
            );
            for (code, count) in codes.iter().take(12) {
                let name = code.map_or_else(
                    || "indisponible".to_string(),
                    |n| format!("0x{:08X}", n as u32),
                );
                let _ = writeln!(text, "Code {name} : {count}");
            }
            if codes.len() > 12 {
                text.push_str("Liste limitée à douze codes distincts.\n");
            }
        }
        Self(text)
    }

    pub fn text(&self) -> &str {
        &self.0
    }

    pub fn save(&self, dir: &Path) -> io::Result<PathBuf> {
        safe_directory(dir)?;
        let name = format!("diagnostic-{}.zip", dates::stamp(dates::local_now()));
        let target = dir.join(name);
        let mut tmp = tempfile::Builder::new()
            .prefix("diagnostic-")
            .tempfile_in(dir)?;
        let mut zip = zip::ZipWriter::new(tmp.as_file_mut());
        zip.start_file(
            "diagnostic.txt",
            zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored),
        )?;
        zip.write_all(self.0.as_bytes())?;
        zip.finish()?.sync_all()?;
        safe_directory(dir)?;
        tmp.persist_noclobber(&target).map_err(|e| e.error)?;
        Ok(target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        model::{Finding, ResultSet},
        winget::Attempt,
    };
    use std::{fs, io::Read};

    #[test]
    fn zip_only_contains_the_exact_allowlisted_preview() {
        let temp = tempfile::tempdir().unwrap();
        #[cfg(unix)]
        let dir = temp.path().canonicalize().unwrap();
        #[cfg(windows)]
        let dir = temp.path().to_path_buf();
        let private = r"C:\Users\personne\secret-123.log";
        let mut entry = Entry::from_result(private, &ResultSet::default());
        entry.version = Some(private.into());
        entry.trace = Some(private.into());
        entry
            .details
            .push(Finding::new(Level::Error, private, private));
        entry.app_attempts.push(Attempt {
            fingerprint: private.into(),
            code: Some(-1),
            until: None,
        });
        let preview = Preview::from_entry(&entry);
        assert!(preview.text().contains("0xFFFFFFFF"));
        assert!(preview.text().contains("Échec : 1"));
        assert!(!preview.text().contains("secret-123"));
        assert!(fs::read_dir(&dir).unwrap().next().is_none());
        let target = preview.save(&dir).unwrap();
        let mut zip = zip::ZipArchive::new(fs::File::open(target).unwrap()).unwrap();
        assert_eq!(zip.len(), 1);
        let mut text = String::new();
        zip.by_name("diagnostic.txt")
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        assert_eq!(text, preview.text());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    }
}
