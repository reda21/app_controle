#![allow(unused_imports)]
use chrono::Local;
use slint::{CloseRequestResponse, ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::state::*;
use crate::ui_sync::*;
use crate::*;
use exporter::{export_excel, export_pdf, ExportOptions};
use storage::{
    clear_history, create_backup, load_history, read_text_lines, record_history, write_text_lines,
    HistoryEntry,
};
use validator::{
    auto_fix_line, build_fixed_line, fix_raw_line_length, format_centimes, format_centimes_dot,
    generate_anomalies_csv, montant_centimes_digit_count, parse_and_validate,
    parse_montant_to_centimes, sanitize_montant_input, validate_editor_fields, Severity,
    ValidationResult, MONTANT_LEN,
};
pub(crate) fn perform_save(ui: &AppWindow, state: &mut AppState, target_path: Option<PathBuf>) {
    let Some(path) = target_path.or_else(|| state.current_path.clone()) else {
        return;
    };

    let mut backup_note = String::new();
    if !state.backup_created_for_current && path.exists() {
        match create_backup(&path) {
            Ok(bak) => {
                state.backup_created_for_current = true;
                if let Some(name) = bak.file_name().and_then(|n| n.to_str()) {
                    backup_note = format!(" (copie de sécurité : {name})");
                }
            }
            Err(err) => {
                backup_note = format!(" (avertissement sauvegarde : {err})");
            }
        }
    }

    match write_text_lines(&path, &state.raw_lines) {
        Ok(()) => {
            state.current_path = Some(path.clone());
            state.is_new_document = false;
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

            let mut history_note = String::new();
            match record_history(&path, &state.validation.summary) {
                Ok(history) => ui.set_history_rows(history_to_model(&history)),
                Err(err) => history_note = format!(" (historique non mis à jour : {err})"),
            }

            let now = Local::now().format("%H:%M:%S");
            ui.set_status_message(SharedString::from(format!(
                "Enregistré à {now}{backup_note}{history_note}"
            )));
        }
        Err(err) => {
            ui.set_status_message(SharedString::from(err.to_string()));
        }
    }
}

pub(crate) fn maybe_auto_save(ui: &AppWindow, state: &mut AppState) {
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

pub(crate) fn apply_line_change(
    ui: &AppWindow,
    state: &mut AppState,
    idx: usize,
    new_line: String,
) {
    if idx < state.raw_lines.len() && state.raw_lines[idx] != new_line {
        state.push_undo();
        state.raw_lines[idx] = new_line;
        state.is_dirty = true;
        state.modified_indices.insert(idx);
        state.revalidate();
        refresh_ui(ui, state);
        maybe_auto_save(ui, state);
    }
}

pub(crate) fn load_file_into_app(ui: &AppWindow, state: &mut AppState, path: &Path) {
    match read_text_lines(path) {
        Ok(lines) => {
            state.current_path = Some(path.to_path_buf());
            state.is_new_document = false;
            state.raw_lines = lines;
            state.is_dirty = false;
            state.modified_indices.clear();
            state.backup_created_for_current = false;
            state.clear_history_stacks();
            state.revalidate();
            state.selected_index = if state.raw_lines.is_empty() {
                None
            } else {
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
            ui.set_active_tab(ActiveTab::Controle);

            if let Ok(history) = record_history(path, &state.validation.summary) {
                ui.set_history_rows(history_to_model(&history));
            }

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
            let msg = err.to_string();
            ui.set_status_message(SharedString::from(msg.as_str()));
            rfd::MessageDialog::new()
                .set_title("Erreur d'ouverture du fichier")
                .set_description(&msg)
                .set_level(rfd::MessageLevel::Error)
                .set_buttons(rfd::MessageButtons::Ok)
                .show();
        }
    }
}

pub(crate) fn new_file_into_app(ui: &AppWindow, state: &mut AppState) {
    state.current_path = None;
    state.is_new_document = true;
    state.raw_lines.clear();
    state.is_dirty = false;
    state.modified_indices.clear();
    state.backup_created_for_current = false;
    state.selected_index = None;
    state.search_query.clear();
    state.filter_mode = FilterMode::All;
    state.status_filter = StatusFilter::All;
    state.sort_column = SortColumn::Line;
    state.sort_ascending = true;
    state.clear_history_stacks();
    state.revalidate();

    ui.set_current_file_name(SharedString::from("Nouveau fichier.txt"));
    ui.set_current_file_path(SharedString::default());
    ui.set_search_query(SharedString::default());
    ui.set_filter_mode(FilterMode::All);
    ui.set_status_filter(StatusFilter::All);
    ui.set_active_tab(ActiveTab::Controle);
    ui.set_export_modal_open(false);
    ui.set_status_message(SharedString::from(
        "Nouveau fichier créé — cliquez sur « + Ligne » pour ajouter des lignes.",
    ));
    refresh_ui(ui, state);
}

pub(crate) fn close_current_file(ui: &AppWindow, state: &mut AppState) {
    state.current_path = None;
    state.is_new_document = false;
    state.raw_lines.clear();
    state.is_dirty = false;
    state.modified_indices.clear();
    state.backup_created_for_current = false;
    state.selected_index = None;
    state.search_query.clear();
    state.filter_mode = FilterMode::All;
    state.status_filter = StatusFilter::All;
    state.sort_column = SortColumn::Line;
    state.sort_ascending = true;
    state.clear_history_stacks();
    state.revalidate();

    ui.set_current_file_name(SharedString::from("Aucun fichier ouvert"));
    ui.set_current_file_path(SharedString::default());
    ui.set_search_query(SharedString::default());
    ui.set_filter_mode(FilterMode::All);
    ui.set_status_filter(StatusFilter::All);
    ui.set_active_tab(ActiveTab::Controle);
    ui.set_export_modal_open(false);
    ui.set_status_message(SharedString::from(
        "Fichier fermé. Ouvrez un fichier .txt ou créez-en un nouveau.",
    ));
    refresh_ui(ui, state);
}

pub(crate) fn read_export_options(ui: &AppWindow) -> ExportOptions {
    ExportOptions {
        titre: ui.get_exp_titre().to_string(),
        direction_regionale: ui.get_exp_drt().to_string(),
        poste_comptable: ui.get_exp_poste().to_string(),
        ordonnateur: ui.get_exp_ordonnateur().to_string(),
        include_totals: ui.get_exp_include_totals(),
        include_observations: ui.get_exp_include_obs(),
    }
}
