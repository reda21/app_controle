#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod exporter;
mod storage;
mod validator;

use chrono::Local;
use slint::{ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use exporter::{export_excel, export_pdf, ExportOptions};

use storage::{
    clear_history, create_backup, load_history, read_text_lines, record_history, write_text_lines,
    HistoryEntry,
};
use validator::{
    auto_fix_line, build_fixed_line, fix_raw_line_length, format_centimes, generate_anomalies_csv,
    parse_and_validate, Severity, ValidationResult,
};

slint::include_modules!();

struct AppState {
    current_path: Option<PathBuf>,
    raw_lines: Vec<String>,
    validation: ValidationResult,
    selected_index: Option<usize>,
    search_query: String,
    filter_mode: i32,
    is_dirty: bool,
    modified_indices: HashSet<usize>,
    backup_created_for_current: bool,
}

impl AppState {
    fn new() -> Self {
        let validation = parse_and_validate(&[]);
        Self {
            current_path: None,
            raw_lines: Vec::new(),
            validation,
            selected_index: None,
            search_query: String::new(),
            filter_mode: 0,
            is_dirty: false,
            modified_indices: HashSet::new(),
            backup_created_for_current: false,
        }
    }

    fn revalidate(&mut self) {
        self.validation = parse_and_validate(&self.raw_lines);
        if let Some(sel) = self.selected_index {
            if sel >= self.raw_lines.len() {
                self.selected_index = if self.raw_lines.is_empty() {
                    None
                } else {
                    Some(self.raw_lines.len() - 1)
                };
            }
        }
    }
}

fn severity_to_int(sev: Severity) -> i32 {
    match sev {
        Severity::Ok => 0,
        Severity::Warning => 1,
        Severity::Error => 2,
    }
}

fn history_to_model(entries: &[HistoryEntry]) -> ModelRc<HistoryRow> {
    let rows: Vec<HistoryRow> = entries
        .iter()
        .map(|e| HistoryRow {
            timestamp: SharedString::from(e.timestamp.as_str()),
            file_name: SharedString::from(e.file_name.as_str()),
            file_path: SharedString::from(e.file_path.as_str()),
            total_lines: e.total_lines as i32,
            error_count: e.error_count as i32,
            warning_count: e.warning_count as i32,
            total_m1: SharedString::from(e.total_m1.as_str()),
            total_m2: SharedString::from(e.total_m2.as_str()),
        })
        .collect();
    ModelRc::new(VecModel::from(rows))
}

fn refresh_ui(ui: &AppWindow, state: &AppState) {
    let sum = &state.validation.summary;
    ui.set_has_file(state.current_path.is_some() || !state.raw_lines.is_empty());
    ui.set_is_dirty(state.is_dirty);
    ui.set_modified_count(state.modified_indices.len() as i32);
    ui.set_total_lines(sum.total_lines as i32);
    ui.set_ok_count(sum.ok_count as i32);
    ui.set_warning_count(sum.warning_count as i32);
    ui.set_error_count(sum.error_count as i32);
    ui.set_total_m1(SharedString::from(format!(
        "{} DA",
        format_centimes(sum.total_montant1_centimes)
    )));
    ui.set_total_m2(SharedString::from(format!(
        "{} DA",
        format_centimes(sum.total_montant2_centimes)
    )));

    let query = state.search_query.trim().to_lowercase();
    let mut visible_rows = Vec::new();

    for (idx, line) in state.validation.lines.iter().enumerate() {
        let pass_filter = match state.filter_mode {
            1 => line.severity != Severity::Ok,
            2 => line.severity == Severity::Error,
            3 => line.severity == Severity::Warning,
            4 => line.severity == Severity::Ok,
            _ => true,
        };
        if !pass_filter {
            continue;
        }

        if !query.is_empty() {
            let line_num_str = line.line_number.to_string();
            let issues_match = line
                .issues
                .iter()
                .any(|i| i.message.to_lowercase().contains(&query) || i.field.to_lowercase().contains(&query));
            let text_match = line.nom_raw.to_lowercase().contains(&query)
                || line.rip.contains(&query)
                || line.nss.contains(&query)
                || line.montant1_raw.contains(&query)
                || line.montant2_raw.contains(&query)
                || line_num_str == query
                || issues_match;
            if !text_match {
                continue;
            }
        }

        let (status_label, issue_summary) = if line.issues.is_empty() {
            ("OK".to_string(), "Valide".to_string())
        } else {
            let label = match line.severity {
                Severity::Error => "ERREUR",
                Severity::Warning => "AVERT.",
                Severity::Ok => "OK",
            };
            let first = &line.issues[0];
            let summary = if line.issues.len() == 1 {
                format!("[{}] {}", first.field, first.message)
            } else {
                format!(
                    "[{}] {} (+{} autre(s))",
                    first.field,
                    first.message,
                    line.issues.len() - 1
                )
            };
            (label.to_string(), summary)
        };

        let m1_disp = line
            .montant1_centimes
            .map(format_centimes)
            .unwrap_or_else(|| line.montant1_raw.clone());
        let m2_disp = line
            .montant2_centimes
            .map(format_centimes)
            .unwrap_or_else(|| line.montant2_raw.clone());

        visible_rows.push(RowItem {
            line_index: idx as i32,
            line_number: line.line_number as i32,
            severity: severity_to_int(line.severity),
            modified: state.modified_indices.contains(&idx),
            status_label: SharedString::from(status_label),
            rip: SharedString::from(line.rip.as_str()),
            montant1: SharedString::from(m1_disp),
            montant2: SharedString::from(m2_disp),
            nss: SharedString::from(line.nss.as_str()),
            nom: SharedString::from(line.nom_raw.trim_end()),
            issue_summary: SharedString::from(issue_summary),
            char_len: line.char_len as i32,
        });
    }

    ui.set_rows(ModelRc::new(VecModel::from(visible_rows)));
    refresh_selection(ui, state);
}

fn refresh_selection(ui: &AppWindow, state: &AppState) {
    if let Some(idx) = state.selected_index {
        if let Some(line) = state.validation.lines.get(idx) {
            ui.set_selected_line_index(idx as i32);
            ui.set_has_selection(true);
            ui.set_edit_line_modified(state.modified_indices.contains(&idx));
            ui.set_edit_line_number(line.line_number as i32);
            let nom_trimmed = line.nom_raw.trim_end();
            ui.set_edit_rip(SharedString::from(line.rip.as_str()));
            ui.set_edit_m1(SharedString::from(line.montant1_raw.as_str()));
            ui.set_edit_m2(SharedString::from(line.montant2_raw.as_str()));
            ui.set_edit_nss(SharedString::from(line.nss.as_str()));
            ui.set_edit_nom(SharedString::from(nom_trimmed));
            ui.set_edit_statut(SharedString::from(line.statut.as_str()));
            ui.set_edit_raw(SharedString::from(line.raw.as_str()));
            ui.set_edit_raw_len(line.char_len as i32);
            ui.set_edit_rip_len(line.rip.chars().count() as i32);
            ui.set_edit_m1_len(line.montant1_raw.chars().count() as i32);
            ui.set_edit_m2_len(line.montant2_raw.chars().count() as i32);
            ui.set_edit_nss_len(line.nss.chars().count() as i32);
            ui.set_edit_statut_len(line.statut.chars().count() as i32);
            ui.set_edit_nom_len(nom_trimmed.chars().count() as i32);
            ui.set_edit_form_error(SharedString::default());

            let issues: Vec<IssueItem> = line
                .issues
                .iter()
                .map(|iss| IssueItem {
                    severity: severity_to_int(iss.severity),
                    field: SharedString::from(iss.field),
                    message: SharedString::from(iss.message.as_str()),
                })
                .collect();
            ui.set_selected_issues(ModelRc::new(VecModel::from(issues)));
            return;
        }
    }

    ui.set_selected_line_index(-1);
    ui.set_has_selection(false);
    ui.set_edit_line_modified(false);
    ui.set_selected_issues(ModelRc::new(VecModel::from(Vec::<IssueItem>::new())));
}

fn perform_save(ui: &AppWindow, state: &mut AppState, target_path: Option<PathBuf>) {
    let Some(path) = target_path.or_else(|| state.current_path.clone()) else {
        return;
    };

    let mut backup_note = String::new();
    if !state.backup_created_for_current && path.exists() {
        if let Ok(bak) = create_backup(&path) {
            state.backup_created_for_current = true;
            if let Some(name) = bak.file_name().and_then(|n| n.to_str()) {
                backup_note = format!(" (copie de sécurité : {name})");
            }
        }
    }

    match write_text_lines(&path, &state.raw_lines) {
        Ok(()) => {
            state.current_path = Some(path.clone());
            state.is_dirty = false;
            state.modified_indices.clear();
            ui.set_is_dirty(false);
            ui.set_modified_count(0);
            refresh_ui(ui, state);
            let file_name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("fichier.txt");
            ui.set_current_file_name(SharedString::from(file_name));
            ui.set_current_file_path(SharedString::from(path.to_string_lossy().as_ref()));

            let history = record_history(&path, &state.validation.summary);
            ui.set_history_rows(history_to_model(&history));

            let now = Local::now().format("%H:%M:%S");
            ui.set_status_message(SharedString::from(format!(
                "Enregistré à {now}{backup_note}"
            )));
        }
        Err(err) => {
            ui.set_status_message(SharedString::from(err));
        }
    }
}

fn maybe_auto_save(ui: &AppWindow, state: &mut AppState) {
    if ui.get_auto_save_enabled() && state.current_path.is_some() {
        perform_save(ui, state, None);
    } else {
        ui.set_is_dirty(state.is_dirty);
        ui.set_modified_count(state.modified_indices.len() as i32);
        let count = state.modified_indices.len();
        if count > 0 {
            ui.set_status_message(SharedString::from(format!(
                "{count} ligne(s) modifiée(s) en attente d'enregistrement — cliquez sur Enregistrer."
            )));
        } else {
            ui.set_status_message(SharedString::from(
                "Modification appliquée (non enregistrée — cliquez sur Enregistrer).",
            ));
        }
    }
}

fn load_file_into_app(ui: &AppWindow, state: &mut AppState, path: &Path) {
    match read_text_lines(path) {
        Ok(lines) => {
            state.current_path = Some(path.to_path_buf());
            state.raw_lines = lines;
            state.is_dirty = false;
            state.modified_indices.clear();
            state.backup_created_for_current = false;
            state.revalidate();
            state.selected_index = if state.raw_lines.is_empty() {
                None
            } else {
                // Sélectionner la première anomalie si présente, sinon ligne 0
                state
                    .validation
                    .lines
                    .iter()
                    .position(|l| l.severity != Severity::Ok)
                    .or(Some(0))
            };

            let file_name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("fichier.txt");
            ui.set_current_file_name(SharedString::from(file_name));
            ui.set_current_file_path(SharedString::from(path.to_string_lossy().as_ref()));
            ui.set_active_tab(0);

            let history = record_history(path, &state.validation.summary);
            ui.set_history_rows(history_to_model(&history));

            let s = &state.validation.summary;
            ui.set_status_message(SharedString::from(format!(
                "Contrôle terminé : {} lignes ({} erreur(s), {} avertissement(s), {} doublon(s) RIP, {} doublon(s) NSS).",
                s.total_lines,
                s.error_count,
                s.warning_count,
                s.duplicate_rip_count,
                s.duplicate_nss_count
            )));
            refresh_ui(ui, state);
        }
        Err(err) => {
            ui.set_status_message(SharedString::from(err));
        }
    }
}

fn read_export_options(ui: &AppWindow) -> ExportOptions {
    ExportOptions {
        titre: ui.get_exp_titre().to_string(),
        direction_regionale: ui.get_exp_drt().to_string(),
        poste_comptable: ui.get_exp_poste().to_string(),
        ordonnateur: ui.get_exp_ordonnateur().to_string(),
        include_totals: ui.get_exp_include_totals(),
        include_observations: ui.get_exp_include_obs(),
    }
}

fn main() -> Result<(), slint::PlatformError> {
    let ui = AppWindow::new()?;
    let state = Rc::new(RefCell::new(AppState::new()));

    // Charger l'historique existant
    let initial_history = load_history();
    ui.set_history_rows(history_to_model(&initial_history));

    // Si un fichier est passé en argument CLI, l'ouvrir directement
    if let Some(arg_path) = std::env::args().nth(1) {
        let p = PathBuf::from(arg_path);
        if p.exists() {
            load_file_into_app(&ui, &mut state.borrow_mut(), &p);
        }
    }

    // Ouvrir fichier
    {
        let ui_weak = ui.as_weak();
        let state = state.clone();
        ui.on_open_file(move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("Fichiers texte", &["txt", "TXT"])
                .add_filter("Tous les fichiers", &["*"])
                .pick_file()
            {
                load_file_into_app(&ui, &mut state.borrow_mut(), &path);
            }
        });
    }

    // Enregistrer
    {
        let ui_weak = ui.as_weak();
        let state = state.clone();
        ui.on_save_file(move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let mut st = state.borrow_mut();
            if st.current_path.is_some() {
                perform_save(&ui, &mut st, None);
            } else if let Some(path) = rfd::FileDialog::new()
                .add_filter("Fichiers texte", &["txt"])
                .set_file_name("fichier_corrige.txt")
                .save_file()
            {
                perform_save(&ui, &mut st, Some(path));
            }
        });
    }

    // Enregistrer sous
    {
        let ui_weak = ui.as_weak();
        let state = state.clone();
        ui.on_save_file_as(move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("Fichiers texte", &["txt"])
                .set_file_name("fichier_corrige.txt")
                .save_file()
            {
                let mut st = state.borrow_mut();
                st.backup_created_for_current = false;
                perform_save(&ui, &mut st, Some(path));
            }
        });
    }

    // Exporter rapport CSV des anomalies
    {
        let ui_weak = ui.as_weak();
        let state = state.clone();
        ui.on_export_report(move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("Rapport CSV", &["csv"])
                .set_file_name("rapport_anomalies.csv")
                .save_file()
            {
                let csv = generate_anomalies_csv(&state.borrow().validation);
                match std::fs::write(&path, csv.as_bytes()) {
                    Ok(()) => {
                        ui.set_export_modal_open(false);
                        ui.set_status_message(SharedString::from(format!(
                            "Rapport CSV exporté : {}",
                            path.display()
                        )));
                    }
                    Err(e) => ui.set_status_message(SharedString::from(format!(
                        "Erreur export CSV : {e}"
                    ))),
                }
            }
        });
    }

    // Exporter PDF officiel A4 Paysage
    {
        let ui_weak = ui.as_weak();
        let state = state.clone();
        ui.on_export_pdf(move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("Document PDF", &["pdf"])
                .set_file_name("Liste_Globale.pdf")
                .save_file()
            {
                let opts = read_export_options(&ui);
                match export_pdf(&path, &state.borrow().validation, &opts) {
                    Ok(()) => {
                        ui.set_export_modal_open(false);
                        ui.set_status_message(SharedString::from(format!(
                            "PDF exporté avec succès : {}",
                            path.display()
                        )));
                    }
                    Err(e) => ui.set_status_message(SharedString::from(e)),
                }
            }
        });
    }

    // Exporter Excel (.xlsx) officiel A4 Paysage
    {
        let ui_weak = ui.as_weak();
        let state = state.clone();
        ui.on_export_excel(move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("Classeur Excel", &["xlsx"])
                .set_file_name("Liste_Globale.xlsx")
                .save_file()
            {
                let opts = read_export_options(&ui);
                match export_excel(&path, &state.borrow().validation, &opts) {
                    Ok(()) => {
                        ui.set_export_modal_open(false);
                        ui.set_status_message(SharedString::from(format!(
                            "Fichier Excel exporté : {}",
                            path.display()
                        )));
                    }
                    Err(e) => ui.set_status_message(SharedString::from(e)),
                }
            }
        });
    }

    // Normaliser tous les noms en MAJUSCULES ASCII
    {
        let ui_weak = ui.as_weak();
        let state = state.clone();
        ui.on_normalize_all_names(move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let mut st = state.borrow_mut();
            let mut changed_indices = Vec::new();
            let new_lines: Vec<String> = st
                .validation
                .lines
                .iter()
                .enumerate()
                .map(|(i, line)| {
                    let fixed = auto_fix_line(line, false, false, true);
                    if fixed != line.raw {
                        changed_indices.push(i);
                    }
                    fixed
                })
                .collect();
            let changed = changed_indices.len();
            if changed > 0 {
                st.raw_lines = new_lines;
                st.is_dirty = true;
                for i in changed_indices {
                    st.modified_indices.insert(i);
                }
                st.revalidate();
                refresh_ui(&ui, &st);
                maybe_auto_save(&ui, &mut st);
                if ui.get_auto_save_enabled() {
                    ui.set_status_message(SharedString::from(format!(
                        "{changed} ligne(s) normalisée(s) et enregistrée(s)."
                    )));
                } else {
                    ui.set_status_message(SharedString::from(format!(
                        "{changed} ligne(s) normalisée(s) ({} modifiée(s) en attente d'enregistrement).",
                        st.modified_indices.len()
                    )));
                }
            } else {
                ui.set_status_message(SharedString::from(
                    "Tous les noms sont déjà normalisés.",
                ));
            }
        });
    }

    // Corriger toutes les clés RIP Algérie Poste
    {
        let ui_weak = ui.as_weak();
        let state = state.clone();
        ui.on_fix_all_rip_keys(move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let mut st = state.borrow_mut();
            let mut changed_indices = Vec::new();
            let new_lines: Vec<String> = st
                .validation
                .lines
                .iter()
                .enumerate()
                .map(|(i, line)| {
                    let fixed = auto_fix_line(line, true, false, false);
                    if fixed != line.raw {
                        changed_indices.push(i);
                    }
                    fixed
                })
                .collect();
            let changed = changed_indices.len();
            if changed > 0 {
                st.raw_lines = new_lines;
                st.is_dirty = true;
                for i in changed_indices {
                    st.modified_indices.insert(i);
                }
                st.revalidate();
                refresh_ui(&ui, &st);
                maybe_auto_save(&ui, &mut st);
                if ui.get_auto_save_enabled() {
                    ui.set_status_message(SharedString::from(format!(
                        "{changed} clé(s) RIP corrigée(s) et enregistrée(s)."
                    )));
                } else {
                    ui.set_status_message(SharedString::from(format!(
                        "{changed} clé(s) RIP corrigée(s) ({} modifiée(s) en attente d'enregistrement).",
                        st.modified_indices.len()
                    )));
                }
            } else {
                ui.set_status_message(SharedString::from(
                    "Aucune clé RIP Algérie Poste erronée à corriger.",
                ));
            }
        });
    }

    // Recherche rapide
    {
        let ui_weak = ui.as_weak();
        let state = state.clone();
        ui.on_search_changed(move |query| {
            let Some(ui) = ui_weak.upgrade() else { return };
            let mut st = state.borrow_mut();
            st.search_query = query.to_string();
            refresh_ui(&ui, &st);
        });
    }

    // Filtre
    {
        let ui_weak = ui.as_weak();
        let state = state.clone();
        ui.on_filter_changed(move |mode| {
            let Some(ui) = ui_weak.upgrade() else { return };
            ui.set_filter_mode(mode);
            let mut st = state.borrow_mut();
            st.filter_mode = mode;
            refresh_ui(&ui, &st);
        });
    }

    // Sélection d'une ligne
    {
        let ui_weak = ui.as_weak();
        let state = state.clone();
        ui.on_select_line(move |idx| {
            let Some(ui) = ui_weak.upgrade() else { return };
            let mut st = state.borrow_mut();
            if idx >= 0 && (idx as usize) < st.raw_lines.len() {
                st.selected_index = Some(idx as usize);
                refresh_selection(&ui, &st);
            }
        });
    }

    // Compteurs de caractères en direct sur chaque champ
    {
        let ui_weak = ui.as_weak();
        ui.on_field_text_edited(move |field_id, val| {
            let Some(ui) = ui_weak.upgrade() else { return };
            let len = val.chars().count() as i32;
            match field_id {
                0 => ui.set_edit_rip_len(len),
                1 => ui.set_edit_m1_len(len),
                2 => ui.set_edit_m2_len(len),
                3 => ui.set_edit_nss_len(len),
                4 => ui.set_edit_statut_len(len),
                5 => ui.set_edit_nom_len(len),
                _ => {}
            }
            ui.set_edit_form_error(SharedString::default());
        });
    }

    // Compteur temps réel sur la ligne brute (ignore les retours à la ligne accidentels)
    {
        let ui_weak = ui.as_weak();
        ui.on_raw_text_edited(move |val| {
            if let Some(ui) = ui_weak.upgrade() {
                let count = val.chars().filter(|&c| c != '\r' && c != '\n').count();
                ui.set_edit_raw_len(count as i32);
            }
        });
    }

    // Corriger la longueur brute à exactement 87 caractères (supprime espaces en trop, etc.)
    {
        let ui_weak = ui.as_weak();
        ui.on_fix_raw_length(move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let fixed = fix_raw_line_length(ui.get_edit_raw().as_str());
            ui.set_edit_raw_len(fixed.chars().count() as i32);
            ui.set_edit_raw(SharedString::from(fixed));
        });
    }

    // Appliquer les champs édités (bloque si RIP/CCP ne contient pas exactement 20 chiffres)
    {
        let ui_weak = ui.as_weak();
        let state = state.clone();
        ui.on_apply_fields_edit(move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let rip_val = ui.get_edit_rip();
            let rip_trimmed = rip_val.trim();
            let rip_len = rip_trimmed.chars().count();
            if rip_len != 20 || !rip_trimmed.chars().all(|c| c.is_ascii_digit()) {
                let msg = format!(
                    "Erreur CCP/RIP : le numéro doit contenir exactement 20 chiffres (actuellement {rip_len}). Enregistrement bloqué."
                );
                ui.set_edit_form_error(SharedString::from(msg.as_str()));
                ui.set_status_message(SharedString::from(msg));
                return;
            }
            ui.set_edit_form_error(SharedString::default());

            let mut st = state.borrow_mut();
            let Some(idx) = st.selected_index else { return };
            let rebuilt = build_fixed_line(
                rip_trimmed,
                ui.get_edit_m1().as_str(),
                ui.get_edit_m2().as_str(),
                ui.get_edit_nss().as_str(),
                ui.get_edit_nom().as_str(),
                ui.get_edit_statut().as_str(),
            );
            if idx < st.raw_lines.len() {
                if st.raw_lines[idx] != rebuilt {
                    st.raw_lines[idx] = rebuilt;
                    st.is_dirty = true;
                    st.modified_indices.insert(idx);
                    st.revalidate();
                    refresh_ui(&ui, &st);
                    maybe_auto_save(&ui, &mut st);
                }
            }
        });
    }

    // Appliquer la ligne brute
    {
        let ui_weak = ui.as_weak();
        let state = state.clone();
        ui.on_apply_raw_edit(move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let mut st = state.borrow_mut();
            let Some(idx) = st.selected_index else { return };
            if idx < st.raw_lines.len() {
                let cleaned: String = ui
                    .get_edit_raw()
                    .chars()
                    .filter(|&c| c != '\r' && c != '\n')
                    .collect();
                if st.raw_lines[idx] != cleaned {
                    st.raw_lines[idx] = cleaned;
                    st.is_dirty = true;
                    st.modified_indices.insert(idx);
                    st.revalidate();
                    refresh_ui(&ui, &st);
                    maybe_auto_save(&ui, &mut st);
                }
            }
        });
    }

    // Correction automatique de la ligne sélectionnée (RIP + clé NSS + Nom MAJ/ASCII)
    {
        let ui_weak = ui.as_weak();
        let state = state.clone();
        ui.on_auto_fix_selected(move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let mut st = state.borrow_mut();
            let Some(idx) = st.selected_index else { return };
            if let Some(line) = st.validation.lines.get(idx).cloned() {
                let fixed = auto_fix_line(&line, true, true, true);
                if st.raw_lines[idx] != fixed {
                    st.raw_lines[idx] = fixed;
                    st.is_dirty = true;
                    st.modified_indices.insert(idx);
                    st.revalidate();
                    refresh_ui(&ui, &st);
                    maybe_auto_save(&ui, &mut st);
                }
            }
        });
    }

    // Supprimer la ligne sélectionnée
    {
        let ui_weak = ui.as_weak();
        let state = state.clone();
        ui.on_delete_selected_line(move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let mut st = state.borrow_mut();
            let Some(idx) = st.selected_index else { return };
            if idx < st.raw_lines.len() {
                st.raw_lines.remove(idx);
                st.modified_indices = st
                    .modified_indices
                    .iter()
                    .filter_map(|&i| {
                        if i == idx {
                            None
                        } else if i > idx {
                            Some(i - 1)
                        } else {
                            Some(i)
                        }
                    })
                    .collect();
                st.is_dirty = true;
                st.revalidate();
                refresh_ui(&ui, &st);
                maybe_auto_save(&ui, &mut st);
            }
        });
    }

    // Ajouter une nouvelle ligne modèle
    {
        let ui_weak = ui.as_weak();
        let state = state.clone();
        ui.on_add_new_line(move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let mut st = state.borrow_mut();
            let new_line = build_fixed_line(
                "00799999000000000000",
                "0",
                "0",
                "000000000000",
                "NOUVEAU BENEFICIAIRE",
                "P",
            );
            st.raw_lines.push(new_line);
            let new_idx = st.raw_lines.len() - 1;
            st.selected_index = Some(new_idx);
            st.modified_indices.insert(new_idx);
            st.is_dirty = true;
            st.revalidate();
            refresh_ui(&ui, &st);
            maybe_auto_save(&ui, &mut st);
        });
    }

    // Rouvrir depuis l'historique
    {
        let ui_weak = ui.as_weak();
        let state = state.clone();
        ui.on_open_history_file(move |path_str| {
            let Some(ui) = ui_weak.upgrade() else { return };
            let path = PathBuf::from(path_str.as_str());
            if path.exists() {
                load_file_into_app(&ui, &mut state.borrow_mut(), &path);
            } else {
                ui.set_status_message(SharedString::from(format!(
                    "Fichier introuvable : {}",
                    path.display()
                )));
            }
        });
    }

    // Vider l'historique
    {
        let ui_weak = ui.as_weak();
        ui.on_clear_history(move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let empty = clear_history();
            ui.set_history_rows(history_to_model(&empty));
            ui.set_status_message(SharedString::from("Historique effacé."));
        });
    }

    ui.run()
}
