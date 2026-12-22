use crate::db::Database;
use crate::downloader::default_download_root;
use axum::body::Body;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Multipart, Path as AxumPath, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use gphotos_core::{FolderTransferStats, PairingPayload, SyncServerStatus};
use mdns_sd::{ServiceDaemon, ServiceInfo};
use qrcode::render::svg;
use qrcode::QrCode;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tokio::net::TcpListener;
use tokio::sync::oneshot;
use tower_http::cors::CorsLayer;
use uuid::Uuid;

#[derive(Clone)]
struct ServerRuntimeState {
    token: String,
    session_id: String,
    root_dir: PathBuf,
    db: Arc<Database>,
    status: Arc<Mutex<SyncServerStatus>>,
}

#[derive(Deserialize)]
struct AuthQuery {
    token: Option<String>,
}

#[derive(Serialize)]
struct FolderFileEntry {
    folder_date: String,
    filename: String,
    size_bytes: u64,
}

#[derive(Serialize)]
struct UploadResult {
    filename: String,
    skipped_duplicate: bool,
    saved_path: String,
}

pub struct SyncServerManager {
    status: Arc<Mutex<SyncServerStatus>>,
    shutdown_tx: Mutex<Option<oneshot::Sender<()>>>,
    mdns_daemon: Mutex<Option<ServiceDaemon>>,
}

impl SyncServerManager {
    pub fn new() -> Self {
        Self {
            status: Arc::new(Mutex::new(SyncServerStatus {
                running: false,
                ip: None,
                port: None,
                token: None,
                qr_svg: None,
                total_transferred: 0,
                total_skipped_duplicates: 0,
                speed_bytes_per_sec: 0,
                paused: false,
                folders: Vec::new(),
            })),
            shutdown_tx: Mutex::new(None),
            mdns_daemon: Mutex::new(None),
        }
    }

    pub fn status(&self) -> SyncServerStatus {
        self.status
            .lock()
            .map(|s| s.clone())
            .unwrap_or(SyncServerStatus {
                running: false,
                ip: None,
                port: None,
                token: None,
                qr_svg: None,
                total_transferred: 0,
                total_skipped_duplicates: 0,
                speed_bytes_per_sec: 0,
                paused: false,
                folders: Vec::new(),
            })
    }

    pub fn set_paused(&self, paused: bool) {
        if let Ok(mut s) = self.status.lock() {
            s.paused = paused;
        }
    }

    pub fn stop(&self) {
        if let Ok(mut tx_guard) = self.shutdown_tx.lock() {
            if let Some(tx) = tx_guard.take() {
                let _ = tx.send(());
            }
        }
        if let Ok(mut mdns) = self.mdns_daemon.lock() {
            if let Some(daemon) = mdns.take() {
                let _ = daemon.shutdown();
            }
        }
        if let Ok(mut s) = self.status.lock() {
            s.running = false;
            s.qr_svg = None;
            s.token = None;
            s.port = None;
        }
    }

    pub async fn start(&self, db: Arc<Database>) -> Result<SyncServerStatus, String> {
        self.stop();

        let listener = TcpListener::bind("0.0.0.0:0")
            .await
            .map_err(|e| format!("Failed to bind axum sync server: {e}"))?;
        let port = listener
            .local_addr()
            .map_err(|e| e.to_string())?
            .port();

        let ip = local_ip_address::local_ip()
            .map(|addr| addr.to_string())
            .unwrap_or_else(|_| "127.0.0.1".to_string());

        let token = Uuid::new_v4().simple().to_string();
        let session_id = Uuid::new_v4().simple().to_string();
        let device_name = std::env::var("HOSTNAME")
            .or_else(|_| std::env::var("COMPUTERNAME"))
            .unwrap_or_else(|_| "MiragePhotos-Desktop".to_string());

        let payload = PairingPayload {
            ip: ip.clone(),
            port,
            token: token.clone(),
            device_name: device_name.clone(),
        };
        let payload_json = serde_json::to_string(&payload).map_err(|e| e.to_string())?;
        let qr = QrCode::new(payload_json.as_bytes()).map_err(|e| e.to_string())?;
        let qr_svg = qr
            .render::<svg::Color>()
            .min_dimensions(220, 220)
            .dark_color(svg::Color("#1f1f1f"))
            .light_color(svg::Color("#ffffff"))
            .build();

        // Advertise via mDNS (_miragephotos._tcp.local.)
        if let Ok(daemon) = ServiceDaemon::new() {
            let service_type = "_miragephotos._tcp.local.";
            let instance = format!("MiragePhotos-{port}");
            let host_name = format!("{device_name}.local.");
            if let Ok(info) = ServiceInfo::new(
                service_type,
                &instance,
                &host_name,
                &ip,
                port,
                None,
            ) {
                let _ = daemon.register(info);
            }
            if let Ok(mut mdns) = self.mdns_daemon.lock() {
                *mdns = Some(daemon);
            }
        }

        let root_dir = default_download_root();
        std::fs::create_dir_all(&root_dir).ok();

        if let Ok(mut s) = self.status.lock() {
            s.running = true;
            s.ip = Some(ip);
            s.port = Some(port);
            s.token = Some(token.clone());
            s.qr_svg = Some(qr_svg);
            s.total_transferred = 0;
            s.total_skipped_duplicates = 0;
            s.speed_bytes_per_sec = 0;
            s.paused = false;
            s.folders = scan_local_folders(&root_dir);
        }

        let runtime_state = ServerRuntimeState {
            token,
            session_id,
            root_dir,
            db,
            status: Arc::clone(&self.status),
        };

        let app = Router::new()
            .route("/api/health", get(health_handler))
            .route("/api/folders", get(list_folders_handler))
            .route("/api/files/{date}/{filename}", get(download_file_handler))
            .route("/api/upload/{date}", post(upload_file_handler))
            .route("/ws", get(ws_handler))
            .layer(CorsLayer::permissive())
            .with_state(runtime_state);

        let (tx, rx) = oneshot::channel::<()>();
        if let Ok(mut tx_guard) = self.shutdown_tx.lock() {
            *tx_guard = Some(tx);
        }

        tokio::spawn(async move {
            let _ = axum::serve(listener, app)
                .with_graceful_shutdown(async move {
                    let _ = rx.await;
                })
                .await;
        });

        Ok(self.status())
    }
}

