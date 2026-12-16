#![allow(unused_imports)]
use chrono::Local;
use slint::{
    CloseRequestResponse, ComponentHandle, Model, ModelNotify, ModelRc, ModelTracker, SharedString,
    VecModel,
};
use std::cell::RefCell;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use crate::actions::*;
use crate::state::*;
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
/// Modèle paresseux pour le `ListView` Slint : ne stocke que les indices filtrés
/// et ne construit les `RowItem` qu'à la demande pour les lignes visibles à l'écran.
struct LazyRowsData {
    validation: Arc<ValidationResult>,
    visible_indices: Vec<usize>,
    modified_indices: HashSet<usize>,
}

pub(crate) struct LazyRowsModel {
    data: RefCell<LazyRowsData>,
    notify: ModelNotify,
}

impl LazyRowsModel {
    pub(crate) fn new(validation: Arc<ValidationResult>) -> Self {
        Self {
            data: RefCell::new(LazyRowsData {
                validation,
                visible_indices: Vec::new(),
                modified_indices: HashSet::new(),
            }),
            notify: ModelNotify::default(),
        }
    }

    pub(crate) fn update(
        &self,
        validation: Arc<ValidationResult>,
        visible_indices: Vec<usize>,
        modified_indices: HashSet<usize>,
    ) {
        {
            let mut d = self.data.borrow_mut();
            d.validation = validation;
            d.visible_indices = visible_indices;
            d.modified_indices = modified_indices;
        }
        self.notify.reset();
    }

    pub(crate) fn position_of_line(&self, line_index: usize) -> Option<usize> {
        self.data
            .borrow()
            .visible_indices
            .iter()
            .position(|&idx| idx == line_index)
    }

    pub(crate) fn line_index_at(&self, row: usize) -> Option<usize> {
        self.data.borrow().visible_indices.get(row).copied()
    }
}

impl Model for LazyRowsModel {
    type Data = RowItem;

    fn row_count(&self) -> usize {
        self.data.borrow().visible_indices.len()
    }

    fn row_data(&self, row: usize) -> Option<Self::Data> {
        let d = self.data.borrow();
        let idx = *d.visible_indices.get(row)?;
        let line = d.validation.lines.get(idx)?;

        let (status_label, issue_summary) = if line.issues.is_empty() {
            ("OK", "Valide".to_string())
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
            (label, summary)
        };

        let m1_disp = line
            .montant1_centimes
            .map(format_centimes)
            .unwrap_or_else(|| line.montant1_raw.clone());
        let m2_disp = line
            .montant2_centimes
            .map(format_centimes)
            .unwrap_or_else(|| line.montant2_raw.clone());

        Some(RowItem {
            line_index: idx as i32,
            line_number: line.line_number as i32,
            severity: severity_to_level(line.severity),
            modified: d.modified_indices.contains(&idx),
            status_label: SharedString::from(status_label),
            rip: SharedString::from(line.rip.as_str()),
            montant1: SharedString::from(m1_disp),
            montant2: SharedString::from(m2_disp),
            nss: SharedString::from(line.nss.as_str()),
            nom: SharedString::from(line.nom_raw.trim_end()),
            issue_summary: SharedString::from(issue_summary),
            char_len: line.char_len as i32,
        })
    }

