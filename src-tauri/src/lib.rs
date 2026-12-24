mod backup;
mod cloud;
mod commands;
mod data;
mod isbn;
mod db;
mod models;
mod series;

use commands::{DbPath, DbState};
use std::sync::Mutex;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let db_dir = std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|p| p.to_path_buf()))
                .unwrap_or_else(|| {
                    app.path().app_data_dir().expect("failed to get app data dir")
                });
            std::fs::create_dir_all(&db_dir).ok();
            let db_path = db_dir.join("books.db");
            let conn = db::init_db(&db_path).expect("failed to initialize database");
            app.manage(DbState(Mutex::new(conn)));
            app.manage(DbPath(db_path));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_books,
            commands::add_book,
            commands::update_book,
            commands::delete_book,
            commands::get_series,
            commands::get_tags,
            commands::update_series,
            commands::backup_db,
            commands::auto_backup,
            commands::backup_status,
            commands::close_check,
            commands::backup_on_close,
            commands::check_backups,
            commands::cloud_info,
            commands::cloud_save,
            commands::cloud_clear,
            commands::cloud_test,
            commands::cloud_sync,
            commands::cloud_list_backups,
            commands::cloud_download_backup,
            commands::open_backup_folder,
            commands::export_books,
            commands::preview_import,
            commands::apply_import,
            commands::pick_restore_file,
            commands::apply_restore,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
