use crate::components::qr_scanner::QrScannerModal;
use crate::tauri_ipc;
use gphotos_core::{DiscoveredDesktop, SyncServerStatus};
use leptos::prelude::*;
use leptos::task::spawn_local;

#[component]
pub fn SyncPage(
    #[prop(optional)] initial_scanner: Option<ReadSignal<bool>>,
    #[prop(optional)] set_initial_scanner: Option<WriteSignal<bool>>,
) -> impl IntoView {
    let (status, set_status) = signal::<Option<SyncServerStatus>>(None);
    let (busy, set_busy) = signal(false);
    let (err_msg, set_err_msg) = signal::<Option<String>>(None);
    let (qr_input, set_qr_input) = signal(String::new());
    let (mobile_sync_msg, set_mobile_sync_msg) = signal::<Option<String>>(None);
    let (scanner_open, set_scanner_open) = signal(false);
    let (discovered, set_discovered) = signal::<Vec<DiscoveredDesktop>>(Vec::new());

    Effect::new(move |_| {
        if let Some(sig) = initial_scanner {
            if sig.get() {
                set_scanner_open.set(true);
                if let Some(setter) = set_initial_scanner {
                    setter.set(false);
                }
            }
        }
    });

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

    let pair_and_pull = move |payload: String| {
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
    };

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

    let on_discover_lan = move |_| {
        set_busy.set(true);
        spawn_local(async move {
            match tauri_ipc::discover_desktops().await {
                Ok(list) => {
                    if list.is_empty() {
                        set_err_msg.set(Some("No Desktop MiragePhotos server found on local Wi-Fi yet. Ensure \"Connect Phone\" is active on Desktop.".into()));
                    } else {
                        set_err_msg.set(None);
                    }
                    set_discovered.set(list);
                }
                Err(e) => set_err_msg.set(Some(e)),
            }
            set_busy.set(false);
        });
    };

    view! {
        <div class="page-content">
            {move || scanner_open.get().then(|| view! {
                <QrScannerModal
                    on_scanned=Callback::new(move |val: String| {
                        set_scanner_open.set(false);
                        set_qr_input.set(val.clone());
                        pair_and_pull(val);
                    })
                    on_close=Callback::new(move |_: ()| set_scanner_open.set(false))
                />
            })}

            <div>
                <h1 class="page-title">"Desktop ↔ Android Sync"</h1>
                <p class="page-subtitle">
                    "Pair your Android phone with Desktop over local Wi-Fi using QR code scanning or mDNS discovery."
                </p>
            </div>

            {move || err_msg.get().map(|e| view! { <div class="error-banner">{e}</div> })}

            <div class="m3-card elevated">
                <div class="card-header">
                    <div>
                        <h2 class="card-title">"Mobile Companion Client (Scan & Sync)"</h2>
                        <p class="page-subtitle">
                            "Scan the Desktop QR code with your camera, auto-discover on Wi-Fi, or paste the pairing JSON."
                        </p>
                    </div>
                </div>

                <div class="btn-row">
                    <button
                        class="m3-btn filled"
                        disabled=move || busy.get()
                        on:click=move |_| set_scanner_open.set(true)
                    >
                        "Scan QR Code (Camera)"
                    </button>
                    <button
                        class="m3-btn tonal"
                        disabled=move || busy.get()
                        on:click=on_discover_lan
                    >
                        "Find Desktop on Wi-Fi"
                    </button>
                </div>

                {move || (!discovered.get().is_empty()).then(|| view! {
                    <div class="folder-list">
                        {discovered.get().into_iter().map(|d| {
                            let host = format!("{}:{}", d.ip, d.port);
                            view! {
                                <div class="folder-row">
                                    <strong>{d.device_name}</strong>
                                    <span>{host}</span>
                                </div>
                            }
                        }).collect_view()}
                    </div>
                })}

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
                        class="m3-btn outlined"
                        disabled=move || busy.get() || qr_input.get().trim().is_empty()
                        on:click=move |_| pair_and_pull(qr_input.get())
                    >
                        "Pair & Pull from Desktop"
                    </button>
                </div>
                {move || mobile_sync_msg.get().map(|m| view! {
                    <div class="status-chip connected">{m}</div>
                })}
            </div>

            <div class="m3-card">
                <div class="card-header">
                    <div>
                        <h2 class="card-title">"Desktop Sync Host (QR Server)"</h2>
                        <p class="page-subtitle">
                            "Run this on Windows/Linux to display the QR code for your phone."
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
                                <button class="m3-btn tonal" disabled=move || busy.get() on:click=on_connect_phone>
                                    "Start Desktop Host"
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

                <div class="folder-list">
                    {move || {
                        let folders = status.get().map(|s| s.folders).unwrap_or_default();
                        if folders.is_empty() {
                            view! {
                                <p class="page-subtitle">
                                    "Start the sync host on Desktop after downloading photos to see folder-by-folder transfer progress."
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
        </div>
    }
}
