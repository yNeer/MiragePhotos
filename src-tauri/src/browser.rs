use gphotos_core::BrowserBridgeEvent;
use rand::Rng;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use tauri::webview::PageLoadEvent;

pub const GOOGLE_PHOTOS_WINDOW_LABEL: &str = "gphotos-browser";
/// Uses Google's official Photos ServiceLogin URL so mobile & desktop go straight
/// to Sign-In instead of the "Download the Google Photos app" promo page.
pub const GOOGLE_PHOTOS_URL: &str =
    "https://accounts.google.com/ServiceLogin?service=lh2&continue=https%3A%2F%2Fphotos.google.com%2F";
pub const MAX_CONCURRENT_DOWNLOADS: usize = 3;

/// Lightweight passive bridge script injected into the isolated Google Photos WebView.
/// Does NOT spoof User-Agent or headers; observes DOM photo cards, syncs them to SQLite,
/// and provides a mobile back button when navigated in-place on Android.
pub const BRIDGE_JS: &str = r#"
(function() {
  if (window.__miragePhotosBridgeInstalled) return;
  window.__miragePhotosBridgeInstalled = true;

  window.__miragePhotosState = {
    rateLimited: false,
    sentIds: new Set(),
    lastChecked: Date.now()
  };

  // Passively detect HTTP 429 from fetch responses
  const origFetch = window.fetch;
  if (typeof origFetch === 'function') {
    window.fetch = async function(...args) {
      const resp = await origFetch.apply(this, args);
      if (resp && resp.status === 429) {
        window.__miragePhotosState.rateLimited = true;
      }
      return resp;
    };
  }

  function parseAriaDate(label) {
    if (!label) return new Date().toISOString().slice(0, 19);
    // Try extracting date like "Aug 15, 2024" or "15 Aug 2024"
    const m = label.match(/([A-Z][a-z]{2,8}\s+\d{1,2},\s+\d{4})|(\d{1,2}\s+[A-Z][a-z]{2,8}\s+\d{4})/);
    if (m) {
      const d = new Date(m[0]);
      if (!isNaN(d.getTime())) {
        return d.toISOString().slice(0, 19);
      }
    }
    return new Date().toISOString().slice(0, 19);
  }

  function toFullResUrl(src) {
    if (!src) return null;
    const eqIdx = src.indexOf('=');
    if (eqIdx > 0) {
      return src.slice(0, eqIdx) + '=d';
    }
    return src + '=d';
  }

  window.__mirageScanAndIngest = async function() {
    if (!window.location.href.startsWith('https://photos.google.com')) return 0;
    const links = document.querySelectorAll('a[href*="/photo/"]');
    const batch = [];
    const now = new Date().toISOString();

    links.forEach((a) => {
      const href = a.getAttribute('href') || '';
      const parts = href.split('/photo/');
      if (parts.length < 2) return;
      const id = parts[1].split(/[?#\/]/)[0];
      if (!id || window.__miragePhotosState.sentIds.has(id)) return;

      const img = a.querySelector('img[src*="googleusercontent.com"]') || a.querySelector('img');
      const thumb = img ? img.getAttribute('src') : null;
      if (!thumb) return;

      const label = a.getAttribute('aria-label') || img?.getAttribute('alt') || '';
      const isVideo = /video/i.test(label) || Boolean(a.querySelector('[aria-label*="Video"]'));
      const takenAt = parseAriaDate(label);
      const ext = isVideo ? 'mp4' : 'jpg';

      window.__miragePhotosState.sentIds.add(id);
      batch.push({
        id: id,
        dedup_key: id,
        filename: 'GP_' + id.slice(0, 12) + '.' + ext,
        media_kind: isVideo ? 'video' : 'photo',
        storage_tier: 'unknown',
        taken_at: takenAt,
        width: null,
        height: null,
        size_bytes: null,
        thumb_url: thumb,
        remote_url: toFullResUrl(thumb),
        phash: null,
        face_tags: [],
        downloaded_path: null,
        indexed_at: now
      });
    });

    if (batch.length > 0 && window.__TAURI__ && window.__TAURI__.core) {
      try {
        await window.__TAURI__.core.invoke('ingest_media_items', { items: batch });
      } catch (e) {
        console.warn('MiragePhotos ingest failed:', e);
      }
    }
    return batch.length;
  };

  window.__mirageScrollOlder = function() {
    window.scrollBy({ top: Math.max(window.innerHeight * 1.6, 900), behavior: 'smooth' });
    setTimeout(() => { window.__mirageScanAndIngest(); }, 1200);
  };

  // Add a floating "Back to MiragePhotos" button when running on Google domains inside main WebView (Android)
  function ensureMobileReturnButton() {
    const h = window.location.hostname;
    if (!h.includes('google.com')) return;
    if (document.getElementById('mirage-back-fab')) return;
    if (!window.__TAURI__) return;
    const btn = document.createElement('button');
    btn.id = 'mirage-back-fab';
    btn.textContent = '← Back to MiragePhotos';
    btn.style.cssText = 'position:fixed;bottom:20px;right:16px;z-index:999999;padding:10px 16px;border-radius:24px;border:none;background:#1a73e8;color:#fff;font-family:sans-serif;font-size:13px;font-weight:600;box-shadow:0 4px 12px rgba(0,0,0,0.3);cursor:pointer;';
    btn.onclick = async () => {
      await window.__mirageScanAndIngest();
      window.location.href = 'http://tauri.localhost/';
    };
    document.body && document.body.appendChild(btn);
  }

  if (window.location.href.startsWith('https://photos.google.com')) {
    setTimeout(() => {
      ensureMobileReturnButton();
      window.__mirageScanAndIngest();
    }, 1800);
    setInterval(() => {
      ensureMobileReturnButton();
      window.__mirageScanAndIngest();
    }, 4000);
  } else if (window.location.hostname.includes('accounts.google.com')) {
    setTimeout(ensureMobileReturnButton, 1200);
  }
})();
"#;

#[derive(Debug, Clone, Default)]
pub struct BrowserSessionState {
    pub webview_open: bool,
    pub google_session_detected: bool,
    pub google_account_hint: Option<String>,
    pub rate_limited: bool,
    pub last_url: Option<String>,
}

/// Human-like pacing helper to prevent bot-like bursts and handle 429 backoff.
pub struct HumanPacer {
    min_delay_ms: u64,
    max_delay_ms: u64,
    backoff_multiplier: u32,
}

impl Default for HumanPacer {
    fn default() -> Self {
        Self {
            min_delay_ms: 1500,
            max_delay_ms: 4500,
            backoff_multiplier: 1,
        }
    }
}

impl HumanPacer {
    pub fn next_jitter_delay(&self) -> Duration {
        let mut rng = rand::thread_rng();
        let base = rng.gen_range(self.min_delay_ms..=self.max_delay_ms);
        Duration::from_millis(base.saturating_mul(self.backoff_multiplier as u64))
    }

    pub fn record_rate_limit(&mut self) {
        self.backoff_multiplier = (self.backoff_multiplier * 2).min(16);
    }

    pub fn reset_backoff(&mut self) {
        self.backoff_multiplier = 1;
    }
}

pub fn isolated_profile_dir(app: &AppHandle) -> PathBuf {
    let base = app
        .path()
        .app_local_data_dir()
        .unwrap_or_else(|_| PathBuf::from(".mirage-photos-data"));
    let profile = base.join("isolated-webview-profile");
    std::fs::create_dir_all(&profile).ok();
    profile
}

pub fn open_isolated_browser(
    app: &AppHandle,
    session_state: Arc<Mutex<BrowserSessionState>>,
) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        let parsed_url: url::Url = GOOGLE_PHOTOS_URL
            .parse()
            .map_err(|e: url::ParseError| e.to_string())?;
        if let Some(main_win) = app.get_webview_window("main") {
            main_win.navigate(parsed_url).map_err(|e| e.to_string())?;
            if let Ok(mut s) = session_state.lock() {
                s.webview_open = true;
            }
            let win_clone = main_win.clone();
            let state_clone = Arc::clone(&session_state);
            tauri::async_runtime::spawn(async move {
                for _ in 0..90 {
                    tokio::time::sleep(Duration::from_secs(2)).await;
                    let open = state_clone.lock().map(|s| s.webview_open).unwrap_or(false);
                    if !open {
                        break;
                    }
                    let _ = win_clone.eval(BRIDGE_JS);
                }
            });
            return Ok(());
        }
        return Err("Main WebView not available on Android.".to_string());
    }

    #[cfg(not(target_os = "android"))]
    {
        if let Some(existing) = app.get_webview_window(GOOGLE_PHOTOS_WINDOW_LABEL) {
            existing.show().map_err(|e| e.to_string())?;
            existing.set_focus().map_err(|e| e.to_string())?;
            if let Ok(mut s) = session_state.lock() {
                s.webview_open = true;
            }
            return Ok(());
        }

        let profile_dir = isolated_profile_dir(app);
        let parsed_url: url::Url = GOOGLE_PHOTOS_URL
            .parse()
            .map_err(|e: url::ParseError| e.to_string())?;

        let app_for_load = app.clone();
        let state_for_load = Arc::clone(&session_state);
        let state_for_close = Arc::clone(&session_state);
        let app_for_close = app.clone();

        let window = WebviewWindowBuilder::new(
            app,
            GOOGLE_PHOTOS_WINDOW_LABEL,
            WebviewUrl::External(parsed_url),
        )
        .title("Google Photos — Isolated Session")
        .inner_size(1160.0, 800.0)
        .min_inner_size(480.0, 600.0)
        .data_directory(profile_dir)
        .initialization_script(BRIDGE_JS)
        .on_page_load(move |webview, payload| {
            if let PageLoadEvent::Finished = payload.event() {
                let url_str = payload.url().to_string();
                let is_photos = url_str.starts_with("https://photos.google.com");
                let is_login = url_str.contains("accounts.google.com");
                let logged_in = is_photos && !is_login;

                if let Ok(mut s) = state_for_load.lock() {
                    s.webview_open = true;
                    s.last_url = Some(url_str.clone());
                    if logged_in {
                        s.google_session_detected = true;
                    }
                }

                if logged_in {
                    let _ = webview.eval("window.__mirageScanAndIngest && window.__mirageScanAndIngest();");
                }

                let evt = BrowserBridgeEvent {
                    event_type: "page_loaded".to_string(),
                    url: url_str,
                    logged_in,
                    account_hint: None,
                    item_count_visible: None,
                    rate_limited: false,
                };
                let _ = app_for_load.emit("browser-event", evt);
            }
        })
        .build()
        .map_err(|e| e.to_string())?;

        window.on_window_event(move |event| {
            if let tauri::WindowEvent::Destroyed = event {
                if let Ok(mut s) = state_for_close.lock() {
                    s.webview_open = false;
                }
                let _ = app_for_close.emit("browser-closed", ());
            }
        });

        if let Ok(mut s) = session_state.lock() {
            s.webview_open = true;
        }

        Ok(())
    }
}

pub fn scroll_browser_for_older_photos(app: &AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window(GOOGLE_PHOTOS_WINDOW_LABEL) {
        win.eval("window.__mirageScrollOlder && window.__mirageScrollOlder();")
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn close_isolated_browser(
    app: &AppHandle,
    session_state: &Arc<Mutex<BrowserSessionState>>,
) -> Result<(), String> {
    if let Some(win) = app.get_webview_window(GOOGLE_PHOTOS_WINDOW_LABEL) {
        win.close().map_err(|e| e.to_string())?;
    }
    if let Ok(mut s) = session_state.lock() {
        s.webview_open = false;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn human_pacer_bounds_and_backoff() {
        let mut pacer = HumanPacer::default();
        for _ in 0..10 {
            let d = pacer.next_jitter_delay();
            assert!(d >= Duration::from_millis(1500));
            assert!(d <= Duration::from_millis(4500));
        }

        pacer.record_rate_limit();
        let d = pacer.next_jitter_delay();
        assert!(d >= Duration::from_millis(3000));
        assert!(d <= Duration::from_millis(9000));

        pacer.reset_backoff();
        let d2 = pacer.next_jitter_delay();
        assert!(d2 <= Duration::from_millis(4500));
    }
}
