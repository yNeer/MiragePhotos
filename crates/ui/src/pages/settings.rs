use gphotos_core::{AppMode, AppStateSnapshot, ThemePreference};
use leptos::prelude::*;

#[component]
pub fn SettingsPage(
    state: ReadSignal<Option<AppStateSnapshot>>,
    on_theme_change: Callback<ThemePreference>,
    on_mode_change: Callback<AppMode>,
) -> impl IntoView {
    let current_theme = move || {
        state
            .get()
            .map(|s| s.theme)
            .unwrap_or(ThemePreference::System)
    };
    let current_mode = move || {
        state
            .get()
            .map(|s| s.app_mode)
            .unwrap_or(AppMode::Standalone)
    };

    view! {
        <div class="page-content">
            <div>
                <h1 class="page-title">"Settings"</h1>
                <p class="page-subtitle">"Appearance, operation mode, and human-like pacing controls"</p>
            </div>

            <div class="m3-card elevated">
                <div class="card-header">
                    <div>
                        <h2 class="card-title">"Operation Mode"</h2>
                        <p class="page-subtitle">"Switch between Standalone and Sync with PC"</p>
                    </div>
                    <div class="segmented-group" role="group" aria-label="Operation mode">
                        <button
                            class=move || if current_mode() == AppMode::Standalone { "segmented-btn active" } else { "segmented-btn" }
                            on:click=move |_| on_mode_change.run(AppMode::Standalone)
                        >
                            "Standalone"
                        </button>
                        <button
                            class=move || if current_mode() == AppMode::SyncWithPc { "segmented-btn active" } else { "segmented-btn" }
                            on:click=move |_| on_mode_change.run(AppMode::SyncWithPc)
                        >
                            "Sync with PC"
                        </button>
                    </div>
                </div>
            </div>

            <div class="m3-card elevated">
                <div class="card-header">
                    <div>
                        <h2 class="card-title">"Theme"</h2>
                        <p class="page-subtitle">"Material Design 3 dynamic light and dark appearance"</p>
                    </div>

                    <div class="segmented-group" role="group" aria-label="Theme preference">
                        <button
                            class=move || if current_theme() == ThemePreference::System { "segmented-btn active" } else { "segmented-btn" }
                            on:click=move |_| on_theme_change.run(ThemePreference::System)
                        >
                            "System"
                        </button>
                        <button
                            class=move || if current_theme() == ThemePreference::Light { "segmented-btn active" } else { "segmented-btn" }
                            on:click=move |_| on_theme_change.run(ThemePreference::Light)
                        >
                            "Light"
                        </button>
                        <button
                            class=move || if current_theme() == ThemePreference::Dark { "segmented-btn active" } else { "segmented-btn" }
                            on:click=move |_| on_theme_change.run(ThemePreference::Dark)
                        >
                            "Dark"
                        </button>
                    </div>
                </div>
            </div>

            <div class="m3-card">
                <h2 class="card-title">"Safety & Pacing Defaults"</h2>
                <div class="info-grid">
                    <div class="stat-tile">
                        <div class="stat-label">"User-Agent Policy"</div>
                        <div class="stat-value">"Standard System WebView (No Spoofing)"</div>
                    </div>
                    <div class="stat-tile">
                        <div class="stat-label">"Scroll / Action Jitter"</div>
                        <div class="stat-value">"1,500 ms – 4,500 ms"</div>
                    </div>
                    <div class="stat-tile">
                        <div class="stat-label">"Concurrent Streams"</div>
                        <div class="stat-value">"Max 3 streams"</div>
                    </div>
                </div>
            </div>
        </div>
    }
}