fn check_auth(expected: &str, headers: &HeaderMap, query: &AuthQuery) -> bool {
    if let Some(ref t) = query.token {
        if t == expected {
            return true;
        }
    }
    if let Some(auth) = headers.get("authorization").and_then(|v| v.to_str().ok()) {
        if let Some(bearer) = auth.strip_prefix("Bearer ") {
            return bearer.trim() == expected;
        }
    }
    false
}

async fn health_handler(
    State(state): State<ServerRuntimeState>,
    headers: HeaderMap,
    Query(query): Query<AuthQuery>,
) -> impl IntoResponse {
    if !check_auth(&state.token, &headers, &query) {
        return (StatusCode::UNAUTHORIZED, "Invalid pairing token").into_response();
    }
    Json(serde_json::json!({ "status": "ok", "service": "MiragePhotos" })).into_response()
}

async fn list_folders_handler(
    State(state): State<ServerRuntimeState>,
    headers: HeaderMap,
    Query(query): Query<AuthQuery>,
) -> impl IntoResponse {
    if !check_auth(&state.token, &headers, &query) {
        return (StatusCode::UNAUTHORIZED, "Invalid pairing token").into_response();
    }
    let entries = scan_local_files(&state.root_dir);
    Json(entries).into_response()
}

async fn download_file_handler(
    State(state): State<ServerRuntimeState>,
    AxumPath((date, filename)): AxumPath<(String, String)>,
    headers: HeaderMap,
    Query(query): Query<AuthQuery>,
) -> Response {
    if !check_auth(&state.token, &headers, &query) {
        return (StatusCode::UNAUTHORIZED, "Invalid pairing token").into_response();
    }
    if date.contains("..") || filename.contains("..") {
        return (StatusCode::BAD_REQUEST, "Invalid path").into_response();
    }

    let path = find_date_file(&state.root_dir, &date, &filename);
    let Some(file_path) = path else {
        return (StatusCode::NOT_FOUND, "File not found").into_response();
    };

    let Ok(bytes) = tokio::fs::read(&file_path).await else {
        return (StatusCode::INTERNAL_SERVER_ERROR, "Failed to read file").into_response();
    };
    let len = bytes.len() as u64;

    if let Ok(mut s) = state.status.lock() {
        s.total_transferred += 1;
        s.speed_bytes_per_sec = len;
        if let Some(f) = s.folders.iter_mut().find(|f| f.folder_date == date) {
            f.transferred_items += 1;
            if f.transferred_items >= f.total_items {
                f.status = "completed".to_string();
            } else {
                f.status = "transferring".to_string();
            }
            let _ = state.db.upsert_transfer_log(
                &state.session_id,
                &f.folder_date,
                f.total_items,
                f.transferred_items,
                f.skipped_duplicates,
                &f.status,
            );
        }
    }

    Response::builder()
        .status(StatusCode::OK)
        .header("content-type", "application/octet-stream")
        .body(Body::from(bytes))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

async fn upload_file_handler(
    State(state): State<ServerRuntimeState>,
    AxumPath(date): AxumPath<String>,
    headers: HeaderMap,
    Query(query): Query<AuthQuery>,
    mut multipart: Multipart,
) -> impl IntoResponse {
    if !check_auth(&state.token, &headers, &query) {
        return (StatusCode::UNAUTHORIZED, "Invalid pairing token").into_response();
    }
    if date.contains("..") {
        return (StatusCode::BAD_REQUEST, "Invalid date folder").into_response();
    }

    let year = date.get(0..4).unwrap_or("Unknown");
    let month = date.get(0..7).unwrap_or("Unknown-00");
    let dest_dir = state.root_dir.join(year).join(month).join(&date);
    tokio::fs::create_dir_all(&dest_dir).await.ok();

    let mut results = Vec::new();
    while let Ok(Some(field)) = multipart.next_field().await {
        let fname = field
            .file_name()
            .map(|s| s.to_string())
            .unwrap_or_else(|| format!("upload_{}.bin", Uuid::new_v4().simple()));
        let safe_name = fname.replace(['/', '\\', ':'], "_");
        let dest_path = dest_dir.join(&safe_name);

        if dest_path.exists() {
            if let Ok(mut s) = state.status.lock() {
                s.total_skipped_duplicates += 1;
            }
            results.push(UploadResult {
                filename: safe_name,
                skipped_duplicate: true,
                saved_path: dest_path.display().to_string(),
            });
            continue;
        }

        if let Ok(bytes) = field.bytes().await {
            if tokio::fs::write(&dest_path, &bytes).await.is_ok() {
                if let Ok(mut s) = state.status.lock() {
                    s.total_transferred += 1;
                    s.speed_bytes_per_sec = bytes.len() as u64;
                }
                results.push(UploadResult {
                    filename: safe_name,
                    skipped_duplicate: false,
                    saved_path: dest_path.display().to_string(),
                });
            }
        }
    }

    Json(results).into_response()
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<ServerRuntimeState>,
    headers: HeaderMap,
    Query(query): Query<AuthQuery>,
) -> Response {
    if !check_auth(&state.token, &headers, &query) {
        return (StatusCode::UNAUTHORIZED, "Invalid pairing token").into_response();
    }
    ws.on_upgrade(move |socket| handle_ws(socket, state))
}

async fn handle_ws(mut socket: WebSocket, state: ServerRuntimeState) {
    loop {
        let snapshot = state.status.lock().map(|s| s.clone()).ok();
        if let Some(s) = snapshot {
            if let Ok(json) = serde_json::to_string(&s) {
                if socket.send(Message::Text(json)).await.is_err() {
                    break;
                }
            }
        }
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    }
}

fn scan_local_folders(root: &PathBuf) -> Vec<FolderTransferStats> {
    let files = scan_local_files(root);
    let mut map: HashMap<String, u64> = HashMap::new();
    for f in files {
        *map.entry(f.folder_date).or_insert(0) += 1;
    }
    let mut out: Vec<FolderTransferStats> = map
        .into_iter()
        .map(|(folder_date, total_items)| FolderTransferStats {
            folder_date,
            total_items,
            transferred_items: 0,
            skipped_duplicates: 0,
            status: "ready".to_string(),
        })
        .collect();
    out.sort_by(|a, b| b.folder_date.cmp(&a.folder_date));
    out
}

fn scan_local_files(root: &PathBuf) -> Vec<FolderFileEntry> {
    let mut entries = Vec::new();
    let Ok(years) = std::fs::read_dir(root) else {
        return entries;
    };
    for y in years.flatten() {
        let Ok(months) = std::fs::read_dir(y.path()) else {
            continue;
        };
        for m in months.flatten() {
            let Ok(days) = std::fs::read_dir(m.path()) else {
                continue;
            };
            for d in days.flatten() {
                let date_name = d.file_name().to_string_lossy().to_string();
                let Ok(files) = std::fs::read_dir(d.path()) else {
                    continue;
                };
                for f in files.flatten() {
                    if let Ok(meta) = f.metadata() {
                        if meta.is_file() {
                            entries.push(FolderFileEntry {
                                folder_date: date_name.clone(),
                                filename: f.file_name().to_string_lossy().to_string(),
                                size_bytes: meta.len(),
                            });
                        }
                    }
                }
            }
        }
    }
    entries
}

fn find_date_file(root: &PathBuf, date: &str, filename: &str) -> Option<PathBuf> {
    let year = date.get(0..4)?;
    let month = date.get(0..7)?;
    let p = root.join(year).join(month).join(date).join(filename);
    if p.is_file() {
        Some(p)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_valid_qr_svg_for_pairing_payload() {
        let payload = PairingPayload {
            ip: "192.168.1.42".to_string(),
            port: 49152,
            token: "abc123token".to_string(),
            device_name: "TestDesktop".to_string(),
        };
        let json = serde_json::to_string(&payload).unwrap();
        let qr = QrCode::new(json.as_bytes()).unwrap();
        let svg_str = qr.render::<svg::Color>().build();
        assert!(svg_str.contains("<svg"));
    }
}
