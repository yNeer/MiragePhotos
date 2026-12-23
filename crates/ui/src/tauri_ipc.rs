use gphotos_core::{
    AppStateSnapshot, DownloadQueueSnapshot, DuplicateMatch, MediaFilter, MediaQueryResult,
    SyncServerStatus, ThemePreference,
};
use serde::Serialize;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = ["window", "__TAURI__", "core"], catch)]
    async fn invoke(cmd: &str, args: JsValue) -> Result<JsValue, JsValue>;
}

fn format_js_error(err: JsValue) -> String {
    err.as_string()
        .or_else(|| js_sys::JSON::stringify(&err).ok().and_then(|s| s.as_string()))
        .unwrap_or_else(|| "Unknown IPC error".to_string())
}

pub async fn get_app_state() -> Result<AppStateSnapshot, String> {
    let res = invoke("get_app_state", JsValue::UNDEFINED)
        .await
        .map_err(format_js_error)?;
    serde_wasm_bindgen::from_value(res).map_err(|e| e.to_string())
}

pub async fn accept_disclaimer() -> Result<AppStateSnapshot, String> {
    let res = invoke("accept_disclaimer", JsValue::UNDEFINED)
        .await
        .map_err(format_js_error)?;
    serde_wasm_bindgen::from_value(res).map_err(|e| e.to_string())
}

#[derive(Serialize)]
struct SetThemeArgs {
    theme: ThemePreference,
}

pub async fn set_theme(theme: ThemePreference) -> Result<ThemePreference, String> {
    let args = serde_wasm_bindgen::to_value(&SetThemeArgs { theme }).map_err(|e| e.to_string())?;
    let res = invoke("set_theme", args).await.map_err(format_js_error)?;
    serde_wasm_bindgen::from_value(res).map_err(|e| e.to_string())
}

pub async fn open_google_photos_webview() -> Result<(), String> {
    invoke("open_google_photos_webview", JsValue::UNDEFINED)
        .await
        .map(|_| ())
        .map_err(format_js_error)
}

pub async fn close_google_photos_webview() -> Result<(), String> {
    invoke("close_google_photos_webview", JsValue::UNDEFINED)
        .await
        .map(|_| ())
        .map_err(format_js_error)
}

#[derive(Serialize)]
struct QueryMediaArgs {
    filter: MediaFilter,
}

pub async fn query_media(filter: MediaFilter) -> Result<MediaQueryResult, String> {
    let args = serde_wasm_bindgen::to_value(&QueryMediaArgs { filter }).map_err(|e| e.to_string())?;
    let res = invoke("query_media", args).await.map_err(format_js_error)?;
    serde_wasm_bindgen::from_value(res).map_err(|e| e.to_string())
}

