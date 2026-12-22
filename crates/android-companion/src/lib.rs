use gphotos_core::PairingPayload;
use reqwest::multipart;
use serde::Deserialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Deserialize)]
pub struct RemoteFolderFile {
    pub folder_date: String,
    pub filename: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct SyncClient {
    base_url: String,
    token: String,
    http: reqwest::Client,
}

impl SyncClient {
    pub fn from_pairing_qr(qr_json: &str) -> Result<Self, String> {
        let payload: PairingPayload =
            serde_json::from_str(qr_json).map_err(|e| format!("Invalid QR payload: {e}"))?;
        Ok(Self {
            base_url: format!("http://{}:{}", payload.ip, payload.port),
            token: payload.token,
            http: reqwest::Client::new(),
        })
    }

    pub async fn health_check(&self) -> Result<(), String> {
        let url = format!("{}/api/health", self.base_url);
        let resp = self
            .http
            .get(&url)
            .bearer_auth(&self.token)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Err(format!("Desktop returned HTTP {}", resp.status()));
        }
        Ok(())
    }

    pub async fn list_remote_files(&self) -> Result<Vec<RemoteFolderFile>, String> {
        let url = format!("{}/api/folders", self.base_url);
        let resp = self
            .http
            .get(&url)
            .bearer_auth(&self.token)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Err(format!("Failed to list folders: HTTP {}", resp.status()));
        }
        resp.json::<Vec<RemoteFolderFile>>()
            .await
            .map_err(|e| e.to_string())
    }

    /// Pulls all missing files from Desktop -> Phone into `local_root/YYYY/YYYY-MM/YYYY-MM-DD/`.
    /// Returns `(downloaded_count, skipped_count)`.
    pub async fn pull_from_desktop(&self, local_root: &Path) -> Result<(usize, usize), String> {
        let files = self.list_remote_files().await?;
        let mut downloaded = 0usize;
        let mut skipped = 0usize;

        for entry in files {
            let year = entry.folder_date.get(0..4).unwrap_or("Unknown");
            let month = entry.folder_date.get(0..7).unwrap_or("Unknown-00");
            let dest_dir = local_root.join(year).join(month).join(&entry.folder_date);
            tokio::fs::create_dir_all(&dest_dir)
                .await
                .map_err(|e| e.to_string())?;
            let dest_file = dest_dir.join(&entry.filename);

            if dest_file.exists() {
                skipped += 1;
                continue;
            }

            let url = format!(
                "{}/api/files/{}/{}",
                self.base_url, entry.folder_date, entry.filename
            );
            let resp = self
                .http
                .get(&url)
                .bearer_auth(&self.token)
                .send()
                .await
                .map_err(|e| e.to_string())?;
            if resp.status().is_success() {
                let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
                tokio::fs::write(&dest_file, &bytes)
                    .await
                    .map_err(|e| e.to_string())?;
                downloaded += 1;
            }
        }

        Ok((downloaded, skipped))
    }

    /// Pushes a local phone file to Desktop under `folder_date` (`YYYY-MM-DD`).
    pub async fn push_file_to_desktop(
        &self,
        folder_date: &str,
        file_path: &Path,
    ) -> Result<(), String> {
        let filename = file_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("photo.jpg")
            .to_string();
        let bytes = tokio::fs::read(file_path)
            .await
            .map_err(|e| format!("Failed to read {}: {e}", file_path.display()))?;

        let part = multipart::Part::bytes(bytes).file_name(filename);
        let form = multipart::Form::new().part("file", part);
        let url = format!("{}/api/upload/{}", self.base_url, folder_date);

        let resp = self
            .http
            .post(&url)
            .bearer_auth(&self.token)
            .multipart(form)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Err(format!("Upload failed: HTTP {}", resp.status()));
        }
        Ok(())
    }
}

pub fn default_mobile_sync_dir() -> PathBuf {
    PathBuf::from("DCIM/MiragePhotos")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pairing_qr_payload() {
        let qr = r#"{"ip":"192.168.1.50","port":51234,"token":"tok123","device_name":"Desktop"}"#;
        let client = SyncClient::from_pairing_qr(qr).unwrap();
        assert_eq!(client.base_url, "http://192.168.1.50:51234");
        assert_eq!(client.token, "tok123");
    }
}
