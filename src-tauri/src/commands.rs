use crate::browser::{
    close_isolated_browser, isolated_profile_dir, open_isolated_browser,
    scroll_browser_for_older_photos, BrowserSessionState,
};
use crate::db::Database;
use crate::dedup::find_local_duplicates;
use crate::downloader::DownloadManager;
use crate::sync_server::SyncServerManager;
use chrono::Utc;
use gphotos_core::{
    AppMode, AppStateSnapshot, DiscoveredDesktop, DownloadQueueSnapshot, DuplicateMatch,
    MediaFilter, MediaItem, MediaKind, MediaQueryResult, StorageTier, SyncServerStatus,
    ThemePreference,
};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};

pub struct SharedAppState {
    pub db: Arc<Database>,
    pub browser: Arc<Mutex<BrowserSessionState>>,
    pub downloader: Arc<DownloadManager>,
    pub sync_server: Arc<SyncServerManager>,
}

#[tauri::command]
pub fn get_app_state(
    app: AppHandle,
    state: State<'_, SharedAppState>,
) -> Result<AppStateSnapshot, String> {
    let (disclaimer_accepted, disclaimer_accepted_at) = state
        .db
        .is_disclaimer_accepted()
        .map_err(|e| e.to_string())?;
    let app_mode = state.db.get_app_mode().map_err(|e| e.to_string())?;
    let theme = state.db.get_theme().map_err(|e| e.to_string())?;
    let indexed_count = state.db.get_indexed_count().map_err(|e| e.to_string())?;
    let browser = state
        .browser
        .lock()
        .map_err(|_| "Browser state lock poisoned".to_string())?;
    let profile_dir = isolated_profile_dir(&app).display().to_string();

    Ok(AppStateSnapshot {
        disclaimer_accepted,
        disclaimer_accepted_at,
        app_mode,
        is_mobile: cfg!(target_os = "android"),
        theme,
        webview_open: browser.webview_open,
        google_session_detected: browser.google_session_detected,
        google_account_hint: browser.google_account_hint.clone(),
        profile_dir,
        indexed_count,
    })
}

#[tauri::command]
pub fn accept_disclaimer(
    app: AppHandle,
    state: State<'_, SharedAppState>,
) -> Result<AppStateSnapshot, String> {
    state.db.accept_disclaimer().map_err(|e| e.to_string())?;
    get_app_state(app, state)
}

#[tauri::command]
pub fn set_app_mode(
    mode: AppMode,
    app: AppHandle,
    state: State<'_, SharedAppState>,
) -> Result<AppStateSnapshot, String> {
    state.db.set_app_mode(&mode).map_err(|e| e.to_string())?;
    get_app_state(app, state)
}

#[tauri::command]
pub fn set_theme(
    theme: ThemePreference,
    state: State<'_, SharedAppState>,
) -> Result<ThemePreference, String> {
    state.db.set_theme(&theme).map_err(|e| e.to_string())?;
    Ok(theme)
}

#[tauri::command]
pub fn open_google_photos_webview(
    app: AppHandle,
    state: State<'_, SharedAppState>,
) -> Result<(), String> {
    let (accepted, _) = state
        .db
        .is_disclaimer_accepted()
        .map_err(|e| e.to_string())?;
    if !accepted {
        return Err("Disclaimer must be accepted before opening Google Photos.".to_string());
    }
    open_isolated_browser(&app, Arc::clone(&state.browser))
}

#[tauri::command]
pub fn close_google_photos_webview(
    app: AppHandle,
    state: State<'_, SharedAppState>,
) -> Result<(), String> {
    close_isolated_browser(&app, &state.browser)
}

// --- Phase 2: Indexing, Querying & Duplicate Check ---

