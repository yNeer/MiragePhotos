# MiragePhotos — Pure Rust Google Photos Organizer & Sync

Cross-platform Pure Rust application (Windows, Linux, and Android) built with **Tauri v2**, **Leptos WASM (Material Design 3)**, **SQLite (`rusqlite`)**, **`axum`**, **`kamadak-exif` / `little_exif`**, and **`img_hash`**.

## Features
- **Isolated Google Photos WebView**: Dedicated local profile directory (`data_directory`) with passive DOM/network bridge and human-like pacing (`1.5s–4.5s` jitter, max 3 concurrent streams, HTTP 429 backoff).
- **Material Design 3 UI**: Collapsible navigation rail on desktop, floating bottom pill on mobile, dynamic light/dark themes.
- **SQLite Media Index & Storage Tiers**: Filter by **Original Quality**, **Storage Saver**, **Free / Exempt**, media type, face tags, and perceptual hash duplicate detection (`img_hash`).
- **Unlimited Bulk Download & EXIF Repair**: Chunked streaming to `Downloads/GooglePhotos/YYYY/YYYY-MM/YYYY-MM-DD/` with missing `DateTimeOriginal` / `CreateDate` EXIF injection and OS timestamp restoration.
- **Desktop ↔ Android Wireless Sync**: Embedded `axum` HTTP/WebSocket server on a random port, `mdns-sd` local discovery, one-time token QR pairing (`qrcode`), and folder-by-folder transfer dashboard.
- **Built-In Disclaimer Gate**: Personal-use disclaimer on first launch and in the About tab.

## Building Locally
```bash
# Desktop (Linux / Windows)
cargo test -p gphotos-core -p gphotos-android-companion -p gphotos-sync
cargo tauri build

# Android APK
export NDK_HOME=/opt/android-sdk/ndk/29.0.14206865
cargo tauri android init --ci
cargo tauri android build --apk --target aarch64
```
