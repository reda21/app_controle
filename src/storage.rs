use chrono::Local;
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::error::{AppError, AppResult};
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

/// Table officielle Windows-1252 pour la plage 0x80..=0x9F.
/// Les 5 positions non définies (0x81, 0x8D, 0x8F, 0x90, 0x9D) sont mappées sur U+FFFD.
const WINDOWS_1252_C1: [char; 32] = [
    '\u{20AC}', '\u{FFFD}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{02C6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{FFFD}', '\u{017D}', '\u{FFFD}',
    '\u{FFFD}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}', '\u{0153}', '\u{FFFD}', '\u{017E}', '\u{0178}',
];

fn decode_windows_1252(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    for &b in bytes {
        let ch = match b {
            0x80..=0x9F => WINDOWS_1252_C1[(b - 0x80) as usize],
            _ => b as char,
        };
        out.push(ch);
    }
    out
}

/// Écrit les octets dans un fichier temporaire dans le même dossier, puis remplace la cible
/// atomiquement afin d'éviter toute corruption en cas d'interruption pendant l'écriture.
fn atomic_write(path: &Path, data: &[u8], context: &'static str) -> AppResult<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)
        .map_err(|e| AppError::io("Impossible de créer le dossier cible", e))?;

    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("fichier");
    let pid = std::process::id();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp_path = parent.join(format!(".{file_name}.{pid}.{nanos}.tmp"));

    let write_res = (|| -> std::io::Result<()> {
        let mut file = File::create(&tmp_path)?;
        file.write_all(data)?;
        file.sync_all()?;
        Ok(())
    })();

    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(AppError::io(context, err));
    }

    if let Err(err) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(AppError::io(context, err));
    }

    Ok(())
}

pub fn app_data_dir() -> AppResult<PathBuf> {
    let dir = if let Some(proj) = ProjectDirs::from("dz", "AppControle", "AppControle") {
        proj.data_local_dir().to_path_buf()
    } else {
        PathBuf::from(".app_controle_data")
    };
    fs::create_dir_all(&dir)
        .map_err(|e| AppError::io("Impossible de créer le dossier de données", e))?;
    Ok(dir)
}

fn history_file_path() -> AppResult<PathBuf> {
    Ok(app_data_dir()?.join("history.json"))
}

pub fn backups_dir() -> AppResult<PathBuf> {
    let dir = app_data_dir()?.join("backups");
    fs::create_dir_all(&dir)
        .map_err(|e| AppError::io("Impossible de créer le dossier de sauvegardes", e))?;
    Ok(dir)
}

/// Décode un buffer UTF-16 (LE ou BE) en `String` en remplaçant les paires invalides par U+FFFD.
fn decode_utf16(bytes: &[u8], little_endian: bool) -> String {
    let (chunks, _) = bytes.as_chunks::<2>();
    let units: Vec<u16> = chunks
        .iter()
        .map(|&c| {
            if little_endian {
                u16::from_le_bytes(c)
            } else {
                u16::from_be_bytes(c)
            }
        })
        .collect();
    String::from_utf16_lossy(&units)
}

/// Lit un fichier texte en UTF-8, UTF-16 (LE/BE avec BOM) ou Windows-1252
/// pour ne jamais corrompre les accents des fichiers générés par d'anciens logiciels.
pub fn read_text_lines(path: &Path) -> AppResult<Vec<String>> {
    let bytes = fs::read(path).map_err(|e| AppError::io("Impossible de lire le fichier", e))?;
    let content = if bytes.starts_with(&[0xFF, 0xFE]) {
        decode_utf16(&bytes[2..], true)
    } else if bytes.starts_with(&[0xFE, 0xFF]) {
        decode_utf16(&bytes[2..], false)
    } else {
        match String::from_utf8(bytes) {
            Ok(s) => s,
            Err(err) => decode_windows_1252(&err.into_bytes()),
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

/// Écrit les lignes au format Windows (CRLF) de manière atomique,
/// conforme aux fichiers texte de virement.
pub fn write_text_lines(path: &Path, lines: &[String]) -> AppResult<()> {
    let mut out = lines.join("\r\n");
    if !lines.is_empty() {
        out.push_str("\r\n");
    }
    atomic_write(path, out.as_bytes(), "Impossible d'enregistrer le fichier")
}

/// Crée une copie de sécurité horodatée avant la première modification d'un fichier.
pub fn create_backup(original_path: &Path) -> AppResult<PathBuf> {
    let file_name = original_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("fichier.txt");
    let stamp = Local::now().format("%Y%m%d_%H%M%S");
    let backup_path = backups_dir()?.join(format!("{file_name}.{stamp}.bak"));
    fs::copy(original_path, &backup_path)
        .map_err(|e| AppError::io("Échec création sauvegarde", e))?;
    // Nettoyage best-effort : ne jamais échouer la sauvegarde à cause du ménage.
    let _ = prune_backups(MAX_BACKUPS);
    Ok(backup_path)
}

/// Nombre maximal de copies de sécurité conservées (les plus récentes).
pub const MAX_BACKUPS: usize = 20;

/// Supprime les plus anciennes sauvegardes pour n'en garder que `keep`.
pub fn prune_backups(keep: usize) -> AppResult<usize> {
    let dir = backups_dir()?;
    prune_backups_in(&dir, keep)
}

fn prune_backups_in(dir: &Path, keep: usize) -> AppResult<usize> {
    let read =
        fs::read_dir(dir).map_err(|e| AppError::io("Impossible de lister les sauvegardes", e))?;
    let mut files: Vec<(SystemTime, PathBuf)> = read
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "bak"))
        .filter_map(|entry| {
            let modified = entry.metadata().ok()?.modified().ok()?;
            Some((modified, entry.path()))
        })
        .collect();
    if files.len() <= keep {
        return Ok(0);
    }
    // Plus récentes en premier (à nom égal, le nom horodaté départage).
    files.sort_by(|a, b| b.cmp(a));
    let mut removed = 0;
    for (_, path) in files.into_iter().skip(keep) {
        if fs::remove_file(&path).is_ok() {
            removed += 1;
        }
    }
    Ok(removed)
}

/// Préférences utilisateur persistées (thème, etc.).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub dark_mode: bool,
}

