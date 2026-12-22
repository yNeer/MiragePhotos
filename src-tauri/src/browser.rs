use gphotos_core::BrowserBridgeEvent;
use rand::Rng;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use tauri::webview::PageLoadEvent;

pub const GOOGLE_PHOTOS_WINDOW_LABEL: &str = "gphotos-browser";
pub const GOOGLE_PHOTOS_URL: &str = "https://photos.google.com/";
pub const MAX_CONCURRENT_DOWNLOADS: usize = 3;

/// Lightweight passive bridge script injected into the isolated Google Photos WebView.
/// Does NOT spoof User-Agent or headers; only observes session state and rate-limit signals.
const BRIDGE_JS: &str = r#"
(function() {
  if (window.__miragePhotosBridgeInstalled) return;
  window.__miragePhotosBridgeInstalled = true;

  window.__miragePhotosState = {
    rateLimited: false,
    lastChecked: Date.now()
  };

  // Passively detect HTTP 429 from fetch/XHR responses without altering requests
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

  window.__miragePhotosInspect = function() {
    const url = window.location.href;
    const isGooglePhotos = url.startsWith('https://photos.google.com');
    const isLogin = url.includes('accounts.google.com');
    const avatarEl = document.querySelector('a[aria-label*="Google Account"], img[src*="googleusercontent.com"]');
    const accountHint = avatarEl ? (avatarEl.getAttribute('aria-label') || 'Signed in') : null;
    const hasGrid = document.querySelectorAll('[data-latest-bg], c-wiz a[href*="/photo/"]').length;
    const captchaDetected = Boolean(
      document.querySelector('iframe[src*="recaptcha"], #captcha-form, form[action*="sorry"]')
    );
    return {
      url,
      loggedIn: isGooglePhotos && !isLogin && (Boolean(avatarEl) || hasGrid > 0),
      accountHint,
      visibleItems: hasGrid,
      rateLimited: window.__miragePhotosState.rateLimited || captchaDetected
    };
  };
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
        .on_page_load(move |_webview, payload| {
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
