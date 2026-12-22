use serde::{Deserialize, Serialize};

pub const DISCLAIMER_TEXT: &str = "This tool is created solely for personal organization of my own photos and videos. It is not an official Google product, is not affiliated with Google, and is not recommended for general or commercial use. Automating or accessing Google Photos through non-official workflows carries account risk. You use this software entirely at your own risk; the developer is not responsible for any account restrictions, data loss, or other issues you may encounter.";

pub const DISCLAIMER_VERSION: &str = "1.0.0";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum StorageTier {
    Original,
    StorageSaver,
    FreeExempt,
    Unknown,
}

impl StorageTier {
    pub fn as_str(&self) -> &'static str {
        match self {
            StorageTier::Original => "original",
            StorageTier::StorageSaver => "storage_saver",
            StorageTier::FreeExempt => "free_exempt",
            StorageTier::Unknown => "unknown",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s {
            "original" => StorageTier::Original,
            "storage_saver" => StorageTier::StorageSaver,
            "free_exempt" => StorageTier::FreeExempt,
            _ => StorageTier::Unknown,
        }
    }

    /// Parses Google Photos info-panel storage description text.
    pub fn from_info_panel_text(text: &str) -> Self {
        let lower = text.to_lowercase();
        if lower.contains("doesn't take up space") || lower.contains("does not take up space") {
            StorageTier::FreeExempt
        } else if lower.contains("storage saver") || lower.contains("high quality") {
            StorageTier::StorageSaver
        } else if lower.contains("original quality") || lower.contains("original") {
            StorageTier::Original
        } else {
            StorageTier::Unknown
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    Photo,
    Video,
    LivePhoto,
}

impl MediaKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            MediaKind::Photo => "photo",
            MediaKind::Video => "video",
            MediaKind::LivePhoto => "live_photo",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s {
            "video" => MediaKind::Video,
            "live_photo" => MediaKind::LivePhoto,
            _ => MediaKind::Photo,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ThemePreference {
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AppMode {
    Unset,
    Standalone,
    SyncWithPc,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppStateSnapshot {
    pub disclaimer_accepted: bool,
    pub disclaimer_accepted_at: Option<String>,
    pub app_mode: AppMode,
    pub is_mobile: bool,
    pub theme: ThemePreference,
    pub webview_open: bool,
    pub google_session_detected: bool,
    pub google_account_hint: Option<String>,
    pub profile_dir: String,
    pub indexed_count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredDesktop {
    pub device_name: String,
    pub ip: String,
    pub port: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrowserBridgeEvent {
    pub event_type: String,
    pub url: String,
    pub logged_in: bool,
    pub account_hint: Option<String>,
    pub item_count_visible: Option<u64>,
    pub rate_limited: bool,
}

// --- Phase 2: Indexing, Timeline & Duplicate Detection ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaItem {
    pub id: String,
    pub dedup_key: Option<String>,
    pub filename: String,
    pub media_kind: MediaKind,
    pub storage_tier: StorageTier,
    pub taken_at: String, // ISO-8601 or YYYY-MM-DDTHH:MM:SS
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub size_bytes: Option<u64>,
    pub thumb_url: Option<String>,
    pub remote_url: Option<String>,
    pub phash: Option<String>,
    pub face_tags: Vec<String>,
    pub downloaded_path: Option<String>,
    pub indexed_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MediaFilter {
    pub search_query: Option<String>,
    pub storage_tier: Option<StorageTier>,
    pub media_kind: Option<MediaKind>,
    pub face_tag: Option<String>,
    pub date_from: Option<String>,
    pub date_to: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TierCounts {
    pub total: u64,
    pub original: u64,
    pub storage_saver: u64,
    pub free_exempt: u64,
    pub unknown: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaQueryResult {
    pub items: Vec<MediaItem>,
    pub counts: TierCounts,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DuplicateMatch {
    pub local_path: String,
    pub matched_item_id: String,
    pub matched_filename: String,
    pub hamming_distance: u32,
    pub taken_at: String,
}

// --- Phase 3: Bulk Downloader & EXIF Repair ---

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DownloadJobStatus {
    Queued,
    Downloading,
    RepairingExif,
    Completed,
    Paused,
    Failed(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadItemProgress {
    pub media_id: String,
    pub filename: String,
    pub taken_at: String,
    pub destination_path: String,
    pub status: DownloadJobStatus,
    pub bytes_downloaded: u64,
    pub total_bytes: Option<u64>,
    pub exif_repaired: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DownloadQueueSnapshot {
    pub total: usize,
    pub completed: usize,
    pub failed: usize,
    pub paused: bool,
    pub active_streams: usize,
    pub rate_limited: bool,
    pub output_dir: String,
    pub items: Vec<DownloadItemProgress>,
}

// --- Phase 4: Desktop <-> Android Sync & QR Pairing ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairingPayload {
    pub ip: String,
    pub port: u16,
    pub token: String,
    pub device_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FolderTransferStats {
    pub folder_date: String,
    pub total_items: u64,
    pub transferred_items: u64,
    pub skipped_duplicates: u64,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncServerStatus {
    pub running: bool,
    pub ip: Option<String>,
    pub port: Option<u16>,
    pub token: Option<String>,
    pub qr_svg: Option<String>,
    pub total_transferred: u64,
    pub total_skipped_duplicates: u64,
    pub speed_bytes_per_sec: u64,
    pub paused: bool,
    pub folders: Vec<FolderTransferStats>,
}
