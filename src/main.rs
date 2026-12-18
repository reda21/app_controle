#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod callbacks;
mod error;
mod exporter;
mod review;
mod state;
mod storage;
mod ui_sync;
mod validator;

use slint::{ComponentHandle, ModelRc};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use storage::{load_history, load_settings, save_settings, Settings};

slint::include_modules!();

use actions::load_file_into_app;
use callbacks::{
    register_edit_callbacks, register_export_callbacks, register_file_callbacks,
    register_navigation_callbacks,
};
use state::AppState;
use ui_sync::history_to_model;

fn main() -> Result<(), slint::PlatformError> {
    let ui = AppWindow::new()?;
    let state = Rc::new(RefCell::new(AppState::new()));

    // Lier une seule fois le VecModel persistant des lignes
    ui.set_rows(ModelRc::from(state.borrow().rows_model.clone()));

    // Thème mémorisé (clair/sombre)
    ui.global::<Palette>()
        .set_dark_mode(load_settings().dark_mode);
    ui.on_theme_changed(|dark_mode| {
        // Échec non bloquant : le thème reste appliqué pour la session.
        let _ = save_settings(&Settings { dark_mode });
    });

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

    review::register(&ui, &state);
    ui.run()
}
