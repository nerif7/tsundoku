mod backup;
mod cloud;
mod covers;
mod commands;
mod data;
mod isbn;
mod db;
mod gramedia;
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
        // Sampul lokal: `cover://localhost/<hash>.<ext>` (Windows: `http://cover.localhost/…`).
        // Hanya nama berpola hash di folder `covers\` yang dilayani, tidak ada path lain.
        .register_uri_scheme_protocol("cover", |ctx, request| {
            use tauri::http::{Response, StatusCode};
            let name = request.uri().path().trim_start_matches('/').to_string();
            let not_found = || Response::builder().status(StatusCode::NOT_FOUND).body(Vec::new()).unwrap();
            if !covers::is_valid_name(&name) {
                return not_found();
            }
            let Some(path) = ctx.app_handle().try_state::<DbPath>() else { return not_found() };
            match std::fs::read(covers::covers_dir(&path.0).join(&name)) {
                Ok(bytes) => Response::builder()
                    .header("Content-Type", covers::content_type(&name))
                    .header("Cache-Control", "max-age=31536000, immutable")
                    .body(bytes)
                    .unwrap(),
                Err(_) => not_found(),
            }
        })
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
            commands::gramedia_preview,
            commands::gramedia_set_monitor,
            commands::gramedia_try,
            commands::gramedia_save_search,
            commands::gramedia_apply_latest,
            commands::gramedia_ignore,
            commands::gramedia_mark_known,
            commands::incomplete_dismissed,
            commands::dismiss_incomplete,
            commands::get_tags,
            commands::get_tag_stats,
            commands::rename_tag,
            commands::delete_tag,
            commands::get_deleted_books,
            commands::restore_deleted_book,
            commands::update_series,
            commands::backup_db,
            commands::auto_backup,
            commands::backup_status,
            commands::close_check,
            commands::backup_on_close,
            commands::check_backups,
            commands::cache_cover,
            commands::cache_missing_covers,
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