pub async fn seed_demo_library() -> Result<usize, String> {
    let res = invoke("seed_demo_library", JsValue::UNDEFINED)
        .await
        .map_err(format_js_error)?;
    serde_wasm_bindgen::from_value(res).map_err(|e| e.to_string())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StartDownloadArgs {
    media_ids: Vec<String>,
    output_dir: Option<String>,
}

pub async fn start_bulk_download(
    media_ids: Vec<String>,
    output_dir: Option<String>,
) -> Result<DownloadQueueSnapshot, String> {
    let args = serde_wasm_bindgen::to_value(&StartDownloadArgs {
        media_ids,
        output_dir,
    })
    .map_err(|e| e.to_string())?;
    let res = invoke("start_bulk_download", args)
        .await
        .map_err(format_js_error)?;
    serde_wasm_bindgen::from_value(res).map_err(|e| e.to_string())
}

pub async fn get_download_status() -> Result<DownloadQueueSnapshot, String> {
    let res = invoke("get_download_status", JsValue::UNDEFINED)
        .await
        .map_err(format_js_error)?;
    serde_wasm_bindgen::from_value(res).map_err(|e| e.to_string())
}

#[derive(Serialize)]
struct PauseArgs {
    paused: bool,
}

pub async fn set_download_paused(paused: bool) -> Result<DownloadQueueSnapshot, String> {
    let args = serde_wasm_bindgen::to_value(&PauseArgs { paused }).map_err(|e| e.to_string())?;
    let res = invoke("set_download_paused", args)
        .await
        .map_err(format_js_error)?;
    serde_wasm_bindgen::from_value(res).map_err(|e| e.to_string())
}

pub async fn cancel_downloads() -> Result<DownloadQueueSnapshot, String> {
    let res = invoke("cancel_downloads", JsValue::UNDEFINED)
        .await
        .map_err(format_js_error)?;
    serde_wasm_bindgen::from_value(res).map_err(|e| e.to_string())
}

pub async fn start_sync_server() -> Result<SyncServerStatus, String> {
    let res = invoke("start_sync_server", JsValue::UNDEFINED)
        .await
        .map_err(format_js_error)?;
    serde_wasm_bindgen::from_value(res).map_err(|e| e.to_string())
}

pub async fn stop_sync_server() -> Result<SyncServerStatus, String> {
    let res = invoke("stop_sync_server", JsValue::UNDEFINED)
        .await
        .map_err(format_js_error)?;
    serde_wasm_bindgen::from_value(res).map_err(|e| e.to_string())
}

pub async fn get_sync_status() -> Result<SyncServerStatus, String> {
    let res = invoke("get_sync_status", JsValue::UNDEFINED)
        .await
        .map_err(format_js_error)?;
    serde_wasm_bindgen::from_value(res).map_err(|e| e.to_string())
}

pub async fn set_sync_paused(paused: bool) -> Result<SyncServerStatus, String> {
    let args = serde_wasm_bindgen::to_value(&PauseArgs { paused }).map_err(|e| e.to_string())?;
    let res = invoke("set_sync_paused", args)
        .await
        .map_err(format_js_error)?;
    serde_wasm_bindgen::from_value(res).map_err(|e| e.to_string())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DedupArgs {
    paths: Vec<String>,
    max_distance: Option<u32>,
}

#[allow(dead_code)]
pub async fn check_local_duplicates(
    paths: Vec<String>,
    max_distance: Option<u32>,
) -> Result<Vec<DuplicateMatch>, String> {
    let args = serde_wasm_bindgen::to_value(&DedupArgs {
        paths,
        max_distance,
    })
    .map_err(|e| e.to_string())?;
    let res = invoke("check_local_duplicates", args)
        .await
        .map_err(format_js_error)?;
    serde_wasm_bindgen::from_value(res).map_err(|e| e.to_string())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MobilePairArgs {
    qr_json: String,
}

pub async fn mobile_pair_and_pull(qr_json: String) -> Result<String, String> {
    let args = serde_wasm_bindgen::to_value(&MobilePairArgs { qr_json }).map_err(|e| e.to_string())?;
    let res = invoke("mobile_pair_and_pull", args)
        .await
        .map_err(format_js_error)?;
    serde_wasm_bindgen::from_value(res).map_err(|e| e.to_string())
}

#[derive(Serialize)]
struct SetAppModeArgs {
    mode: gphotos_core::AppMode,
}

pub async fn set_app_mode(mode: gphotos_core::AppMode) -> Result<AppStateSnapshot, String> {
    let args = serde_wasm_bindgen::to_value(&SetAppModeArgs { mode }).map_err(|e| e.to_string())?;
    let res = invoke("set_app_mode", args)
        .await
        .map_err(format_js_error)?;
    serde_wasm_bindgen::from_value(res).map_err(|e| e.to_string())
}

pub async fn discover_desktops() -> Result<Vec<gphotos_core::DiscoveredDesktop>, String> {
    let res = invoke("discover_desktops", JsValue::UNDEFINED)
        .await
        .map_err(format_js_error)?;
    serde_wasm_bindgen::from_value(res).map_err(|e| e.to_string())
}

pub async fn scroll_older_photos() -> Result<(), String> {
    invoke("scroll_older_photos", JsValue::UNDEFINED)
        .await
        .map(|_| ())
        .map_err(format_js_error)
}

#[wasm_bindgen(inline_js = r#"
export function on_media_updated(cb) {
    if (window.__TAURI__ && window.__TAURI__.event && window.__TAURI__.event.listen) {
        window.__TAURI__.event.listen("media-updated", () => cb());
    }
}
export function attach_scroll_bottom(cb) {
    window.addEventListener("scroll", () => {
        const doc = document.documentElement;
        if ((window.innerHeight + window.scrollY) >= (doc.scrollHeight - 240)) {
            cb();
        }
    }, { passive: true });
}
"#)]
extern "C" {
    #[wasm_bindgen]
    pub fn on_media_updated(cb: &Closure<dyn FnMut()>);
    #[wasm_bindgen]
    pub fn attach_scroll_bottom(cb: &Closure<dyn FnMut()>);
}
