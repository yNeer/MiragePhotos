use crate::components::qr_scanner::media_id_at_point;
use crate::tauri_ipc;
use gphotos_core::{
    AppStateSnapshot, DownloadQueueSnapshot, MediaFilter, MediaItem, MediaKind, MediaQueryResult,
    StorageTier,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use std::collections::{BTreeMap, HashSet};
use wasm_bindgen::prelude::*;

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
    let (page_limit, set_page_limit) = signal::<u32>(120);
    let (loading_older, set_loading_older) = signal(false);
    let (query_result, set_query_result) = signal::<Option<MediaQueryResult>>(None);
    let (selected_ids, set_selected_ids) = signal::<HashSet<String>>(HashSet::new());
    let (dl_snapshot, set_dl_snapshot) = signal::<Option<DownloadQueueSnapshot>>(None);
    let (ui_msg, set_ui_msg) = signal::<Option<String>>(None);
    let (lightbox_item, set_lightbox_item) = signal::<Option<MediaItem>>(None);

    // Drag-to-select state: Some(true) = selecting, Some(false) = deselecting
    let (drag_mode, set_drag_mode) = signal::<Option<bool>>(None);

    let load_media = move || {
        let q = search_query.get();
        let tier = tier_filter.get();
        let kind = kind_filter.get();
        let limit = page_limit.get();
        spawn_local(async move {
            let filter = MediaFilter {
                search_query: if q.trim().is_empty() { None } else { Some(q) },
                storage_tier: tier,
                media_kind: kind,
                limit: Some(limit),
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

    let load_older = move || {
        if loading_older.get_untracked() {
            return;
        }
        set_loading_older.set(true);
        set_page_limit.update(|l| *l = (*l + 120).min(2000));
        spawn_local(async move {
            let _ = tauri_ipc::scroll_older_photos().await;
            set_loading_older.set(false);
        });
    };

    Effect::new(move |_| {
        let _ = search_query.get();
        let _ = tier_filter.get();
        let _ = kind_filter.get();
        let _ = page_limit.get();
        load_media();
    });

    Effect::new(move |_| {
        let on_upd = Closure::wrap(Box::new(move || {
            load_media();
            on_refresh.run(());
        }) as Box<dyn FnMut()>);
        tauri_ipc::on_media_updated(&on_upd);
        on_upd.forget();

        let on_scroll = Closure::wrap(Box::new(move || {
            load_older();
        }) as Box<dyn FnMut()>);
        tauri_ipc::attach_scroll_bottom(&on_scroll);
        on_scroll.forget();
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

    let start_download_for_ids = move |ids: Vec<String>| {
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

    let on_start_download = move |_| {
        let ids: Vec<String> = selected_ids.get().into_iter().collect();
        start_download_for_ids(ids);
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

    let is_mobile = move || state.get().map(|s| s.is_mobile).unwrap_or(false);

    view! {
        <div
            class="page-content"
            on:pointerup=move |_| set_drag_mode.set(None)
            on:pointercancel=move |_| set_drag_mode.set(None)
        >
            {move || lightbox_item.get().map(|item| {
                let id_dl = item.id.clone();
                let date_str = item.taken_at.clone();
                let faces = if item.face_tags.is_empty() {
                    "None".to_string()
                } else {
                    item.face_tags.join(", ")
                };
                view! {
                    <div class="gp-lightbox" role="dialog" aria-modal="true">
                        <div class="card-header">
                            <button class="m3-btn outlined" style="color: #fff; border-color: rgba(255,255,255,0.4);" on:click=move |_| set_lightbox_item.set(None)>
                                "Back"
                            </button>
                            <div class="btn-row">
                                <button class="m3-btn filled" on:click=move |_| {
                                    start_download_for_ids(vec![id_dl.clone()]);
                                    set_lightbox_item.set(None);
                                }>
                                    "Download"
                                </button>
                            </div>
                        </div>

                        <div class="gp-lightbox-body">
                            {match item.thumb_url {
                                Some(url) => view! { <img src=url alt=item.filename.clone() /> }.into_any(),
                                None => view! {
                                    <div style="text-align: center; padding: 32px; background: rgba(255,255,255,0.08); border-radius: 20px;">
                                        <div style="font-size: 20px; font-weight: 600;">{item.filename.clone()}</div>
                                        <div style="margin-top: 8px; opacity: 0.75;">{format!("{:?} · {:?}", item.media_kind, item.storage_tier)}</div>
                                    </div>
                                }.into_any(),
                            }}
                        </div>

                        <div style="display: flex; justify-content: space-between; flex-wrap: wrap; gap: 12px; font-size: 13px; opacity: 0.85;">
                            <span>{format!("{} · {}", item.filename, date_str)}</span>
                            <span>{format!("Faces: {faces}")}</span>
                        </div>
                    </div>
                }
            })}

            <div class="m3-card elevated" style="padding: 18px 20px;">
                <div class="card-header">
                    <div>
                        <h2 class="card-title">"Google Photos Library"</h2>
                        <p class="page-subtitle">
                            {move || if is_mobile() {
                                "Tap photos to view, or press & drag checkboxes to multi-select."
                            } else {
                                "Isolated WebView session · Tap checkmarks and drag across photos to multi-select."
                            }}
                        </p>
                    </div>
                    <div class="btn-row">
                        <button
                            class="m3-btn filled"
                            disabled=move || busy.get()
                            on:click=move |_| on_open_browser.run(())
                        >
                            {move || {
                                if is_mobile() {
                                    "Open Google Photos Web"
                                } else if state.get().map(|s| s.webview_open).unwrap_or(false) {
                                    "Focus Google Photos"
                                } else {
                                    "Open Isolated Google Photos"
                                }
                            }}
                        </button>

                        {move || (!is_mobile() && state.get().map(|s| s.webview_open).unwrap_or(false)).then(|| view! {
                            <button
                                class="m3-btn outlined"
                                disabled=move || busy.get()
                                on:click=move |_| on_close_browser.run(())
                            >
                                "Close Browser"
                            </button>
                        })}

                        <button class="m3-btn tonal" on:click=on_seed_demo>
                            "Load Sample Index"
                        </button>
                    </div>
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
                    <div class="m3-card elevated" style="padding: 16px 20px;">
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
                                    "Refresh"
                                </button>
                            </div>
                        </div>
                        <div class="progress-track">
                            <div class="progress-fill" style=format!("width: {pct}%;")></div>
                        </div>
                        <p class="page-subtitle">
                            {format!("{}/{} completed · {} failed · {} active streams", dl.completed, dl.total, dl.failed, dl.active_streams)}
                        </p>
                    </div>
                }
            })}

            {move || (!selected_ids.get().is_empty()).then(|| view! {
                <div class="gp-selection-bar">
                    <strong>{move || format!("{} selected", selected_ids.get().len())}</strong>
                    <div class="btn-row">
                        <button class="m3-btn outlined" on:click=on_select_all>"Select All"</button>
                        <button class="m3-btn outlined" on:click=on_clear_selection>"Clear"</button>
                        <button class="m3-btn filled" on:click=on_start_download>
                            "Download Selected"
                        </button>
                    </div>
                </div>
            })}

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
                    {move || format!("Original ({})", query_result.get().map(|r| r.counts.original).unwrap_or(0))}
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
                    {move || format!("Free ({})", query_result.get().map(|r| r.counts.free_exempt).unwrap_or(0))}
                </button>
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

            {move || {
                let items = query_result.get().map(|r| r.items).unwrap_or_default();
                if items.is_empty() {
                    return view! {
                        <div class="m3-card">
                            <p class="page-subtitle">
                                "No photos indexed yet. Tap \"Load Sample Index\" to preview the timeline, or open Google Photos to index your library."
                            </p>
                        </div>
                    }.into_any();
                }

                // Group by YYYY-MM-DD in reverse chronological order
                let mut grouped: BTreeMap<String, Vec<MediaItem>> = BTreeMap::new();
                for item in items {
                    let day = item.taken_at.get(0..10).unwrap_or("Unknown").to_string();
                    grouped.entry(day).or_default().push(item);
                }

                grouped.into_iter().rev().map(|(date_key, day_items)| {
                    let day_ids: Vec<String> = day_items.iter().map(|i| i.id.clone()).collect();
                    let day_ids_check = day_ids.clone();
                    let day_ids_toggle = day_ids.clone();

                    let all_day_selected = Memo::new(move |_| {
                        let sel = selected_ids.get();
                        !day_ids_check.is_empty() && day_ids_check.iter().all(|id| sel.contains(id))
                    });

                    view! {
                        <section class="gp-date-section">
                            <div class="gp-date-header">
                                <button
                                    class=move || if all_day_selected.get() { "gp-date-check checked" } else { "gp-date-check" }
                                    title="Select all photos from this date"
                                    on:click=move |_| {
                                        let all_sel = {
                                            let sel = selected_ids.get();
                                            day_ids_toggle.iter().all(|id| sel.contains(id))
                                        };
                                        set_selected_ids.update(|sel| {
                                            for id in &day_ids_toggle {
                                                if all_sel {
                                                    sel.remove(id);
                                                } else {
                                                    sel.insert(id.clone());
                                                }
                                            }
                                        });
                                    }
                                >
                                    {move || all_day_selected.get().then(|| "✓")}
                                </button>
                                <span>{date_key}</span>
                            </div>

                            <div
                                class=move || if drag_mode.get().is_some() { "gp-grid dragging" } else { "gp-grid" }
                                on:pointermove=move |ev| {
                                    if let Some(select_target) = drag_mode.get() {
                                        if let Some(hit_id) = media_id_at_point(ev.client_x() as f64, ev.client_y() as f64) {
                                            set_selected_ids.update(|sel| {
                                                if select_target {
                                                    sel.insert(hit_id);
                                                } else {
                                                    sel.remove(&hit_id);
                                                }
                                            });
                                        }
                                    }
                                }
                            >
                                {day_items.into_iter().map(|item| {
                                    let id_check = item.id.clone();
                                    let id_down = item.id.clone();
                                    let id_click = item.id.clone();
                                    let id_attr = item.id.clone();
                                    let item_for_view = item.clone();
                                    let (badge_class, badge_label) = match item.storage_tier {
                                        StorageTier::Original => ("tier-badge original", "Orig"),
                                        StorageTier::StorageSaver => ("tier-badge", "Saver"),
                                        StorageTier::FreeExempt => ("tier-badge free", "Free"),
                                        StorageTier::Unknown => ("tier-badge", "?"),
                                    };

                                    view! {
                                        <div
                                            data-media-id=id_attr
                                            class=move || if selected_ids.get().contains(&id_check) { "gp-tile selected" } else { "gp-tile" }
                                            on:click=move |_| {
                                                if !selected_ids.get().is_empty() {
                                                    set_selected_ids.update(|sel| {
                                                        if !sel.remove(&id_click) {
                                                            sel.insert(id_click.clone());
                                                        }
                                                    });
                                                } else {
                                                    set_lightbox_item.set(Some(item_for_view.clone()));
                                                }
                                            }
                                        >
                                            <button
                                                class="gp-check-btn"
                                                aria-label="Select item"
                                                on:pointerdown=move |ev| {
                                                    ev.stop_propagation();
                                                    let currently_selected = selected_ids.get().contains(&id_down);
                                                    let target = !currently_selected;
                                                    set_drag_mode.set(Some(target));
                                                    set_selected_ids.update(|sel| {
                                                        if target {
                                                            sel.insert(id_down.clone());
                                                        } else {
                                                            sel.remove(&id_down);
                                                        }
                                                    });
                                                }
                                                on:click=move |ev| ev.stop_propagation()
                                            >
                                                "✓"
                                            </button>

                                            <div class="gp-tile-bg">
                                                {match item.thumb_url {
                                                    Some(url) => view! { <img src=url alt=item.filename.clone() /> }.into_any(),
                                                    None => view! {
                                                        <span style="font-size: 11px; font-weight: 600;">
                                                            {if item.media_kind == MediaKind::Video { "▶ VIDEO" } else { "PHOTO" }}
                                                        </span>
                                                        <span style="font-size: 10px; opacity: 0.75; margin-top: 4px; word-break: break-all;">
                                                            {item.filename.clone()}
                                                        </span>
                                                    }.into_any(),
                                                }}
                                            </div>

                                            <span class=badge_class>{badge_label}</span>
                                        </div>
                                    }
                                }).collect_view()}
                            </div>
                        </section>
                    }
                }).collect_view().into_any()
            }}
        </div>
    }
}
