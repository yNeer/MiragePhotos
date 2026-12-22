use crate::tauri_ipc;
use gphotos_core::SyncServerStatus;
use leptos::prelude::*;
use leptos::task::spawn_local;

#[component]
pub fn SyncPage() -> impl IntoView {
    let (status, set_status) = signal::<Option<SyncServerStatus>>(None);
    let (busy, set_busy) = signal(false);
    let (err_msg, set_err_msg) = signal::<Option<String>>(None);
    let (qr_input, set_qr_input) = signal(String::new());
    let (mobile_sync_msg, set_mobile_sync_msg) = signal::<Option<String>>(None);

    let refresh_status = move || {
        spawn_local(async move {
            if let Ok(s) = tauri_ipc::get_sync_status().await {
                set_status.set(Some(s));
            }
        });
    };

    Effect::new(move |_| {
        refresh_status();
    });

    let on_connect_phone = move |_| {
        set_busy.set(true);
        spawn_local(async move {
            match tauri_ipc::start_sync_server().await {
                Ok(s) => {
                    set_status.set(Some(s));
                    set_err_msg.set(None);
                }
                Err(e) => set_err_msg.set(Some(e)),
            }
            set_busy.set(false);
        });
    };

    let on_stop_server = move |_| {
        set_busy.set(true);
        spawn_local(async move {
            match tauri_ipc::stop_sync_server().await {
                Ok(s) => {
                    set_status.set(Some(s));
                    set_err_msg.set(None);
                }
                Err(e) => set_err_msg.set(Some(e)),
            }
            set_busy.set(false);
        });
    };

    let on_toggle_pause = move |_| {
        let paused = status.get().map(|s| s.paused).unwrap_or(false);
        spawn_local(async move {
            if let Ok(s) = tauri_ipc::set_sync_paused(!paused).await {
                set_status.set(Some(s));
            }
        });
    };

    view! {
        <div class="page-content">
            <div>
                <h1 class="page-title">"Desktop ↔ Android Sync"</h1>
                <p class="page-subtitle">
                    "Pair your Android companion app over local Wi-Fi using axum, mDNS discovery, and a one-time QR token."
                </p>
            </div>

            {move || err_msg.get().map(|e| view! { <div class="error-banner">{e}</div> })}

            <div class="m3-card elevated">
                <div class="card-header">
                    <div>
                        <h2 class="card-title">"Wireless QR Pairing"</h2>
                        <p class="page-subtitle">
                            "Zero cloud upload—transfers run directly at full local Wi-Fi speed."
                        </p>
                    </div>
                    <div class="btn-row">
                        {move || match status.get() {
                            Some(s) if s.running => view! {
                                <>
                                    <button class="m3-btn tonal" on:click=on_toggle_pause>
                                        {if s.paused { "Resume Sync" } else { "Pause Sync" }}
                                    </button>
                                    <button class="m3-btn outlined" disabled=move || busy.get() on:click=on_stop_server>
                                        "Stop Server"
                                    </button>
                                    <button class="m3-btn outlined" on:click=move |_| refresh_status()>
                                        "Refresh"
                                    </button>
                                </>
                            }.into_any(),
                            _ => view! {
                                <button class="m3-btn filled" disabled=move || busy.get() on:click=on_connect_phone>
                                    "Connect Phone"
                                </button>
                            }.into_any(),
                        }}
                    </div>
                </div>

                {move || status.get().filter(|s| s.running).map(|s| view! {
                    <div class="qr-panel">
                        {s.qr_svg.map(|svg_html| view! {
                            <div class="qr-box" inner_html=svg_html></div>
                        })}
                        <div class="info-grid" style="flex: 1;">
                            <div class="stat-tile">
                                <div class="stat-label">"Local Endpoint"</div>
                                <div class="stat-value">
                                    {format!("{}:{}", s.ip.unwrap_or_default(), s.port.unwrap_or(0))}
                                </div>
                            </div>
                            <div class="stat-tile">
                                <div class="stat-label">"One-Time Token"</div>
                                <div class="stat-value" style="font-size: 13px;">
                                    {s.token.unwrap_or_default()}
                                </div>
                            </div>
                            <div class="stat-tile">
                                <div class="stat-label">"Session Transferred"</div>
                                <div class="stat-value">{format!("{} files", s.total_transferred)}</div>
                            </div>
                            <div class="stat-tile">
                                <div class="stat-label">"Skipped Duplicates"</div>
                                <div class="stat-value">{format!("{} files", s.total_skipped_duplicates)}</div>
                            </div>
                        </div>
                    </div>
                })}
            </div>

            <div class="m3-card">
                <div class="card-header">
                    <h2 class="card-title">"Transfer Tracking Dashboard"</h2>
                    <span class="status-chip">
                        {move || {
                            let speed = status.get().map(|s| s.speed_bytes_per_sec).unwrap_or(0);
                            format!("{:.1} KB/s", speed as f64 / 1024.0)
                        }}
                    </span>
                </div>

                <div class="folder-list">
                    {move || {
                        let folders = status.get().map(|s| s.folders).unwrap_or_default();
                        if folders.is_empty() {
                            view! {
                                <p class="page-subtitle">
                                    "Start the sync server after downloading photos to see folder-by-folder transfer progress."
                                </p>
                            }.into_any()
                        } else {
                            folders.into_iter().map(|f| view! {
                                <div class="folder-row">
                                    <strong>{f.folder_date}</strong>
                                    <span>{format!("{}/{} transferred · {} skipped", f.transferred_items, f.total_items, f.skipped_duplicates)}</span>
                                    <span class="status-chip">{f.status}</span>
                                </div>
                            }).collect_view().into_any()
                        }
                    }}
                </div>
            </div>

            <div class="m3-card">
                <div class="card-header">
                    <div>
                        <h2 class="card-title">"Mobile Companion Client (Pair & Pull)"</h2>
                        <p class="page-subtitle">
                            "Paste or scan the Desktop QR payload JSON to pull folders over local Wi-Fi."
                        </p>
                    </div>
                </div>
                <div class="search-pill" style="max-width: 100%;">
                    <input
                        class="search-input"
                        type="text"
                        placeholder=r#"{"ip":"192.168.1.x","port":...,"token":"...","device_name":"..."}"#
                        prop:value=move || qr_input.get()
                        on:input=move |ev| set_qr_input.set(event_target_value(&ev))
                    />
                </div>
                <div class="btn-row">
                    <button
                        class="m3-btn filled"
                        disabled=move || busy.get() || qr_input.get().trim().is_empty()
                        on:click=move |_| {
                            let payload = qr_input.get();
                            set_busy.set(true);
                            spawn_local(async move {
                                match tauri_ipc::mobile_pair_and_pull(payload).await {
                                    Ok(msg) => {
                                        set_mobile_sync_msg.set(Some(msg));
                                        set_err_msg.set(None);
                                    }
                                    Err(e) => set_err_msg.set(Some(e)),
                                }
                                set_busy.set(false);
                            });
                        }
                    >
                        "Pair & Sync from Desktop"
                    </button>
                </div>
                {move || mobile_sync_msg.get().map(|m| view! {
                    <div class="status-chip connected">{m}</div>
                })}
            </div>
        </div>
    }
}