fn settings_file_path() -> AppResult<PathBuf> {
    Ok(app_data_dir()?.join("settings.json"))
}

pub fn load_settings() -> Settings {
    settings_file_path()
        .ok()
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|data| serde_json::from_str(&data).ok())
        .unwrap_or_default()
}

pub fn save_settings(settings: &Settings) -> AppResult<()> {
    let path = settings_file_path()?;
    let json = serde_json::to_string_pretty(settings)?;
    atomic_write(
        &path,
        json.as_bytes(),
        "Impossible d'enregistrer les préférences",
    )
}

pub fn load_history() -> Vec<HistoryEntry> {
    let Ok(path) = history_file_path() else {
        return Vec::new();
    };
    let Ok(data) = fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str(&data).unwrap_or_default()
}

pub fn save_history(entries: &[HistoryEntry]) -> AppResult<()> {
    let path = history_file_path()?;
    let json = serde_json::to_string_pretty(entries)?;
    atomic_write(
        &path,
        json.as_bytes(),
        "Impossible d'enregistrer l'historique",
    )
}

pub fn record_history(path: &Path, summary: &ValidationSummary) -> AppResult<Vec<HistoryEntry>> {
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
    save_history(&entries)?;
    Ok(entries)
}

pub fn remove_history_entry(path_str: &str) -> AppResult<Vec<HistoryEntry>> {
    let mut entries = load_history();
    entries.retain(|e| e.file_path != path_str);
    save_history(&entries)?;
    Ok(entries)
}

pub fn clear_history() -> AppResult<Vec<HistoryEntry>> {
    save_history(&[])?;
    Ok(Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_decode_windows_1252_special_chars() {
        // 0x80 = €, 0x92 = ’, 0x9C = œ, 0xE9 = é
        let bytes = [
            b'1', b'0', 0x80, b' ', b'l', 0x92, 0x9C, b'u', b'v', b'r', b'e', 0xE9,
        ];
        assert_eq!(decode_windows_1252(&bytes), "10€ l’œuvreé");
    }

    #[test]
    fn test_atomic_write_and_read_roundtrip() {
        let tmp = std::env::temp_dir().join(format!(
            "app_controle_storage_test_{}.txt",
            std::process::id()
        ));
        let lines = vec!["ligne 1".to_string(), "ligne 2".to_string()];
        write_text_lines(&tmp, &lines).expect("write_text_lines should succeed");
        let raw = fs::read_to_string(&tmp).expect("read should succeed");
        assert_eq!(raw, "ligne 1\r\nligne 2\r\n");

        let read_back = read_text_lines(&tmp).expect("read_text_lines should succeed");
        assert_eq!(read_back, lines);
        let _ = fs::remove_file(tmp);
    }

    #[test]
    fn test_prune_backups_keeps_most_recent() {
        let dir = std::env::temp_dir().join(format!("app_controle_prune_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        for i in 0..5 {
            fs::write(dir.join(format!("f.{i}.bak")), b"x").unwrap();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        fs::write(dir.join("autre.txt"), b"x").unwrap();

        assert_eq!(prune_backups_in(&dir, 3).unwrap(), 2);
        let mut left: Vec<String> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
            .collect();
        left.sort();
        assert_eq!(left, vec!["autre.txt", "f.2.bak", "f.3.bak", "f.4.bak"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_settings_roundtrip_json() {
        let s: Settings = serde_json::from_str("{\"dark_mode\":true}").unwrap();
        assert!(s.dark_mode);
        let d: Settings = serde_json::from_str("{}").unwrap();
        assert!(!d.dark_mode);
    }

    #[test]
    fn test_read_utf8_bom_and_cp1252_fallback() {
        let tmp =
            std::env::temp_dir().join(format!("app_controle_bom_test_{}.txt", std::process::id()));
        fs::write(&tmp, "\u{feff}A\r\nB\r\n").unwrap();
        assert_eq!(read_text_lines(&tmp).unwrap(), vec!["A", "B"]);

        // Fichier Windows-1252 non-UTF-8
        fs::write(&tmp, [b'A', 0x92, b'B', b'\r', b'\n']).unwrap();
        assert_eq!(read_text_lines(&tmp).unwrap(), vec!["A’B"]);
        let _ = fs::remove_file(tmp);
    }

    #[test]
    fn test_read_utf16_le_and_be() {
        let tmp = std::env::temp_dir().join(format!(
            "app_controle_utf16_test_{}.txt",
            std::process::id()
        ));
        let text = "ÉLODIE\r\nSARRA\r\n";

        let mut le_bytes = vec![0xFFu8, 0xFE];
        for u in text.encode_utf16() {
            le_bytes.extend_from_slice(&u.to_le_bytes());
        }
        fs::write(&tmp, &le_bytes).unwrap();
        assert_eq!(read_text_lines(&tmp).unwrap(), vec!["ÉLODIE", "SARRA"]);

        let mut be_bytes = vec![0xFEu8, 0xFF];
        for u in text.encode_utf16() {
            be_bytes.extend_from_slice(&u.to_be_bytes());
        }
        fs::write(&tmp, &be_bytes).unwrap();
        assert_eq!(read_text_lines(&tmp).unwrap(), vec!["ÉLODIE", "SARRA"]);

        let _ = fs::remove_file(tmp);
    }
}