#[tauri::command]
pub fn query_media(
    filter: MediaFilter,
    state: State<'_, SharedAppState>,
) -> Result<MediaQueryResult, String> {
    state.db.query_media_items(&filter).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn ingest_media_items(
    items: Vec<MediaItem>,
    app: AppHandle,
    state: State<'_, SharedAppState>,
) -> Result<usize, String> {
    let count = state.db.upsert_media_items(&items).map_err(|e| e.to_string())?;
    if count > 0 {
        if let Ok(mut b) = state.browser.lock() {
            b.google_session_detected = true;
        }
        let _ = app.emit("media-updated", count);
    }
    Ok(count)
}

#[tauri::command]
pub fn scroll_older_photos(app: AppHandle) -> Result<(), String> {
    scroll_browser_for_older_photos(&app)
}

#[tauri::command]
pub fn seed_demo_library(state: State<'_, SharedAppState>) -> Result<usize, String> {
    let now = Utc::now().to_rfc3339();
    let samples = vec![
        MediaItem {
            id: "demo_01".into(),
            dedup_key: Some("dk_01".into()),
            filename: "IMG_20240815_101500.jpg".into(),
            media_kind: MediaKind::Photo,
            storage_tier: StorageTier::Original,
            taken_at: "2024-08-15T10:15:00".into(),
            width: Some(4032),
            height: Some(3024),
            size_bytes: Some(4_850_000),
            thumb_url: None,
            remote_url: None,
            phash: Some("AAAAAAAAAAA=".into()),
            face_tags: vec!["Aarav".into(), "Meera".into()],
            downloaded_path: None,
            indexed_at: now.clone(),
        },
        MediaItem {
            id: "demo_02".into(),
            dedup_key: Some("dk_02".into()),
            filename: "PXL_20240815_174210.jpg".into(),
            media_kind: MediaKind::Photo,
            storage_tier: StorageTier::FreeExempt,
            taken_at: "2024-08-15T17:42:10".into(),
            width: Some(4000),
            height: Some(3000),
            size_bytes: Some(2_100_000),
            thumb_url: None,
            remote_url: None,
            phash: Some("BBBBBBBBBBB=".into()),
            face_tags: vec!["Aarav".into()],
            downloaded_path: None,
            indexed_at: now.clone(),
        },
        MediaItem {
            id: "demo_03".into(),
            dedup_key: Some("dk_03".into()),
            filename: "VID_20240816_203000.mp4".into(),
            media_kind: MediaKind::Video,
            storage_tier: StorageTier::StorageSaver,
            taken_at: "2024-08-16T20:30:00".into(),
            width: Some(1920),
            height: Some(1080),
            size_bytes: Some(34_500_000),
            thumb_url: None,
            remote_url: None,
            phash: None,
            face_tags: vec!["Family".into()],
            downloaded_path: None,
            indexed_at: now.clone(),
        },
        MediaItem {
            id: "demo_04".into(),
            dedup_key: Some("dk_04".into()),
            filename: "IMG_20240902_091200.jpg".into(),
            media_kind: MediaKind::Photo,
            storage_tier: StorageTier::Original,
            taken_at: "2024-09-02T09:12:00".into(),
            width: Some(3024),
            height: Some(4032),
            size_bytes: Some(5_120_000),
            thumb_url: None,
            remote_url: None,
            phash: None,
            face_tags: vec!["Meera".into()],
            downloaded_path: None,
            indexed_at: now,
        },
    ];
    state.db.upsert_media_items(&samples).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn check_local_duplicates(
    paths: Vec<String>,
    max_distance: Option<u32>,
    state: State<'_, SharedAppState>,
) -> Result<Vec<DuplicateMatch>, String> {
    let path_bufs: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    find_local_duplicates(&state.db, path_bufs, max_distance.unwrap_or(6))
}

// --- Phase 3: Unlimited Bulk Download Queue ---

#[tauri::command]
pub fn start_bulk_download(
    media_ids: Vec<String>,
    output_dir: Option<String>,
    state: State<'_, SharedAppState>,
) -> Result<DownloadQueueSnapshot, String> {
    let items = state.db.get_items_by_ids(&media_ids).map_err(|e| e.to_string())?;
    if items.is_empty() {
        return Err("No matching media items found in local index.".to_string());
    }
    let root = output_dir.filter(|s| !s.trim().is_empty()).map(PathBuf::from);
    state
        .downloader
        .enqueue_items(Arc::clone(&state.db), items, root);
    Ok(state.downloader.snapshot())
}

#[tauri::command]
pub fn get_download_status(
    state: State<'_, SharedAppState>,
) -> Result<DownloadQueueSnapshot, String> {
    Ok(state.downloader.snapshot())
}

#[tauri::command]
pub fn set_download_paused(
    paused: bool,
    state: State<'_, SharedAppState>,
) -> Result<DownloadQueueSnapshot, String> {
    state.downloader.set_paused(paused);
    Ok(state.downloader.snapshot())
}

#[tauri::command]
pub fn cancel_downloads(
    state: State<'_, SharedAppState>,
) -> Result<DownloadQueueSnapshot, String> {
    state.downloader.cancel();
    Ok(state.downloader.snapshot())
}

// --- Phase 4: Local Axum Sync Server & QR Pairing ---

#[tauri::command]
pub async fn start_sync_server(
    state: State<'_, SharedAppState>,
) -> Result<SyncServerStatus, String> {
    state.sync_server.start(Arc::clone(&state.db)).await
}

#[tauri::command]
pub fn stop_sync_server(state: State<'_, SharedAppState>) -> Result<SyncServerStatus, String> {
    state.sync_server.stop();
    Ok(state.sync_server.status())
}

#[tauri::command]
pub fn get_sync_status(state: State<'_, SharedAppState>) -> Result<SyncServerStatus, String> {
    Ok(state.sync_server.status())
}

#[tauri::command]
pub fn set_sync_paused(
    paused: bool,
    state: State<'_, SharedAppState>,
) -> Result<SyncServerStatus, String> {
    state.sync_server.set_paused(paused);
    Ok(state.sync_server.status())
}

#[tauri::command]
pub async fn mobile_pair_and_pull(
    app: AppHandle,
    qr_json: String,
) -> Result<String, String> {
    let client = gphotos_android_companion::SyncClient::from_pairing_qr(&qr_json)?;
    client.health_check().await?;
    let base_dir = app
        .path()
        .app_local_data_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join("MobileSync");
    let (downloaded, skipped) = client.pull_from_desktop(&base_dir).await?;
    Ok(format!(
        "Synced to {}: {} downloaded, {} duplicates skipped.",
        base_dir.display(),
        downloaded,
        skipped
    ))
}

#[tauri::command]
pub async fn discover_desktops() -> Result<Vec<DiscoveredDesktop>, String> {
    tokio::task::spawn_blocking(|| {
        let daemon = mdns_sd::ServiceDaemon::new().map_err(|e| e.to_string())?;
        let receiver = daemon
            .browse("_miragephotos._tcp.local.")
            .map_err(|e| e.to_string())?;
        let mut found = Vec::new();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while std::time::Instant::now() < deadline {
            if let Ok(mdns_sd::ServiceEvent::ServiceResolved(info)) =
                receiver.recv_timeout(std::time::Duration::from_millis(250))
            {
                if let Some(ip) = info.get_addresses_v4().into_iter().next() {
                    found.push(DiscoveredDesktop {
                        device_name: info.get_hostname().trim_end_matches('.').to_string(),
                        ip: ip.to_string(),
                        port: info.get_port(),
                    });
                }
            }
        }
        let _ = daemon.shutdown();
        Ok(found)
    })
    .await
    .map_err(|e| e.to_string())?
}