    fn model_tracker(&self) -> &dyn ModelTracker {
        &self.notify
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

pub(crate) fn severity_to_level(sev: Severity) -> SeverityLevel {
    match sev {
        Severity::Ok => SeverityLevel::Ok,
        Severity::Warning => SeverityLevel::Warning,
        Severity::Error => SeverityLevel::Error,
    }
}

pub(crate) fn history_to_model(entries: &[HistoryEntry]) -> ModelRc<HistoryRow> {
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

pub(crate) fn confirm_discard_unsaved(state: &AppState) -> bool {
    if !state.is_dirty {
        return true;
    }
    let count = state.modified_indices.len();
    let detail = if count > 0 {
        format!(
            "{count} ligne(s) modifiée(s) n'ont pas encore été enregistrées.\nVoulez-vous vraiment continuer et abandonner ces modifications ?"
        )
    } else {
        "Des modifications non enregistrées sont en cours.\nVoulez-vous vraiment continuer et les abandonner ?".to_string()
    };

    rfd::MessageDialog::new()
        .set_title("Modifications non enregistrées")
        .set_description(&detail)
        .set_level(rfd::MessageLevel::Warning)
        .set_buttons(rfd::MessageButtons::YesNo)
        .show()
        == rfd::MessageDialogResult::Yes
}

pub(crate) fn refresh_ui(ui: &AppWindow, state: &AppState) {
    let sum = &state.validation.summary;
    ui.set_has_file(state.current_path.is_some() || !state.raw_lines.is_empty());
    ui.set_is_dirty(state.is_dirty);
    ui.set_modified_count(state.modified_indices.len() as i32);
    ui.set_can_undo(!state.undo_stack.is_empty());
    ui.set_can_redo(!state.redo_stack.is_empty());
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
    let mut visible_indices = Vec::with_capacity(state.validation.lines.len());

    for (idx, line) in state.validation.lines.iter().enumerate() {
        let pass_filter = match state.filter_mode {
            FilterMode::All => true,
            FilterMode::Anomalies => line.severity != Severity::Ok,
            FilterMode::Errors => line.severity == Severity::Error,
            FilterMode::Warnings => line.severity == Severity::Warning,
            FilterMode::Valid => line.severity == Severity::Ok,
        };
        if !pass_filter {
            continue;
        }

        if !query.is_empty() && !line.search_haystack.contains(&query) {
            continue;
        }

        visible_indices.push(idx);
    }

    state.rows_model.update(
        state.validation.clone(),
        visible_indices,
        state.modified_indices.clone(),
    );
    refresh_selection(ui, state);
}

pub(crate) fn refresh_selection(ui: &AppWindow, state: &AppState) {
    if let Some(idx) = state.selected_index {
        if let Some(line) = state.validation.lines.get(idx) {
            ui.set_selected_line_index(idx as i32);
            ui.set_has_selection(true);
            ui.set_edit_line_modified(state.modified_indices.contains(&idx));
            ui.set_edit_line_number(line.line_number as i32);
            let nom_trimmed = line.nom_raw.trim_end();
            let m1_edit = line
                .montant1_centimes
                .map(format_centimes_dot)
                .unwrap_or_else(|| line.montant1_raw.clone());
            let m2_edit = line
                .montant2_centimes
                .map(format_centimes_dot)
                .unwrap_or_else(|| line.montant2_raw.clone());
            ui.set_edit_rip(SharedString::from(line.rip.as_str()));
            ui.set_edit_m1(SharedString::from(m1_edit.as_str()));
            ui.set_edit_m2(SharedString::from(m2_edit.as_str()));
            ui.set_edit_nss(SharedString::from(line.nss.as_str()));
            ui.set_edit_nom(SharedString::from(nom_trimmed));
            ui.set_edit_statut(SharedString::from(line.statut.as_str()));
            ui.set_edit_raw(SharedString::from(line.raw.as_str()));
            ui.set_edit_raw_len(line.char_len as i32);
            ui.set_edit_rip_len(line.rip.chars().count() as i32);
            ui.set_edit_m1_len(montant_centimes_digit_count(&m1_edit) as i32);
            ui.set_edit_m2_len(montant_centimes_digit_count(&m2_edit) as i32);
            ui.set_edit_nss_len(line.nss.chars().count() as i32);
            ui.set_edit_statut_len(line.statut.chars().count() as i32);
            ui.set_edit_nom_len(nom_trimmed.chars().count() as i32);
            ui.set_edit_form_error(SharedString::default());

            let issues: Vec<IssueItem> = line
                .issues
                .iter()
                .map(|iss| IssueItem {
                    severity: severity_to_level(iss.severity),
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
