mod browser;
mod commands;
mod db;
mod dedup;
mod downloader;
mod exif;
mod sync_server;

use browser::BrowserSessionState;
use commands::SharedAppState;
use db::Database;
use downloader::DownloadManager;
use std::sync::{Arc, Mutex};
use sync_server::SyncServerManager;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let data_dir = app
                .path()
                .app_local_data_dir()
                .expect("failed to resolve app_local_data_dir");
            let db_path = data_dir.join("mirage_photos.db");
            let db = Arc::new(Database::open(&db_path).expect("failed to open SQLite database"));

            app.manage(SharedAppState {
                db,
                browser: Arc::new(Mutex::new(BrowserSessionState::default())),
                downloader: Arc::new(DownloadManager::new()),
                sync_server: Arc::new(SyncServerManager::new()),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_app_state,
            commands::accept_disclaimer,
            commands::set_app_mode,
            commands::set_theme,
            commands::open_google_photos_webview,
            commands::close_google_photos_webview,
            commands::query_media,
            commands::ingest_media_items,
            commands::scroll_older_photos,
            commands::seed_demo_library,
            commands::check_local_duplicates,
            commands::start_bulk_download,
            commands::get_download_status,
            commands::set_download_paused,
            commands::cancel_downloads,
            commands::start_sync_server,
            commands::stop_sync_server,
            commands::get_sync_status,
            commands::set_sync_paused,
            commands::mobile_pair_and_pull,
            commands::discover_desktops,
        ])
        .run(tauri::generate_context!())
        .expect("error while running MiragePhotos Tauri application");
}
