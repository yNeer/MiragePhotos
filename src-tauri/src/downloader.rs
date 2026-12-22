use crate::browser::{HumanPacer, MAX_CONCURRENT_DOWNLOADS};
use crate::db::Database;
use crate::exif::{parse_taken_at, repair_media_metadata};
use futures_util::StreamExt;
use gphotos_core::{DownloadItemProgress, DownloadJobStatus, DownloadQueueSnapshot, MediaItem};
use reqwest::StatusCode;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tokio::io::AsyncWriteExt;
use tokio::sync::Semaphore;

pub fn default_download_root() -> PathBuf {
    dirs::download_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("GooglePhotos")
}

/// Computes `Downloads/GooglePhotos/YYYY/YYYY-MM/YYYY-MM-DD/<filename>`
pub fn target_hierarchy_path(root: &Path, taken_at: &str, filename: &str) -> PathBuf {
    let (year, month, day) = if let Some(dt) = parse_taken_at(taken_at) {
        (
            dt.format("%Y").to_string(),
            dt.format("%Y-%m").to_string(),
            dt.format("%Y-%m-%d").to_string(),
        )
    } else {
        (
            "Unknown".to_string(),
            "Unknown-00".to_string(),
            "Unknown-00-00".to_string(),
        )
    };

    let safe_name: String = filename
        .chars()
        .map(|c| if c == '/' || c == '\\' || c == ':' { '_' } else { c })
        .collect();

    root.join(year).join(month).join(day).join(safe_name)
}

pub struct DownloadManager {
    state: Arc<Mutex<DownloadQueueSnapshot>>,
    paused: Arc<AtomicBool>,
    cancelled: Arc<AtomicBool>,
}

