mod components;
mod pages;
mod tauri_ipc;

use components::about::AboutTab;
use components::disclaimer::DisclaimerGate;
use components::nav::{NavTab, NavigationShell};
use components::onboarding::OnboardingGate;
use gphotos_core::{AppMode, AppStateSnapshot, ThemePreference};
use leptos::prelude::*;
use leptos::task::spawn_local;
use pages::photos::PhotosPage;
use pages::settings::SettingsPage;
use pages::sync::SyncPage;
use wasm_bindgen::prelude::*;

fn apply_theme_to_dom(theme: &ThemePreference) {
    if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
        if let Some(root) = doc.document_element() {
            let val = match theme {
                ThemePreference::System => "system",
                ThemePreference::Light => "light",
                ThemePreference::Dark => "dark",
            };
            let _ = root.set_attribute("data-theme", val);
        }
    }
}

#[component]
pub fn App() -> impl IntoView {
    let (app_state, set_app_state) = signal::<Option<AppStateSnapshot>>(None);
    let (active_tab, set_active_tab) = signal(NavTab::Photos);
    let (search_query, set_search_query) = signal(String::new());
    let (open_scanner_on_sync, set_open_scanner_on_sync) = signal(false);
    let (busy, set_busy) = signal(false);
    let (error_msg, set_error_msg) = signal::<Option<String>>(None);

    let refresh_state = move || {
        set_busy.set(true);
        spawn_local(async move {
            match tauri_ipc::get_app_state().await {
                Ok(snapshot) => {
                    apply_theme_to_dom(&snapshot.theme);
                    set_app_state.set(Some(snapshot));
                    set_error_msg.set(None);
                }
                Err(e) => {
                    set_error_msg.set(Some(e));
                }
            }
            set_busy.set(false);
        });
    };

    Effect::new(move |_| {
        refresh_state();
    });

    let on_accept_disclaimer = Callback::new(move |_: ()| {
        set_busy.set(true);
        spawn_local(async move {
            match tauri_ipc::accept_disclaimer().await {
                Ok(snapshot) => {
                    apply_theme_to_dom(&snapshot.theme);
                    set_app_state.set(Some(snapshot));
                    set_error_msg.set(None);
                }
                Err(e) => set_error_msg.set(Some(e)),
            }
            set_busy.set(false);
        });
    });

    let on_select_mode = Callback::new(move |mode: AppMode| {
        set_busy.set(true);
        let go_sync = mode == AppMode::SyncWithPc;
        spawn_local(async move {
            match tauri_ipc::set_app_mode(mode).await {
                Ok(snapshot) => {
                    set_app_state.set(Some(snapshot));
                    set_error_msg.set(None);
                    if go_sync {
                        set_active_tab.set(NavTab::Sync);
                    }
                }
                Err(e) => set_error_msg.set(Some(e)),
            }
            set_busy.set(false);
        });
    });

    let on_open_scanner = Callback::new(move |_: ()| {
        set_open_scanner_on_sync.set(true);
        set_active_tab.set(NavTab::Sync);
    });

    let on_open_browser = Callback::new(move |_: ()| {
        set_busy.set(true);
        spawn_local(async move {
            if let Err(e) = tauri_ipc::open_google_photos_webview().await {
                set_error_msg.set(Some(e));
            } else {
                set_error_msg.set(None);
            }
            if let Ok(snapshot) = tauri_ipc::get_app_state().await {
                set_app_state.set(Some(snapshot));
            }
            set_busy.set(false);
        });
    });

    let on_close_browser = Callback::new(move |_: ()| {
        set_busy.set(true);
        spawn_local(async move {
            if let Err(e) = tauri_ipc::close_google_photos_webview().await {
                set_error_msg.set(Some(e));
            }
            if let Ok(snapshot) = tauri_ipc::get_app_state().await {
                set_app_state.set(Some(snapshot));
            }
            set_busy.set(false);
        });
    });

    let on_refresh = Callback::new(move |_: ()| {
        refresh_state();
    });

    let on_theme_change = Callback::new(move |theme: ThemePreference| {
        apply_theme_to_dom(&theme);
        spawn_local(async move {
            if let Err(e) = tauri_ipc::set_theme(theme).await {
                set_error_msg.set(Some(e));
            } else if let Ok(snapshot) = tauri_ipc::get_app_state().await {
                set_app_state.set(Some(snapshot));
            }
        });
    });

    view! {
        <div class="app-shell">
            {move || {
                let needs_disclaimer = app_state
                    .get()
                    .map(|s| !s.disclaimer_accepted)
                    .unwrap_or(false);
                needs_disclaimer.then(|| view! {
                    <DisclaimerGate
                        on_accept=on_accept_disclaimer
                        busy=busy
                        error=error_msg
                    />
                })
            }}

            {move || {
                app_state.get().filter(|s| s.disclaimer_accepted && s.app_mode == AppMode::Unset).map(|s| {
                    view! {
                        <OnboardingGate
                            is_mobile=s.is_mobile
                            on_select_mode=on_select_mode
                            on_open_scanner=on_open_scanner
                            busy=busy
                        />
                    }
                })
            }}

            <NavigationShell active_tab=active_tab set_active_tab=set_active_tab />

            <main class="main-container">
                <header class="top-app-bar">
                    <form
                        class="search-pill"
                        on:submit=move |ev| {
                            ev.prevent_default();
                            set_active_tab.set(NavTab::Photos);
                            set_search_query.update(|q| *q = q.trim().to_string());
                        }
                    >
                        <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" style="flex-shrink: 0;">
                            <circle cx="11" cy="11" r="8"/>
                            <path d="m21 21-4.3-4.3"/>
                        </svg>
                        <input
                            class="search-input"
                            type="search"
                            enterkeyhint="search"
                            placeholder="Search filenames, people/faces, or dates..."
                            prop:value=move || search_query.get()
                            on:input=move |ev| {
                                set_search_query.set(event_target_value(&ev));
                                set_active_tab.set(NavTab::Photos);
                            }
                        />
                        {move || (!search_query.get().is_empty()).then(|| view! {
                            <button
                                type="button"
                                class="search-clear-btn"
                                title="Clear search"
                                on:click=move |_| set_search_query.set(String::new())
                            >
                                "✕"
                            </button>
                        })}
                        <button type="submit" class="search-submit-btn">"Search"</button>
                    </form>

                    <span class=move || {
                        let connected = app_state.get().map(|s| s.google_session_detected).unwrap_or(false);
                        if connected { "status-chip connected" } else { "status-chip" }
                    }>
                        <span class="status-dot"></span>
                        {move || {
                            match app_state.get() {
                                Some(s) if s.google_session_detected => "Connected",
                                Some(s) if s.webview_open => "Browser Open",
                                Some(_) => "Ready",
                                None => "Loading...",
                            }
                        }}
                    </span>
                </header>

                {move || error_msg.get().map(|err| view! {
                    <div class="page-content" style="padding-bottom: 0;">
                        <div class="error-banner">{err}</div>
                    </div>
                })}

                {move || match active_tab.get() {
                    NavTab::Photos => view! {
                        <PhotosPage
                            state=app_state
                            search_query=search_query
                            on_open_browser=on_open_browser
                            on_close_browser=on_close_browser
                            on_refresh=on_refresh
                            busy=busy
                        />
                    }.into_any(),
                    NavTab::Sync => view! {
                        <SyncPage
                            initial_scanner=open_scanner_on_sync
                            set_initial_scanner=set_open_scanner_on_sync
                        />
                    }.into_any(),
                    NavTab::Settings => view! {
                        <SettingsPage
                            state=app_state
                            on_theme_change=on_theme_change
                            on_mode_change=on_select_mode
                        />
                    }.into_any(),
                    NavTab::About => view! { <AboutTab state=app_state /> }.into_any(),
                }}
            </main>
        </div>
    }
}

#[wasm_bindgen(start)]
pub fn main() {
    leptos::mount::mount_to_body(App);
}
