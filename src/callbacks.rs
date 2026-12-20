#![allow(unused_imports)]
use chrono::Local;
use slint::{CloseRequestResponse, ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::actions::*;
use crate::state::*;
use crate::ui_sync::*;
use crate::*;
use exporter::{export_excel, export_pdf, ExportOptions};
use storage::{
    clear_history, create_backup, load_history, read_text_lines, record_history,
    remove_history_entry, write_text_lines, HistoryEntry,
};
use validator::{
    auto_fix_line, build_fixed_line, fix_raw_line_length, format_centimes, format_centimes_dot,
    generate_anomalies_csv, montant_centimes_digit_count, parse_and_validate,
    parse_montant_to_centimes, sanitize_montant_input, validate_editor_fields, Severity,
    ValidationResult, MONTANT_LEN,
};
pub(crate) fn register_file_callbacks(ui: &AppWindow, state: &Rc<RefCell<AppState>>) {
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

    // Nouveau fichier
    {
        let ui_weak = ui.as_weak();
        let state = state.clone();
        ui.on_new_file(move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            if !confirm_discard_unsaved(&state.borrow()) {
                return;
            }
            new_file_into_app(&ui, &mut state.borrow_mut());
        });
    }

    // Fermer le fichier en cours
    {
        let ui_weak = ui.as_weak();
        let state = state.clone();
        ui.on_close_file(move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            if !confirm_discard_unsaved(&state.borrow()) {
                return;
            }
            close_current_file(&ui, &mut state.borrow_mut());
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

    // Retirer de l'historique le fichier introuvable affiché dans l'alerte
    {
        let ui_weak = ui.as_weak();
        ui.on_remove_alert_history_entry(move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let target = ui.get_alert_path().to_string();
            ui.set_alert_open(false);
            if target.is_empty() {
                return;
            }
            match remove_history_entry(&target) {
                Ok(entries) => {
                    ui.set_history_rows(history_to_model(&entries));
                    ui.set_status_message(SharedString::from(
                        "Entrée retirée de l'historique.",
                    ));
                }
                Err(err) => {
                    ui.set_status_message(SharedString::from(err.to_string()));
                }
            }
        });
    }

    // Rouvrir depuis l'historique (lecture asynchrone + alerte intégrée toujours visible)
    {
        let ui_weak = ui.as_weak();
        let state = state.clone();
        let load_timer: Rc<RefCell<Option<slint::Timer>>> = Rc::new(RefCell::new(None));
        ui.on_open_history_file(move |path_str| {
            let Some(ui) = ui_weak.upgrade() else { return };
            if !confirm_discard_unsaved(&state.borrow()) {
                return;
            }
            let path = PathBuf::from(path_str.as_str());
            ui.set_status_message(SharedString::from(format!(
                "Vérification et ouverture de {}...",
                path.display()
            )));

            let (tx, rx) = std::sync::mpsc::channel::<Result<Vec<String>, (String, String)>>();
            let worker_path = path.clone();
            std::thread::spawn(move || {
                let res = match std::fs::metadata(&worker_path) {
                    Err(io_err) => Err(diagnose_unavailable_file(&worker_path, &io_err)),
                    Ok(meta) if !meta.is_file() => Err((
                        "Chemin invalide".to_string(),
                        "Ce chemin ne correspond plus à un fichier valide.".to_string(),
                    )),
                    Ok(_) => read_text_lines(&worker_path).map_err(|e| {
                        (
                            "Erreur de lecture du fichier".to_string(),
                            format!("Impossible de lire le fichier : {e}"),
                        )
                    }),
                };
                let _ = tx.send(res);
            });

            let timer = slint::Timer::default();
            let ui_weak_poll = ui_weak.clone();
            let state_poll = state.clone();
            let load_timer_poll = load_timer.clone();
            let path_poll = path;
            timer.start(
                slint::TimerMode::Repeated,
                std::time::Duration::from_millis(40),
                move || match rx.try_recv() {
                    Ok(Ok(lines)) => {
                        if let Some(t) = load_timer_poll.borrow_mut().take() {
                            t.stop();
                        }
                        if let Some(ui) = ui_weak_poll.upgrade() {
                            apply_loaded_lines(&ui, &mut state_poll.borrow_mut(), &path_poll, lines);
                        }
                    }
                    Ok(Err((title, msg))) => {
                        if let Some(t) = load_timer_poll.borrow_mut().take() {
                            t.stop();
                        }
                        if let Some(ui) = ui_weak_poll.upgrade() {
                            ui.set_status_message(SharedString::from(format!(
                                "{title} : {}",
                                path_poll.display()
                            )));
                            show_alert(&ui, &title, &msg, Some(&path_poll), true);
                        }
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => {}
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        if let Some(t) = load_timer_poll.borrow_mut().take() {
                            t.stop();
                        }
                        if let Some(ui) = ui_weak_poll.upgrade() {
                            show_alert(
                                &ui,
                                "Erreur d'ouverture",
                                "La lecture du fichier a été interrompue de manière inattendue.",
                                Some(&path_poll),
                                true,
                            );
                        }
                    }
                },
            );
            *load_timer.borrow_mut() = Some(timer);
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

pub(crate) fn register_export_callbacks(ui: &AppWindow, state: &Rc<RefCell<AppState>>) {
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
                    Err(e) => ui
                        .set_status_message(SharedString::from(format!("Erreur export CSV : {e}"))),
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

pub(crate) fn register_navigation_callbacks(ui: &AppWindow, state: &Rc<RefCell<AppState>>) {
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

    // Filtre par statut (P / D / I)
    {
        let ui_weak = ui.as_weak();
        let state = state.clone();
        ui.on_status_filter_changed(move |sf| {
            let Some(ui) = ui_weak.upgrade() else { return };
            ui.set_status_filter(sf);
            let mut st = state.borrow_mut();
            st.status_filter = sf;
            refresh_ui(&ui, &st);
        });
    }

    // Tri par colonne (ORDER BY)
    {
        let ui_weak = ui.as_weak();
        let state = state.clone();
        ui.on_sort_by(move |col| {
            let Some(ui) = ui_weak.upgrade() else { return };
            let mut st = state.borrow_mut();
            if st.sort_column == col {
                st.sort_ascending = !st.sort_ascending;
            } else {
                st.sort_column = col;
                st.sort_ascending = true;
            }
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
            let current_pos = st
                .selected_index
                .and_then(|sel| st.rows_model.position_of_line(sel));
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
            if let Some(line_idx) = st.rows_model.line_index_at(next_pos) {
                st.selected_index = Some(line_idx);
                refresh_selection(&ui, &st);
            }
        });
    }
}

pub(crate) fn register_edit_callbacks(ui: &AppWindow, state: &Rc<RefCell<AppState>>) {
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
