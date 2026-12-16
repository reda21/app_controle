#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod error;
mod exporter;
mod storage;
mod validator;

use chrono::Local;
use slint::{CloseRequestResponse, ComponentHandle, Model, ModelRc, SharedString, VecModel};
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
    auto_fix_line, build_fixed_line, fix_raw_line_length, format_centimes, format_centimes_dot,
    generate_anomalies_csv, montant_centimes_digit_count, parse_and_validate,
    parse_montant_to_centimes, sanitize_montant_input, validate_editor_fields, Severity,
    ValidationResult, MONTANT_LEN,
};

slint::include_modules!();

const MAX_UNDO_HISTORY: usize = 50;

#[derive(Clone)]
struct UndoSnapshot {
    raw_lines: Vec<String>,
    selected_index: Option<usize>,
    modified_indices: HashSet<usize>,
    is_dirty: bool,
}

struct AppState {
    current_path: Option<PathBuf>,
    raw_lines: Vec<String>,
    validation: ValidationResult,
    selected_index: Option<usize>,
    search_query: String,
    filter_mode: FilterMode,
    is_dirty: bool,
    modified_indices: HashSet<usize>,
    backup_created_for_current: bool,
    undo_stack: Vec<UndoSnapshot>,
    redo_stack: Vec<UndoSnapshot>,
    rows_model: Rc<VecModel<RowItem>>,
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
            filter_mode: FilterMode::All,
            is_dirty: false,
            modified_indices: HashSet::new(),
            backup_created_for_current: false,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            rows_model: Rc::new(VecModel::default()),
        }
    }

    fn snapshot(&self) -> UndoSnapshot {
        UndoSnapshot {
            raw_lines: self.raw_lines.clone(),
            selected_index: self.selected_index,
            modified_indices: self.modified_indices.clone(),
            is_dirty: self.is_dirty,
        }
    }

    fn restore(&mut self, snap: UndoSnapshot) {
        self.raw_lines = snap.raw_lines;
        self.selected_index = snap.selected_index;
        self.modified_indices = snap.modified_indices;
        self.is_dirty = snap.is_dirty;
        self.revalidate();
    }

    fn push_undo(&mut self) {
        if self.undo_stack.len() >= MAX_UNDO_HISTORY {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(self.snapshot());
        self.redo_stack.clear();
    }

    fn undo(&mut self) -> bool {
        let Some(prev) = self.undo_stack.pop() else {
            return false;
        };
        self.redo_stack.push(self.snapshot());
        self.restore(prev);
        true
    }

    fn redo(&mut self) -> bool {
        let Some(next) = self.redo_stack.pop() else {
            return false;
        };
        self.undo_stack.push(self.snapshot());
        self.restore(next);
        true
    }

    fn clear_history_stacks(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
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

fn severity_to_level(sev: Severity) -> SeverityLevel {
    match sev {
        Severity::Ok => SeverityLevel::Ok,
        Severity::Warning => SeverityLevel::Warning,
        Severity::Error => SeverityLevel::Error,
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

fn confirm_discard_unsaved(state: &AppState) -> bool {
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

fn refresh_ui(ui: &AppWindow, state: &AppState) {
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
    let mut visible_rows = Vec::with_capacity(state.validation.lines.len());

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

        visible_rows.push(RowItem {
            line_index: idx as i32,
            line_number: line.line_number as i32,
            severity: severity_to_level(line.severity),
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

    state.rows_model.set_vec(visible_rows);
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

fn perform_save(ui: &AppWindow, state: &mut AppState, target_path: Option<PathBuf>) {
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

fn apply_line_change(ui: &AppWindow, state: &mut AppState, idx: usize, new_line: String) {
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

fn apply_batch_fix(
    ui: &AppWindow,
    state: &mut AppState,
    fix_rip: bool,
    fix_nss: bool,
    normalize_names: bool,
    action_label: &str,
    empty_msg: &str,
) {
    let mut changed_indices = Vec::new();
    let new_lines: Vec<String> = state
        .validation
        .lines
        .iter()
        .enumerate()
        .map(|(i, line)| {
            let fixed = auto_fix_line(line, fix_rip, fix_nss, normalize_names);
            if fixed != line.raw {
                changed_indices.push(i);
            }
            fixed
        })
        .collect();

    let changed = changed_indices.len();
    if changed == 0 {
        ui.set_status_message(SharedString::from(empty_msg));
        return;
    }

    state.push_undo();
    state.raw_lines = new_lines;
    state.is_dirty = true;
    for i in changed_indices {
        state.modified_indices.insert(i);
    }
    state.revalidate();
    refresh_ui(ui, state);
    maybe_auto_save(ui, state);

    if ui.get_auto_save_enabled() && state.current_path.is_some() {
        ui.set_status_message(SharedString::from(format!(
            "{changed} {action_label} et enregistrée(s)."
        )));
    } else {
        ui.set_status_message(SharedString::from(format!(
            "{changed} {action_label} ({} modifiée(s) en attente d'enregistrement).",
            state.modified_indices.len()
        )));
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
            ui.set_status_message(SharedString::from(err.to_string()));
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

fn register_file_callbacks(ui: &AppWindow, state: &Rc<RefCell<AppState>>) {
    // Basculer plein écran
    {
        let ui_weak = ui.as_weak();
        ui.on_toggle_fullscreen(move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let next = !ui.window().is_fullscreen();
            ui.window().set_fullscreen(next);
            ui.set_is_fullscreen(next);
        });
    }

    // Protection fermeture de fenêtre avec modifications non enregistrées (Oui / Non / Annuler)
    {
        let ui_weak = ui.as_weak();
        let state = state.clone();
        ui.window().on_close_requested(move || {
            let is_dirty = state.borrow().is_dirty;
            if !is_dirty {
                return CloseRequestResponse::HideWindow;
            }

            let count = state.borrow().modified_indices.len();
            let detail = if count > 0 {
                format!(
                    "{count} ligne(s) modifiée(s) n'ont pas encore été enregistrées.\nVoulez-vous enregistrer vos modifications avant de quitter ?"
                )
            } else {
                "Des modifications non enregistrées sont en cours.\nVoulez-vous enregistrer vos modifications avant de quitter ?".to_string()
            };

            let choice = rfd::MessageDialog::new()
                .set_title("Modifications non enregistrées")
                .set_description(&detail)
                .set_level(rfd::MessageLevel::Warning)
                .set_buttons(rfd::MessageButtons::YesNoCancel)
                .show();

            match choice {
                rfd::MessageDialogResult::Yes => {
                    let Some(ui) = ui_weak.upgrade() else {
                        return CloseRequestResponse::HideWindow;
                    };
                    let mut st = state.borrow_mut();
                    if st.current_path.is_some() {
                        perform_save(&ui, &mut st, None);
                    } else if let Some(path) = rfd::FileDialog::new()
                        .add_filter("Fichiers texte", &["txt"])
                        .set_file_name("fichier_corrige.txt")
                        .save_file()
                    {
                        perform_save(&ui, &mut st, Some(path));
                    } else {
                        return CloseRequestResponse::KeepWindowShown;
                    }

                    if st.is_dirty {
                        CloseRequestResponse::KeepWindowShown
                    } else {
                        CloseRequestResponse::HideWindow
                    }
                }
                rfd::MessageDialogResult::No => CloseRequestResponse::HideWindow,
                _ => CloseRequestResponse::KeepWindowShown,
            }
        });
    }

    // Ouvrir fichier
    {
        let ui_weak = ui.as_weak();
        let state = state.clone();
        ui.on_open_file(move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            if !confirm_discard_unsaved(&state.borrow()) {
                return;
            }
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

    // Rouvrir depuis l'historique
    {
        let ui_weak = ui.as_weak();
        let state = state.clone();
        ui.on_open_history_file(move |path_str| {
            let Some(ui) = ui_weak.upgrade() else { return };
            if !confirm_discard_unsaved(&state.borrow()) {
                return;
            }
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
            match clear_history() {
                Ok(empty) => {
                    ui.set_history_rows(history_to_model(&empty));
                    ui.set_status_message(SharedString::from("Historique effacé."));
                }
                Err(err) => {
                    ui.set_status_message(SharedString::from(err.to_string()));
                }
            }
        });
    }
}

fn register_export_callbacks(ui: &AppWindow, state: &Rc<RefCell<AppState>>) {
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

    // Exporter PDF officiel A4 Paysage (thread secondaire)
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
                let validation = state.borrow().validation.clone();
                let ui_handle = ui.as_weak();

                ui.set_export_modal_open(false);
                ui.set_status_message(SharedString::from("Génération du PDF en cours..."));

                std::thread::spawn(move || {
                    let result = export_pdf(&path, &validation, &opts);
                    let msg = match result {
                        Ok(()) => format!("PDF exporté avec succès : {}", path.display()),
                        Err(e) => e.to_string(),
                    };
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(ui) = ui_handle.upgrade() {
                            ui.set_status_message(SharedString::from(msg));
                        }
                    });
                });
            }
        });
    }

    // Exporter Excel (.xlsx) officiel A4 Paysage (thread secondaire)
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
                let validation = state.borrow().validation.clone();
                let ui_handle = ui.as_weak();

                ui.set_export_modal_open(false);
                ui.set_status_message(SharedString::from(
                    "Génération du fichier Excel en cours...",
                ));

                std::thread::spawn(move || {
                    let result = export_excel(&path, &validation, &opts);
                    let msg = match result {
                        Ok(()) => format!("Fichier Excel exporté : {}", path.display()),
                        Err(e) => e.to_string(),
                    };
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(ui) = ui_handle.upgrade() {
                            ui.set_status_message(SharedString::from(msg));
                        }
                    });
                });
            }
        });
    }
}

fn register_navigation_callbacks(ui: &AppWindow, state: &Rc<RefCell<AppState>>) {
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

    // Navigation clavier Haut / Bas dans les lignes visibles
    {
        let ui_weak = ui.as_weak();
        let state = state.clone();
        ui.on_select_adjacent_line(move |delta| {
            let Some(ui) = ui_weak.upgrade() else { return };
            let mut st = state.borrow_mut();
            let count = st.rows_model.row_count();
            if count == 0 {
                return;
            }
            let current_pos = st.selected_index.and_then(|sel| {
                (0..count).find(|&pos| {
                    st.rows_model
                        .row_data(pos)
                        .is_some_and(|r| r.line_index == sel as i32)
                })
            });
            let next_pos = match current_pos {
                Some(pos) => {
                    if delta > 0 {
                        (pos + 1).min(count - 1)
                    } else {
                        pos.saturating_sub(1)
                    }
                }
                None => 0,
            };
            if let Some(row) = st.rows_model.row_data(next_pos) {
                if row.line_index >= 0 {
                    st.selected_index = Some(row.line_index as usize);
                    refresh_selection(&ui, &st);
                }
            }
        });
    }
}

fn register_edit_callbacks(ui: &AppWindow, state: &Rc<RefCell<AppState>>) {
    // Annuler (Ctrl+Z)
    {
        let ui_weak = ui.as_weak();
        let state = state.clone();
        ui.on_undo(move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let mut st = state.borrow_mut();
            if st.undo() {
                refresh_ui(&ui, &st);
                ui.set_status_message(SharedString::from("Dernière modification annulée."));
            }
        });
    }

    // Rétablir (Ctrl+Y / Ctrl+Shift+Z)
    {
        let ui_weak = ui.as_weak();
        let state = state.clone();
        ui.on_redo(move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let mut st = state.borrow_mut();
            if st.redo() {
                refresh_ui(&ui, &st);
                ui.set_status_message(SharedString::from("Modification rétablie."));
            }
        });
    }

    // Normaliser tous les noms en MAJUSCULES ASCII
    {
        let ui_weak = ui.as_weak();
        let state = state.clone();
        ui.on_normalize_all_names(move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            apply_batch_fix(
                &ui,
                &mut state.borrow_mut(),
                false,
                false,
                true,
                "ligne(s) normalisée(s)",
                "Tous les noms sont déjà normalisés.",
            );
        });
    }

    // Corriger toutes les clés RIP Algérie Poste
    {
        let ui_weak = ui.as_weak();
        let state = state.clone();
        ui.on_fix_all_rip_keys(move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            apply_batch_fix(
                &ui,
                &mut state.borrow_mut(),
                true,
                false,
                false,
                "clé(s) RIP corrigée(s)",
                "Aucune clé RIP Algérie Poste erronée à corriger.",
            );
        });
    }

    // Compteurs de caractères en direct sur chaque champ
    {
        let ui_weak = ui.as_weak();
        ui.on_field_text_edited(move |field, val| {
            let Some(ui) = ui_weak.upgrade() else { return };
            let len = val.chars().count() as i32;
            match field {
                EditField::Rip => ui.set_edit_rip_len(len),
                EditField::M1 => {
                    let sanitized = sanitize_montant_input(val.as_str());
                    if sanitized != val.as_str() {
                        ui.set_edit_m1(SharedString::from(sanitized.as_str()));
                    }
                    ui.set_edit_m1_len(montant_centimes_digit_count(&sanitized) as i32);
                }
                EditField::M2 => {
                    let sanitized = sanitize_montant_input(val.as_str());
                    if sanitized != val.as_str() {
                        ui.set_edit_m2(SharedString::from(sanitized.as_str()));
                    }
                    ui.set_edit_m2_len(montant_centimes_digit_count(&sanitized) as i32);
                }
                EditField::Nss => ui.set_edit_nss_len(len),
                EditField::Statut => ui.set_edit_statut_len(len),
                EditField::Nom => ui.set_edit_nom_len(len),
            }
            ui.set_edit_form_error(SharedString::default());
        });
    }

    // Compteur temps réel sur la ligne brute
    {
        let ui_weak = ui.as_weak();
        ui.on_raw_text_edited(move |val| {
            if let Some(ui) = ui_weak.upgrade() {
                let count = val.chars().filter(|&c| c != '\r' && c != '\n').count();
                ui.set_edit_raw_len(count as i32);
            }
        });
    }

    // Corriger la longueur brute à exactement 87 caractères
    {
        let ui_weak = ui.as_weak();
        ui.on_fix_raw_length(move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let fixed = fix_raw_line_length(ui.get_edit_raw().as_str());
            ui.set_edit_raw_len(fixed.chars().count() as i32);
            ui.set_edit_raw(SharedString::from(fixed));
        });
    }

    // Appliquer les champs édités (validation complète de tous les champs)
    {
        let ui_weak = ui.as_weak();
        let state = state.clone();
        ui.on_apply_fields_edit(move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let rip = ui.get_edit_rip();
            let m1 = ui.get_edit_m1();
            let m2 = ui.get_edit_m2();
            let nss = ui.get_edit_nss();
            let nom = ui.get_edit_nom();
            let statut = ui.get_edit_statut();

            if let Err(msg) = validate_editor_fields(
                rip.as_str(),
                m1.as_str(),
                m2.as_str(),
                nss.as_str(),
                nom.as_str(),
                statut.as_str(),
            ) {
                ui.set_edit_form_error(SharedString::from(msg.as_str()));
                ui.set_status_message(SharedString::from(msg));
                return;
            }
            ui.set_edit_form_error(SharedString::default());

            let m1_raw = match parse_montant_to_centimes(m1.as_str(), "Net à payer") {
                Ok(c) => format!("{c:0>width$}", width = MONTANT_LEN),
                Err(_) => return,
            };
            let m2_raw = match parse_montant_to_centimes(m2.as_str(), "Prime rend.") {
                Ok(c) => format!("{c:0>width$}", width = MONTANT_LEN),
                Err(_) => return,
            };

            let mut st = state.borrow_mut();
            let Some(idx) = st.selected_index else { return };
            let rebuilt = build_fixed_line(
                rip.trim(),
                m1_raw.as_str(),
                m2_raw.as_str(),
                nss.trim(),
                nom.as_str(),
                statut.trim(),
            );
            apply_line_change(&ui, &mut st, idx, rebuilt);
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
            let cleaned: String = ui
                .get_edit_raw()
                .chars()
                .filter(|&c| c != '\r' && c != '\n')
                .collect();
            apply_line_change(&ui, &mut st, idx, cleaned);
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
                apply_line_change(&ui, &mut st, idx, fixed);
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
                st.push_undo();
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
            st.push_undo();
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
}

fn main() -> Result<(), slint::PlatformError> {
    let ui = AppWindow::new()?;
    let state = Rc::new(RefCell::new(AppState::new()));

    // Lier une seule fois le VecModel persistant des lignes
    ui.set_rows(ModelRc::from(state.borrow().rows_model.clone()));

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

    register_file_callbacks(&ui, &state);
    register_export_callbacks(&ui, &state);
    register_navigation_callbacks(&ui, &state);
    register_edit_callbacks(&ui, &state);

    ui.run()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_undo_redo_lifecycle() {
        let mut st = AppState::new();
        st.raw_lines.push("ligne A".to_string());
        st.revalidate();

        st.push_undo();
        st.raw_lines[0] = "ligne B".to_string();
        st.is_dirty = true;
        st.revalidate();
        assert_eq!(st.raw_lines[0], "ligne B");
        assert!(st.is_dirty);

        assert!(st.undo());
        assert_eq!(st.raw_lines[0], "ligne A");
        assert!(!st.is_dirty);
        assert!(!st.undo());

        assert!(st.redo());
        assert_eq!(st.raw_lines[0], "ligne B");
        assert!(st.is_dirty);
        assert!(!st.redo());
    }
}
