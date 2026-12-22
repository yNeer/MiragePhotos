use gphotos_core::{AppStateSnapshot, DISCLAIMER_TEXT, DISCLAIMER_VERSION};
use leptos::prelude::*;

#[component]
pub fn AboutTab(state: ReadSignal<Option<AppStateSnapshot>>) -> impl IntoView {
    view! {
        <div class="page-content">
            <div>
                <h1 class="page-title">"About & Disclaimer"</h1>
                <p class="page-subtitle">"Pure Rust cross-platform Google Photos Organizer & Sync"</p>
            </div>

            <div class="m3-card elevated">
                <div class="card-header">
                    <h2 class="card-title">"Disclaimer"</h2>
                    <span class="status-chip">
                        {format!("v{DISCLAIMER_VERSION}")}
                    </span>
                </div>

                <blockquote class="disclaimer-quote">
                    {DISCLAIMER_TEXT}
                </blockquote>

                <p class="page-subtitle">
                    {move || match state.get().and_then(|s| s.disclaimer_accepted_at) {
                        Some(ts) => format!("Accepted on: {ts}"),
                        None => "Not yet accepted".to_string(),
                    }}
                </p>
            </div>

            <div class="m3-card">
                <h2 class="card-title">"Phase 1 Architecture"</h2>
                <div class="info-grid">
                    <div class="stat-tile">
                        <div class="stat-label">"Backend"</div>
                        <div class="stat-value">"Tauri v2 (Pure Rust)"</div>
                    </div>
                    <div class="stat-tile">
                        <div class="stat-label">"Frontend"</div>
                        <div class="stat-value">"Leptos WASM + M3"</div>
                    </div>
                    <div class="stat-tile">
                        <div class="stat-label">"Local Database"</div>
                        <div class="stat-value">"SQLite (rusqlite)"</div>
                    </div>
                    <div class="stat-tile">
                        <div class="stat-label">"Browser Engine"</div>
                        <div class="stat-value">"Isolated WebView"</div>
                    </div>
                </div>
            </div>
        </div>
    }
}
