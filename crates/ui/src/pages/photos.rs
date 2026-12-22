use crate::tauri_ipc;
use gphotos_core::{
    AppStateSnapshot, DownloadQueueSnapshot, MediaFilter, MediaKind, MediaQueryResult, StorageTier,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use std::collections::HashSet;

#[component]
pub fn PhotosPage(
    state: ReadSignal<Option<AppStateSnapshot>>,
    search_query: ReadSignal<String>,
    on_open_browser: Callback<()>,
    on_close_browser: Callback<()>,
    on_refresh: Callback<()>,
    busy: ReadSignal<bool>,
) -> impl IntoView {
    let (tier_filter, set_tier_filter) = signal::<Option<StorageTier>>(None);
    let (kind_filter, set_kind_filter) = signal::<Option<MediaKind>>(None);
    let (query_result, set_query_result) = signal::<Option<MediaQueryResult>>(None);
    let (selected_ids, set_selected_ids) = signal::<HashSet<String>>(HashSet::new());
    let (dl_snapshot, set_dl_snapshot) = signal::<Option<DownloadQueueSnapshot>>(None);
    let (ui_msg, set_ui_msg) = signal::<Option<String>>(None);

    let load_media = move || {
        let q = search_query.get();
        let tier = tier_filter.get();
        let kind = kind_filter.get();
        spawn_local(async move {
            let filter = MediaFilter {
                search_query: if q.trim().is_empty() { None } else { Some(q) },
                storage_tier: tier,
                media_kind: kind,
                ..Default::default()
            };
            if let Ok(res) = tauri_ipc::query_media(filter).await {
                set_query_result.set(Some(res));
            }
            if let Ok(dl) = tauri_ipc::get_download_status().await {
                set_dl_snapshot.set(Some(dl));
            }
        });
    };

    Effect::new(move |_| {
        let _ = search_query.get();
        let _ = tier_filter.get();
        let _ = kind_filter.get();
        load_media();
    });

    let on_seed_demo = move |_| {
        spawn_local(async move {
            match tauri_ipc::seed_demo_library().await {
                Ok(n) => {
                    set_ui_msg.set(Some(format!("Indexed {n} sample items into SQLite.")));
                    load_media();
                    on_refresh.run(());
                }
                Err(e) => set_ui_msg.set(Some(e)),
            }
        });
    };

    let on_select_all = move |_| {
        if let Some(res) = query_result.get() {
            let mut set = HashSet::new();
            for item in res.items {
                set.insert(item.id);
            }
            set_selected_ids.set(set);
        }
    };

    let on_clear_selection = move |_| {
        set_selected_ids.set(HashSet::new());
    };

    let on_start_download = move |_| {
        let ids: Vec<String> = selected_ids.get().into_iter().collect();
        if ids.is_empty() {
            return;
        }
        spawn_local(async move {
            match tauri_ipc::start_bulk_download(ids, None).await {
                Ok(snap) => {
                    set_dl_snapshot.set(Some(snap));
                    set_ui_msg.set(Some(
                        "Bulk download queue started (3 concurrent streams, human-paced).".into(),
                    ));
                }
                Err(e) => set_ui_msg.set(Some(e)),
            }
        });
    };

    let on_toggle_pause_dl = move |_| {
        let currently_paused = dl_snapshot.get().map(|d| d.paused).unwrap_or(false);
        spawn_local(async move {
            if let Ok(snap) = tauri_ipc::set_download_paused(!currently_paused).await {
                set_dl_snapshot.set(Some(snap));
            }
        });
    };

    let on_refresh_dl = move |_| {
        spawn_local(async move {
            if let Ok(snap) = tauri_ipc::get_download_status().await {
                set_dl_snapshot.set(Some(snap));
            }
        });
    };

    view! {
        <div class="page-content">
            <div>
                <h1 class="page-title">"Google Photos Workspace"</h1>
                <p class="page-subtitle">
                    "Isolated Google Photos session, SQLite timeline index, storage-tier filters, and unlimited bulk download with EXIF repair."
                </p>
            </div>

            <div class="m3-card elevated">
                <div class="card-header">
                    <div>
                        <h2 class="card-title">"Isolated Browser Session"</h2>
                        <p class="page-subtitle">
                            "Sandboxed profile directory—cookies stay inside this app and never touch your system browser."
                        </p>
                    </div>
                    <span class=move || {
                        let connected = state.get().map(|s| s.google_session_detected).unwrap_or(false);
                        if connected { "status-chip connected" } else { "status-chip" }
                    }>
                        <span class="status-dot"></span>
                        {move || {
                            match state.get() {
                                Some(s) if s.google_session_detected => "Google Session Active",
                                Some(s) if s.webview_open => "Awaiting Sign-In",
                                _ => "Not Connected",
                            }
                        }}
                    </span>
                </div>

                <div class="btn-row">
                    <button
                        class="m3-btn filled"
                        disabled=move || busy.get()
                        on:click=move |_| on_open_browser.run(())
                    >
                        {move || {
                            let open = state.get().map(|s| s.webview_open).unwrap_or(false);
                            if open { "Focus Google Photos Window" } else { "Open Isolated Google Photos" }
                        }}
                    </button>

                    {move || state.get().filter(|s| s.webview_open).map(|_| view! {
                        <button
                            class="m3-btn outlined"
                            disabled=move || busy.get()
                            on:click=move |_| on_close_browser.run(())
                        >
                            "Close Browser Window"
                        </button>
                    })}

                    <button class="m3-btn tonal" on:click=on_seed_demo>
                        "Load Sample Index"
                    </button>
                </div>
            </div>

            {move || ui_msg.get().map(|m| view! {
                <div class="status-chip" style="align-self: flex-start;">{m}</div>
            })}

            {move || dl_snapshot.get().filter(|d| d.total > 0).map(|dl| {
                let pct = if dl.total > 0 {
                    ((dl.completed + dl.failed) * 100 / dl.total).min(100)
                } else {
                    0
                };
                view! {
                    <div class="m3-card elevated">
                        <div class="card-header">
                            <div>
                                <h2 class="card-title">"Bulk Download Queue"</h2>
                                <p class="page-subtitle">{format!("Saving to: {}", dl.output_dir)}</p>
                            </div>
                            <div class="btn-row">
                                <button class="m3-btn tonal" on:click=on_toggle_pause_dl>
                                    {if dl.paused { "Resume" } else { "Pause" }}
                                </button>
                                <button class="m3-btn outlined" on:click=on_refresh_dl>
                                    "Refresh Progress"
                                </button>
                            </div>
                        </div>
                        <div class="progress-track">
                            <div class="progress-fill" style=format!("width: {pct}%;")></div>
                        </div>
                        <p class="page-subtitle">
                            {format!(
                                "{}/{} completed · {} failed · {} active streams{}",
                                dl.completed,
                                dl.total,
                                dl.failed,
                                dl.active_streams,
                                if dl.rate_limited { " · Rate-limit backoff active" } else { "" }
                            )}
                        </p>
                    </div>
                }
            })}

            <div class="m3-card">
                <div class="card-header">
                    <h2 class="card-title">
                        {move || {
                            let total = query_result.get().map(|r| r.counts.total).unwrap_or(0);
                            format!("Timeline Library ({total} indexed)")
                        }}
                    </h2>
                    <div class="btn-row">
                        <button class="m3-btn outlined" on:click=on_select_all>"Select All"</button>
                        {move || (!selected_ids.get().is_empty()).then(|| view! {
                            <>
                                <button class="m3-btn outlined" on:click=on_clear_selection>"Clear"</button>
                                <button class="m3-btn filled" on:click=on_start_download>
                                    {move || format!("Download Selected ({})", selected_ids.get().len())}
                                </button>
                            </>
                        })}
                    </div>
                </div>

                <div class="filter-bar">
                    <button
                        class=move || if tier_filter.get().is_none() { "filter-chip active" } else { "filter-chip" }
                        on:click=move |_| set_tier_filter.set(None)
                    >
                        {move || format!("All ({})", query_result.get().map(|r| r.counts.total).unwrap_or(0))}
                    </button>
                    <button
                        class=move || if tier_filter.get() == Some(StorageTier::Original) { "filter-chip active" } else { "filter-chip" }
                        on:click=move |_| set_tier_filter.set(Some(StorageTier::Original))
                    >
                        {move || format!("Original Quality ({})", query_result.get().map(|r| r.counts.original).unwrap_or(0))}
                    </button>
                    <button
                        class=move || if tier_filter.get() == Some(StorageTier::StorageSaver) { "filter-chip active" } else { "filter-chip" }
                        on:click=move |_| set_tier_filter.set(Some(StorageTier::StorageSaver))
                    >
                        {move || format!("Storage Saver ({})", query_result.get().map(|r| r.counts.storage_saver).unwrap_or(0))}
                    </button>
                    <button
                        class=move || if tier_filter.get() == Some(StorageTier::FreeExempt) { "filter-chip active" } else { "filter-chip" }
                        on:click=move |_| set_tier_filter.set(Some(StorageTier::FreeExempt))
                    >
                        {move || format!("Free / Exempt ({})", query_result.get().map(|r| r.counts.free_exempt).unwrap_or(0))}
                    </button>

                    <span style="width: 1px; height: 20px; background: var(--md-outline-variant); margin: 0 4px;"></span>

                    <button
                        class=move || if kind_filter.get() == Some(MediaKind::Photo) { "filter-chip active" } else { "filter-chip" }
                        on:click=move |_| set_kind_filter.update(|k| *k = if *k == Some(MediaKind::Photo) { None } else { Some(MediaKind::Photo) })
                    >
                        "Photos"
                    </button>
                    <button
                        class=move || if kind_filter.get() == Some(MediaKind::Video) { "filter-chip active" } else { "filter-chip" }
                        on:click=move |_| set_kind_filter.update(|k| *k = if *k == Some(MediaKind::Video) { None } else { Some(MediaKind::Video) })
                    >
                        "Videos"
                    </button>
                </div>

                <div class="timeline-grid">
                    {move || {
                        let items = query_result.get().map(|r| r.items).unwrap_or_default();
                        items.into_iter().map(|item| {
                            let id_for_check = item.id.clone();
                            let id_for_toggle = item.id.clone();
                            let (badge_class, badge_label) = match item.storage_tier {
                                StorageTier::Original => ("tier-badge original", "Original"),
                                StorageTier::StorageSaver => ("tier-badge", "Saver"),
                                StorageTier::FreeExempt => ("tier-badge free", "Free"),
                                StorageTier::Unknown => ("tier-badge", "Unknown"),
                            };
                            let date_short = item.taken_at.get(0..10).unwrap_or(&item.taken_at).to_string();
                            let faces = if item.face_tags.is_empty() {
                                String::new()
                            } else {
                                format!(" · {}", item.face_tags.join(", "))
                            };

                            view! {
                                <div
                                    class=move || if selected_ids.get().contains(&id_for_check) { "media-card selected" } else { "media-card" }
                                    on:click=move |_| {
                                        let id = id_for_toggle.clone();
                                        set_selected_ids.update(|set| {
                                            if !set.remove(&id) {
                                                set.insert(id);
                                            }
                                        });
                                    }
                                >
                                    <div class="media-thumb">
                                        {match item.thumb_url {
                                            Some(url) => view! { <img src=url alt=item.filename.clone() /> }.into_any(),
                                            None => view! {
                                                <span>{if item.media_kind == MediaKind::Video { "VIDEO" } else { "PHOTO" }}</span>
                                            }.into_any(),
                                        }}
                                        <span class=badge_class>{badge_label}</span>
                                    </div>
                                    <div class="media-meta">
                                        <div class="media-name">{item.filename}</div>
                                        <div class="media-sub">{format!("{date_short}{faces}")}</div>
                                    </div>
                                </div>
                            }
                        }).collect_view()
                    }}
                </div>
            </div>
        </div>
    }
}
