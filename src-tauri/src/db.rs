use chrono::Utc;
use gphotos_core::{
    AppMode, FolderTransferStats, MediaFilter, MediaItem, MediaKind, MediaQueryResult,
    StorageTier, ThemePreference, TierCounts, DISCLAIMER_VERSION,
};
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;
use std::sync::Mutex;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DbError {
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("Database lock poisoned")]
    Lock,
}

pub struct Database {
    conn: Mutex<Connection>,
}

impl Database {
    pub fn open(path: &Path) -> Result<Self, DbError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).ok();
        }
        let conn = Connection::open(path)?;
        let db = Self {
            conn: Mutex::new(conn),
        };
        db.migrate()?;
        Ok(db)
    }

    pub fn open_in_memory() -> Result<Self, DbError> {
        let conn = Connection::open_in_memory()?;
        let db = Self {
            conn: Mutex::new(conn),
        };
        db.migrate()?;
        Ok(db)
    }

    fn migrate(&self) -> Result<(), DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::Lock)?;
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA foreign_keys = ON;

            CREATE TABLE IF NOT EXISTS app_settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS media_items (
                id TEXT PRIMARY KEY,
                dedup_key TEXT,
                filename TEXT NOT NULL DEFAULT '',
                media_kind TEXT NOT NULL DEFAULT 'photo',
                storage_tier TEXT NOT NULL DEFAULT 'unknown',
                taken_at TEXT NOT NULL DEFAULT '',
                width INTEGER,
                height INTEGER,
                size_bytes INTEGER,
                thumb_url TEXT,
                remote_url TEXT,
                phash TEXT,
                face_tags TEXT NOT NULL DEFAULT '[]',
                downloaded_path TEXT,
                indexed_at TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_media_taken_at ON media_items(taken_at);
            CREATE INDEX IF NOT EXISTS idx_media_storage_tier ON media_items(storage_tier);
            CREATE INDEX IF NOT EXISTS idx_media_kind ON media_items(media_kind);

            CREATE TABLE IF NOT EXISTS transfer_logs (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                session_id TEXT NOT NULL,
                folder_date TEXT NOT NULL,
                total_items INTEGER NOT NULL DEFAULT 0,
                transferred_items INTEGER NOT NULL DEFAULT 0,
                skipped_duplicates INTEGER NOT NULL DEFAULT 0,
                status TEXT NOT NULL DEFAULT 'pending',
                created_at TEXT NOT NULL,
                UNIQUE(session_id, folder_date)
            );
            ",
        )?;

        // Safe additive migrations for older Phase 1 DB files
        let _ = conn.execute("ALTER TABLE media_items ADD COLUMN remote_url TEXT", []);
        let _ = conn.execute(
            "ALTER TABLE media_items ADD COLUMN face_tags TEXT NOT NULL DEFAULT '[]'",
            [],
        );

        Ok(())
    }

    fn get_setting(&self, key: &str) -> Result<Option<String>, DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::Lock)?;
        let val = conn
            .query_row(
                "SELECT value FROM app_settings WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()?;
        Ok(val)
    }

    fn set_setting(&self, key: &str, value: &str) -> Result<(), DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::Lock)?;
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "INSERT INTO app_settings (key, value, updated_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            params![key, value, now],
        )?;
        Ok(())
    }

    pub fn is_disclaimer_accepted(&self) -> Result<(bool, Option<String>), DbError> {
        let version = self.get_setting("disclaimer_version")?;
        let accepted_at = self.get_setting("disclaimer_accepted_at")?;
        let accepted = version.as_deref() == Some(DISCLAIMER_VERSION);
        Ok((accepted, accepted_at))
    }

    pub fn accept_disclaimer(&self) -> Result<String, DbError> {
        let now = Utc::now().to_rfc3339();
        self.set_setting("disclaimer_version", DISCLAIMER_VERSION)?;
        self.set_setting("disclaimer_accepted_at", &now)?;
        Ok(now)
    }

    pub fn get_theme(&self) -> Result<ThemePreference, DbError> {
        let raw = self.get_setting("theme")?;
        Ok(match raw.as_deref() {
            Some("light") => ThemePreference::Light,
            Some("dark") => ThemePreference::Dark,
            _ => ThemePreference::System,
        })
    }

    pub fn set_theme(&self, theme: &ThemePreference) -> Result<(), DbError> {
        let val = match theme {
            ThemePreference::System => "system",
            ThemePreference::Light => "light",
            ThemePreference::Dark => "dark",
        };
        self.set_setting("theme", val)
    }

    pub fn get_app_mode(&self) -> Result<AppMode, DbError> {
        let raw = self.get_setting("app_mode")?;
        Ok(match raw.as_deref() {
            Some("standalone") => AppMode::Standalone,
            Some("sync_with_pc") => AppMode::SyncWithPc,
            _ => AppMode::Unset,
        })
    }

    pub fn set_app_mode(&self, mode: &AppMode) -> Result<(), DbError> {
        let val = match mode {
            AppMode::Unset => "unset",
            AppMode::Standalone => "standalone",
            AppMode::SyncWithPc => "sync_with_pc",
        };
        self.set_setting("app_mode", val)
    }

    pub fn get_indexed_count(&self) -> Result<u64, DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::Lock)?;
        let count: i64 = conn.query_row("SELECT COUNT(*) FROM media_items", [], |row| row.get(0))?;
        Ok(count.max(0) as u64)
    }

    pub fn upsert_media_items(&self, items: &[MediaItem]) -> Result<usize, DbError> {
        let mut conn = self.conn.lock().map_err(|_| DbError::Lock)?;
        let tx = conn.transaction()?;
        let mut count = 0usize;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO media_items (
                    id, dedup_key, filename, media_kind, storage_tier, taken_at,
                    width, height, size_bytes, thumb_url, remote_url, phash,
                    face_tags, downloaded_path, indexed_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
                ON CONFLICT(id) DO UPDATE SET
                    dedup_key = COALESCE(excluded.dedup_key, media_items.dedup_key),
                    filename = CASE WHEN excluded.filename != '' THEN excluded.filename ELSE media_items.filename END,
                    media_kind = excluded.media_kind,
                    storage_tier = CASE WHEN excluded.storage_tier != 'unknown' THEN excluded.storage_tier ELSE media_items.storage_tier END,
                    taken_at = CASE WHEN excluded.taken_at != '' THEN excluded.taken_at ELSE media_items.taken_at END,
                    width = COALESCE(excluded.width, media_items.width),
                    height = COALESCE(excluded.height, media_items.height),
                    size_bytes = COALESCE(excluded.size_bytes, media_items.size_bytes),
                    thumb_url = COALESCE(excluded.thumb_url, media_items.thumb_url),
                    remote_url = COALESCE(excluded.remote_url, media_items.remote_url),
                    phash = COALESCE(excluded.phash, media_items.phash),
                    face_tags = CASE WHEN excluded.face_tags != '[]' THEN excluded.face_tags ELSE media_items.face_tags END,
                    downloaded_path = COALESCE(excluded.downloaded_path, media_items.downloaded_path),
                    indexed_at = excluded.indexed_at",
            )?;

            for item in items {
                let face_tags_json =
                    serde_json::to_string(&item.face_tags).unwrap_or_else(|_| "[]".to_string());
                stmt.execute(params![
                    item.id,
                    item.dedup_key,
                    item.filename,
                    item.media_kind.as_str(),
                    item.storage_tier.as_str(),
                    item.taken_at,
                    item.width.map(|v| v as i64),
                    item.height.map(|v| v as i64),
                    item.size_bytes.map(|v| v as i64),
                    item.thumb_url,
                    item.remote_url,
                    item.phash,
                    face_tags_json,
                    item.downloaded_path,
                    item.indexed_at,
                ])?;
                count += 1;
            }
        }
        tx.commit()?;
        Ok(count)
    }

    pub fn query_media_items(&self, filter: &MediaFilter) -> Result<MediaQueryResult, DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::Lock)?;

        let mut counts = TierCounts::default();
        let mut count_stmt = conn.prepare(
            "SELECT storage_tier, COUNT(*) FROM media_items GROUP BY storage_tier",
        )?;
        let count_rows = count_stmt.query_map([], |row| {
            let tier: String = row.get(0)?;
            let c: i64 = row.get(1)?;
            Ok((tier, c.max(0) as u64))
        })?;
        for row in count_rows {
            let (tier, c) = row?;
            counts.total += c;
            match tier.as_str() {
                "original" => counts.original += c,
                "storage_saver" => counts.storage_saver += c,
                "free_exempt" => counts.free_exempt += c,
                _ => counts.unknown += c,
            }
        }

        let mut sql = String::from(
            "SELECT id, dedup_key, filename, media_kind, storage_tier, taken_at,
                    width, height, size_bytes, thumb_url, remote_url, phash,
                    face_tags, downloaded_path, indexed_at
             FROM media_items WHERE 1=1",
        );
        let mut bind_vals: Vec<String> = Vec::new();

        if let Some(ref tier) = filter.storage_tier {
            bind_vals.push(tier.as_str().to_string());
            sql.push_str(&format!(" AND storage_tier = ?{}", bind_vals.len()));
        }
        if let Some(ref kind) = filter.media_kind {
            bind_vals.push(kind.as_str().to_string());
            sql.push_str(&format!(" AND media_kind = ?{}", bind_vals.len()));
        }
        if let Some(ref q) = filter.search_query {
            let trimmed = q.trim();
            if !trimmed.is_empty() {
                let pat = format!("%{trimmed}%");
                bind_vals.push(pat.clone());
                let idx1 = bind_vals.len();
                bind_vals.push(pat.clone());
                let idx2 = bind_vals.len();
                bind_vals.push(pat);
                let idx3 = bind_vals.len();
                sql.push_str(&format!(
                    " AND (filename LIKE ?{idx1} OR face_tags LIKE ?{idx2} OR taken_at LIKE ?{idx3})"
                ));
            }
        }
        if let Some(ref face) = filter.face_tag {
            let pat = format!("%{}%", face.trim());
            bind_vals.push(pat);
            sql.push_str(&format!(" AND face_tags LIKE ?{}", bind_vals.len()));
        }
        if let Some(ref df) = filter.date_from {
            bind_vals.push(df.clone());
            sql.push_str(&format!(" AND taken_at >= ?{}", bind_vals.len()));
        }
        if let Some(ref dt) = filter.date_to {
            bind_vals.push(dt.clone());
            sql.push_str(&format!(" AND taken_at <= ?{}", bind_vals.len()));
        }

        let limit = filter.limit.unwrap_or(500).min(2000);
        let offset = filter.offset.unwrap_or(0);
        sql.push_str(&format!(
            " ORDER BY taken_at DESC, id DESC LIMIT {limit} OFFSET {offset}"
        ));

        let mut stmt = conn.prepare(&sql)?;
        let params_refs: Vec<&dyn rusqlite::ToSql> =
            bind_vals.iter().map(|s| s as &dyn rusqlite::ToSql).collect();

        let rows = stmt.query_map(params_refs.as_slice(), |row| {
            let kind_str: String = row.get(3)?;
            let tier_str: String = row.get(4)?;
            let face_json: String = row.get(12)?;
            let face_tags: Vec<String> = serde_json::from_str(&face_json).unwrap_or_default();
            Ok(MediaItem {
                id: row.get(0)?,
                dedup_key: row.get(1)?,
                filename: row.get(2)?,
                media_kind: MediaKind::from_str_lossy(&kind_str),
                storage_tier: StorageTier::from_str_lossy(&tier_str),
                taken_at: row.get(5)?,
                width: row.get::<_, Option<i64>>(6)?.map(|v| v as u32),
                height: row.get::<_, Option<i64>>(7)?.map(|v| v as u32),
                size_bytes: row.get::<_, Option<i64>>(8)?.map(|v| v as u64),
                thumb_url: row.get(9)?,
                remote_url: row.get(10)?,
                phash: row.get(11)?,
                face_tags,
                downloaded_path: row.get(13)?,
                indexed_at: row.get(14)?,
            })
        })?;

        let mut items = Vec::new();
        for r in rows {
            items.push(r?);
        }

        Ok(MediaQueryResult { items, counts })
    }

    pub fn get_items_by_ids(&self, ids: &[String]) -> Result<Vec<MediaItem>, DbError> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let conn = self.conn.lock().map_err(|_| DbError::Lock)?;
        let placeholders: Vec<String> = (1..=ids.len()).map(|i| format!("?{i}")).collect();
        let sql = format!(
            "SELECT id, dedup_key, filename, media_kind, storage_tier, taken_at,
                    width, height, size_bytes, thumb_url, remote_url, phash,
                    face_tags, downloaded_path, indexed_at
             FROM media_items WHERE id IN ({})",
            placeholders.join(", ")
        );
        let mut stmt = conn.prepare(&sql)?;
        let params_refs: Vec<&dyn rusqlite::ToSql> =
            ids.iter().map(|s| s as &dyn rusqlite::ToSql).collect();
        let rows = stmt.query_map(params_refs.as_slice(), |row| {
            let kind_str: String = row.get(3)?;
            let tier_str: String = row.get(4)?;
            let face_json: String = row.get(12)?;
            let face_tags: Vec<String> = serde_json::from_str(&face_json).unwrap_or_default();
            Ok(MediaItem {
                id: row.get(0)?,
                dedup_key: row.get(1)?,
                filename: row.get(2)?,
                media_kind: MediaKind::from_str_lossy(&kind_str),
                storage_tier: StorageTier::from_str_lossy(&tier_str),
                taken_at: row.get(5)?,
                width: row.get::<_, Option<i64>>(6)?.map(|v| v as u32),
                height: row.get::<_, Option<i64>>(7)?.map(|v| v as u32),
                size_bytes: row.get::<_, Option<i64>>(8)?.map(|v| v as u64),
                thumb_url: row.get(9)?,
                remote_url: row.get(10)?,
                phash: row.get(11)?,
                face_tags,
                downloaded_path: row.get(13)?,
                indexed_at: row.get(14)?,
            })
        })?;
        let mut items = Vec::new();
        for r in rows {
            items.push(r?);
        }
        Ok(items)
    }

    pub fn mark_downloaded(&self, id: &str, path: &str) -> Result<(), DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::Lock)?;
        conn.execute(
            "UPDATE media_items SET downloaded_path = ?1 WHERE id = ?2",
            params![path, id],
        )?;
        Ok(())
    }

    pub fn get_all_phashes(&self) -> Result<Vec<(String, String, String, String)>, DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::Lock)?;
        let mut stmt = conn.prepare(
            "SELECT id, filename, taken_at, phash FROM media_items WHERE phash IS NOT NULL AND phash != ''",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
            ))
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn upsert_transfer_log(
        &self,
        session_id: &str,
        folder_date: &str,
        total_items: u64,
        transferred_items: u64,
        skipped_duplicates: u64,
        status: &str,
    ) -> Result<(), DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::Lock)?;
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "INSERT INTO transfer_logs (session_id, folder_date, total_items, transferred_items, skipped_duplicates, status, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(session_id, folder_date) DO UPDATE SET
                total_items = excluded.total_items,
                transferred_items = excluded.transferred_items,
                skipped_duplicates = excluded.skipped_duplicates,
                status = excluded.status",
            params![
                session_id,
                folder_date,
                total_items as i64,
                transferred_items as i64,
                skipped_duplicates as i64,
                status,
                now
            ],
        )?;
        Ok(())
    }

    pub fn get_transfer_logs(&self, session_id: &str) -> Result<Vec<FolderTransferStats>, DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::Lock)?;
        let mut stmt = conn.prepare(
            "SELECT folder_date, total_items, transferred_items, skipped_duplicates, status
             FROM transfer_logs WHERE session_id = ?1 ORDER BY folder_date DESC",
        )?;
        let rows = stmt.query_map(params![session_id], |row| {
            Ok(FolderTransferStats {
                folder_date: row.get(0)?,
                total_items: row.get::<_, i64>(1)?.max(0) as u64,
                transferred_items: row.get::<_, i64>(2)?.max(0) as u64,
                skipped_duplicates: row.get::<_, i64>(3)?.max(0) as u64,
                status: row.get(4)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disclaimer_gate_persists_acceptance() {
        let db = Database::open_in_memory().expect("in-memory db");
        let (accepted, ts) = db.is_disclaimer_accepted().unwrap();
        assert!(!accepted);
        assert!(ts.is_none());

        let accepted_at = db.accept_disclaimer().unwrap();
        let (accepted, ts) = db.is_disclaimer_accepted().unwrap();
        assert!(accepted);
        assert_eq!(ts.as_deref(), Some(accepted_at.as_str()));
    }

    #[test]
    fn theme_preference_roundtrip() {
        let db = Database::open_in_memory().expect("in-memory db");
        assert_eq!(db.get_theme().unwrap(), ThemePreference::System);
        db.set_theme(&ThemePreference::Dark).unwrap();
        assert_eq!(db.get_theme().unwrap(), ThemePreference::Dark);
    }

    #[test]
    fn media_upsert_and_tier_filtering() {
        let db = Database::open_in_memory().unwrap();
        let items = vec![
            MediaItem {
                id: "gp_1".into(),
                dedup_key: Some("k1".into()),
                filename: "IMG_001.jpg".into(),
                media_kind: MediaKind::Photo,
                storage_tier: StorageTier::Original,
                taken_at: "2024-08-15T10:30:00".into(),
                width: Some(4000),
                height: Some(3000),
                size_bytes: Some(4_200_000),
                thumb_url: None,
                remote_url: None,
                phash: Some("ff00ff00".into()),
                face_tags: vec!["Alice".into()],
                downloaded_path: None,
                indexed_at: Utc::now().to_rfc3339(),
            },
            MediaItem {
                id: "gp_2".into(),
                dedup_key: Some("k2".into()),
                filename: "VID_002.mp4".into(),
                media_kind: MediaKind::Video,
                storage_tier: StorageTier::FreeExempt,
                taken_at: "2024-08-16T18:00:00".into(),
                width: Some(1920),
                height: Some(1080),
                size_bytes: Some(25_000_000),
                thumb_url: None,
                remote_url: None,
                phash: None,
                face_tags: vec!["Bob".into()],
                downloaded_path: None,
                indexed_at: Utc::now().to_rfc3339(),
            },
        ];

        assert_eq!(db.upsert_media_items(&items).unwrap(), 2);

        let all = db.query_media_items(&MediaFilter::default()).unwrap();
        assert_eq!(all.counts.total, 2);
        assert_eq!(all.counts.original, 1);
        assert_eq!(all.counts.free_exempt, 1);

        let free_only = db
            .query_media_items(&MediaFilter {
                storage_tier: Some(StorageTier::FreeExempt),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(free_only.items.len(), 1);
        assert_eq!(free_only.items[0].id, "gp_2");
    }
}
