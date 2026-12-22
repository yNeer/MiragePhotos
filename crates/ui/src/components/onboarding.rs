use gphotos_core::AppMode;
use leptos::prelude::*;

#[component]
pub fn OnboardingGate(
    is_mobile: bool,
    on_select_mode: Callback<AppMode>,
    on_open_scanner: Callback<()>,
    busy: ReadSignal<bool>,
) -> impl IntoView {
    view! {
        <div class="disclaimer-overlay" role="dialog" aria-modal="true" aria-labelledby="onboarding-heading">
            <div class="disclaimer-modal" style="max-width: 660px;">
                <span class="disclaimer-badge">
                    {if is_mobile { "Android Setup" } else { "Workspace Setup" }}
                </span>
                <div>
                    <h1 id="onboarding-heading" class="page-title">"Choose How You Want to Use MiragePhotos"</h1>
                    <p class="page-subtitle">
                        "You can switch modes anytime in Settings."
                    </p>
                </div>

                <div class="info-grid">
                    <div class="m3-card" style="padding: 20px;">
                        <h2 class="card-title">"Standalone Mode"</h2>
                        <p class="page-subtitle">
                            "Browse Google Photos directly, filter by Original / Storage Saver / Free, and organize locally with EXIF repair."
                        </p>
                        <button
                            class="m3-btn tonal"
                            disabled=move || busy.get()
                            on:click=move |_| on_select_mode.run(AppMode::Standalone)
                        >
                            "Use Standalone"
                        </button>
                    </div>

                    <div class="m3-card elevated" style="padding: 20px;">
                        <h2 class="card-title">"Sync with PC (Wi-Fi)"</h2>
                        <p class="page-subtitle">
                            "Pair this phone with your Desktop MiragePhotos app over local Wi-Fi—scan QR code or auto-discover on LAN."
                        </p>
                        <div class="btn-row">
                            <button
                                class="m3-btn filled"
                                disabled=move || busy.get()
                                on:click=move |_| {
                                    on_select_mode.run(AppMode::SyncWithPc);
                                    on_open_scanner.run(());
                                }
                            >
                                "Scan Desktop QR"
                            </button>
                            <button
                                class="m3-btn outlined"
                                disabled=move || busy.get()
                                on:click=move |_| on_select_mode.run(AppMode::SyncWithPc)
                            >
                                "Continue to Sync"
                            </button>
                        </div>
                    </div>
                </div>
            </div>
        </div>
    }
}