impl DownloadManager {
    pub fn new() -> Self {
        let root = default_download_root();
        Self {
            state: Arc::new(Mutex::new(DownloadQueueSnapshot {
                output_dir: root.display().to_string(),
                ..Default::default()
            })),
            paused: Arc::new(AtomicBool::new(false)),
            cancelled: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn snapshot(&self) -> DownloadQueueSnapshot {
        self.state
            .lock()
            .map(|s| s.clone())
            .unwrap_or_default()
    }

    pub fn set_paused(&self, pause: bool) {
        self.paused.store(pause, Ordering::SeqCst);
        if let Ok(mut s) = self.state.lock() {
            s.paused = pause;
        }
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        self.paused.store(false, Ordering::SeqCst);
    }

    pub fn enqueue_items(
        &self,
        db: Arc<Database>,
        items: Vec<MediaItem>,
        output_root: Option<PathBuf>,
    ) {
        let root = output_root.unwrap_or_else(default_download_root);
        self.cancelled.store(false, Ordering::SeqCst);
        self.paused.store(false, Ordering::SeqCst);

        let progress_items: Vec<DownloadItemProgress> = items
            .iter()
            .map(|m| {
                let dest = target_hierarchy_path(&root, &m.taken_at, &m.filename);
                DownloadItemProgress {
                    media_id: m.id.clone(),
                    filename: m.filename.clone(),
                    taken_at: m.taken_at.clone(),
                    destination_path: dest.display().to_string(),
                    status: DownloadJobStatus::Queued,
                    bytes_downloaded: 0,
                    total_bytes: m.size_bytes,
                    exif_repaired: false,
                }
            })
            .collect();

        if let Ok(mut s) = self.state.lock() {
            s.total = progress_items.len();
            s.completed = 0;
            s.failed = 0;
            s.paused = false;
            s.rate_limited = false;
            s.output_dir = root.display().to_string();
            s.items = progress_items;
        }

        let state = Arc::clone(&self.state);
        let paused = Arc::clone(&self.paused);
        let cancelled = Arc::clone(&self.cancelled);

        tokio::spawn(async move {
            let semaphore = Arc::new(Semaphore::new(MAX_CONCURRENT_DOWNLOADS));
            let client = reqwest::Client::builder()
                .build()
                .unwrap_or_else(|_| reqwest::Client::new());
            let pacer = Arc::new(tokio::sync::Mutex::new(HumanPacer::default()));

            let mut handles = Vec::new();
            for (idx, item) in items.into_iter().enumerate() {
                if cancelled.load(Ordering::SeqCst) {
                    break;
                }

                let sem = Arc::clone(&semaphore);
                let state = Arc::clone(&state);
                let paused = Arc::clone(&paused);
                let cancelled = Arc::clone(&cancelled);
                let client = client.clone();
                let db = Arc::clone(&db);
                let pacer = Arc::clone(&pacer);
                let root = root.clone();

                handles.push(tokio::spawn(async move {
                    let _permit = match sem.acquire().await {
                        Ok(p) => p,
                        Err(_) => return,
                    };

                    while paused.load(Ordering::SeqCst) {
                        if cancelled.load(Ordering::SeqCst) {
                            return;
                        }
                        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
                    }
                    if cancelled.load(Ordering::SeqCst) {
                        return;
                    }

                    // Human-like jittered delay between items
                    let delay = { pacer.lock().await.next_jitter_delay() };
                    tokio::time::sleep(delay).await;

                    if let Ok(mut s) = state.lock() {
                        s.active_streams += 1;
                        if let Some(entry) = s.items.get_mut(idx) {
                            entry.status = DownloadJobStatus::Downloading;
                        }
                    }

                    let dest = target_hierarchy_path(&root, &item.taken_at, &item.filename);
                    let res = download_single_item(&client, &item, &dest, &state, idx, &pacer).await;

                    match res {
                        Ok(repaired) => {
                            let _ = db.mark_downloaded(&item.id, &dest.display().to_string());
                            if let Ok(mut s) = state.lock() {
                                s.active_streams = s.active_streams.saturating_sub(1);
                                s.completed += 1;
                                if let Some(entry) = s.items.get_mut(idx) {
                                    entry.status = DownloadJobStatus::Completed;
                                    entry.exif_repaired = repaired;
                                }
                            }
                        }
                        Err(err) => {
                            if let Ok(mut s) = state.lock() {
                                s.active_streams = s.active_streams.saturating_sub(1);
                                s.failed += 1;
                                if let Some(entry) = s.items.get_mut(idx) {
                                    entry.status = DownloadJobStatus::Failed(err);
                                }
                            }
                        }
                    }
                }));
            }

            for h in handles {
                let _ = h.await;
            }
        });
    }
}

async fn download_single_item(
    client: &reqwest::Client,
    item: &MediaItem,
    dest: &Path,
    state: &Arc<Mutex<DownloadQueueSnapshot>>,
    idx: usize,
    pacer: &Arc<tokio::sync::Mutex<HumanPacer>>,
) -> Result<bool, String> {
    let url = item
        .remote_url
        .as_deref()
        .or(item.thumb_url.as_deref())
        .ok_or_else(|| "No download URL available for item".to_string())?;

    if let Some(parent) = dest.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|e| format!("Failed to create directory: {e}"))?;
    }

    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("HTTP request failed: {e}"))?;

    if resp.status() == StatusCode::TOO_MANY_REQUESTS {
        pacer.lock().await.record_rate_limit();
        if let Ok(mut s) = state.lock() {
            s.rate_limited = true;
        }
        return Err("HTTP 429 rate-limited; backing off".to_string());
    }

    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }

    pacer.lock().await.reset_backoff();
    let total = resp.content_length();
    if let Ok(mut s) = state.lock() {
        if let Some(entry) = s.items.get_mut(idx) {
            entry.total_bytes = total;
        }
    }

    let mut file = tokio::fs::File::create(dest)
        .await
        .map_err(|e| format!("Failed to create file: {e}"))?;

    let mut stream = resp.bytes_stream();
    let mut downloaded = 0u64;
    while let Some(chunk) = stream.next().await {
        let bytes = chunk.map_err(|e| format!("Stream error: {e}"))?;
        file.write_all(&bytes)
            .await
            .map_err(|e| format!("Disk write error: {e}"))?;
        downloaded += bytes.len() as u64;
        if let Ok(mut s) = state.lock() {
            if let Some(entry) = s.items.get_mut(idx) {
                entry.bytes_downloaded = downloaded;
            }
        }
    }
    file.flush().await.ok();

    if let Ok(mut s) = state.lock() {
        if let Some(entry) = s.items.get_mut(idx) {
            entry.status = DownloadJobStatus::RepairingExif;
        }
    }

    let dest_clone = dest.to_path_buf();
    let taken_at = item.taken_at.clone();
    let repaired = tokio::task::spawn_blocking(move || {
        repair_media_metadata(&dest_clone, &taken_at).unwrap_or(false)
    })
    .await
    .unwrap_or(false);

    Ok(repaired)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_year_month_day_hierarchy() {
        let root = PathBuf::from("/tmp/GooglePhotos");
        let p = target_hierarchy_path(&root, "2024-08-15T10:30:00", "IMG_1234.jpg");
        assert_eq!(
            p,
            PathBuf::from("/tmp/GooglePhotos/2024/2024-08/2024-08-15/IMG_1234.jpg")
        );
    }
}
