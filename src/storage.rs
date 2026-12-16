use chrono::Local;
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

use crate::validator::{format_centimes, ValidationSummary};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub timestamp: String,
    pub file_path: String,
    pub file_name: String,
    pub total_lines: usize,
    pub error_count: usize,
    pub warning_count: usize,
    pub total_m1: String,
    pub total_m2: String,
}

pub fn app_data_dir() -> PathBuf {
    if let Some(proj) = ProjectDirs::from("dz", "AppControle", "AppControle") {
        let dir = proj.data_local_dir().to_path_buf();
        let _ = fs::create_dir_all(&dir);
        dir
    } else {
        let dir = PathBuf::from(".app_controle_data");
        let _ = fs::create_dir_all(&dir);
        dir
    }
}

fn history_file_path() -> PathBuf {
    app_data_dir().join("history.json")
}

pub fn backups_dir() -> PathBuf {
    let dir = app_data_dir().join("backups");
    let _ = fs::create_dir_all(&dir);
    dir
}

/// Lit un fichier texte en UTF-8 avec repli propre sur Latin-1 / Windows-1252
/// pour ne jamais échouer sur les fichiers générés par d'anciens logiciels.
pub fn read_text_lines(path: &Path) -> Result<Vec<String>, String> {
    let bytes = fs::read(path).map_err(|e| format!("Impossible de lire le fichier : {e}"))?;
    let content = match String::from_utf8(bytes) {
        Ok(s) => s,
        Err(err) => {
            let raw = err.into_bytes();
            raw.into_iter().map(|b| b as char).collect()
        }
    };

    let content = content.strip_prefix('\u{feff}').unwrap_or(&content);
    let mut lines: Vec<String> = content
        .split('\n')
        .map(|l| l.trim_end_matches('\r').to_string())
        .collect();

    // Retirer la dernière ligne vide causée par un saut de ligne final standard
    if lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }

    Ok(lines)
}

/// Écrit les lignes au format Windows (CRLF), conforme aux fichiers texte de virement.
pub fn write_text_lines(path: &Path, lines: &[String]) -> Result<(), String> {
    let mut out = lines.join("\r\n");
    if !lines.is_empty() {
        out.push_str("\r\n");
    }
    fs::write(path, out.as_bytes()).map_err(|e| format!("Impossible d'enregistrer le fichier : {e}"))
}

/// Crée une copie de sécurité horodatée avant la première modification d'un fichier.
pub fn create_backup(original_path: &Path) -> Result<PathBuf, String> {
    let file_name = original_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("fichier.txt");
    let stamp = Local::now().format("%Y%m%d_%H%M%S");
    let backup_path = backups_dir().join(format!("{file_name}.{stamp}.bak"));
    fs::copy(original_path, &backup_path)
        .map_err(|e| format!("Échec création sauvegarde : {e}"))?;
    Ok(backup_path)
}

pub fn load_history() -> Vec<HistoryEntry> {
    let path = history_file_path();
    let Ok(data) = fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str(&data).unwrap_or_default()
}

pub fn save_history(entries: &[HistoryEntry]) {
    let path = history_file_path();
    if let Ok(json) = serde_json::to_string_pretty(entries) {
        let _ = fs::write(path, json);
    }
}

pub fn record_history(path: &Path, summary: &ValidationSummary) -> Vec<HistoryEntry> {
    let mut entries = load_history();
    let path_str = path.to_string_lossy().to_string();
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Sans nom")
        .to_string();

    // Éviter d'empiler le même fichier consécutivement, on met à jour l'entrée récente
    entries.retain(|e| e.file_path != path_str);

    entries.insert(
        0,
        HistoryEntry {
            timestamp: Local::now().format("%d/%m/%Y %H:%M:%S").to_string(),
            file_path: path_str,
            file_name,
            total_lines: summary.total_lines,
            error_count: summary.error_count,
            warning_count: summary.warning_count,
            total_m1: format!("{} DA", format_centimes(summary.total_montant1_centimes)),
            total_m2: format!("{} DA", format_centimes(summary.total_montant2_centimes)),
        },
    );

    entries.truncate(100);
    save_history(&entries);
    entries
}

pub fn clear_history() -> Vec<HistoryEntry> {
    save_history(&[]);
    Vec::new()
}
