#![allow(unused_imports)]
use chrono::Local;
use slint::{CloseRequestResponse, ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use crate::actions::*;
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
pub(crate) const MAX_UNDO_HISTORY: usize = 50;

#[derive(Clone)]
pub(crate) struct UndoSnapshot {
    pub(crate) raw_lines: Vec<String>,
    pub(crate) selected_index: Option<usize>,
    pub(crate) modified_indices: HashSet<usize>,
    pub(crate) is_dirty: bool,
}

pub(crate) struct AppState {
    pub(crate) current_path: Option<PathBuf>,
    pub(crate) is_new_document: bool,
    pub(crate) raw_lines: Vec<String>,
    pub(crate) validation: Arc<ValidationResult>,
    pub(crate) selected_index: Option<usize>,
    pub(crate) search_query: String,
    pub(crate) filter_mode: FilterMode,
    pub(crate) status_filter: StatusFilter,
    pub(crate) sort_column: SortColumn,
    pub(crate) sort_ascending: bool,
    pub(crate) is_dirty: bool,
    pub(crate) modified_indices: HashSet<usize>,
    pub(crate) backup_created_for_current: bool,
    pub(crate) undo_stack: Vec<UndoSnapshot>,
    pub(crate) redo_stack: Vec<UndoSnapshot>,
    pub(crate) rows_model: Rc<LazyRowsModel>,
}

impl AppState {
    pub(crate) fn new() -> Self {
        let validation = Arc::new(parse_and_validate(&[]));
        Self {
            current_path: None,
            is_new_document: false,
            raw_lines: Vec::new(),
            validation: validation.clone(),
            selected_index: None,
            search_query: String::new(),
            filter_mode: FilterMode::All,
            status_filter: StatusFilter::All,
            sort_column: SortColumn::Line,
            sort_ascending: true,
            is_dirty: false,
            modified_indices: HashSet::new(),
            backup_created_for_current: false,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            rows_model: Rc::new(LazyRowsModel::new(validation)),
        }
    }

    pub(crate) fn snapshot(&self) -> UndoSnapshot {
        UndoSnapshot {
            raw_lines: self.raw_lines.clone(),
            selected_index: self.selected_index,
            modified_indices: self.modified_indices.clone(),
            is_dirty: self.is_dirty,
        }
    }

    pub(crate) fn restore(&mut self, snap: UndoSnapshot) {
        self.raw_lines = snap.raw_lines;
        self.selected_index = snap.selected_index;
        self.modified_indices = snap.modified_indices;
        self.is_dirty = snap.is_dirty;
        self.revalidate();
    }

    pub(crate) fn push_undo(&mut self) {
        if self.undo_stack.len() >= MAX_UNDO_HISTORY {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(self.snapshot());
        self.redo_stack.clear();
    }

    pub(crate) fn undo(&mut self) -> bool {
        let Some(prev) = self.undo_stack.pop() else {
            return false;
        };
        self.redo_stack.push(self.snapshot());
        self.restore(prev);
        true
    }

    pub(crate) fn redo(&mut self) -> bool {
        let Some(next) = self.redo_stack.pop() else {
            return false;
        };
        self.undo_stack.push(self.snapshot());
        self.restore(next);
        true
    }

    pub(crate) fn clear_history_stacks(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
    }

    pub(crate) fn has_open_document(&self) -> bool {
        self.is_new_document || self.current_path.is_some() || !self.raw_lines.is_empty()
    }

    pub(crate) fn revalidate(&mut self) {
        self.validation = Arc::new(parse_and_validate(&self.raw_lines));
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
