use leptos::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavTab {
    Photos,
    Sync,
    Settings,
    About,
}

impl NavTab {
    pub fn label(self) -> &'static str {
        match self {
            NavTab::Photos => "Photos",
            NavTab::Sync => "Mobile Sync",
            NavTab::Settings => "Settings",
            NavTab::About => "About",
        }
    }
}

fn tab_icon(tab: NavTab) -> impl IntoView {
    match tab {
        NavTab::Photos => view! {
            <svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                <rect x="3" y="3" width="18" height="18" rx="4"/>
                <circle cx="8.5" cy="8.5" r="1.5"/>
                <path d="m21 15-5-5L5 21"/>
            </svg>
        }.into_any(),
        NavTab::Sync => view! {
            <svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                <rect x="5" y="2" width="14" height="20" rx="2"/>
                <path d="M12 18h.01"/>
            </svg>
        }.into_any(),
        NavTab::Settings => view! {
            <svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                <circle cx="12" cy="12" r="3"/>
                <path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/>
            </svg>
        }.into_any(),
        NavTab::About => view! {
            <svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                <circle cx="12" cy="12" r="10"/>
                <path d="M12 16v-4"/>
                <path d="M12 8h.01"/>
            </svg>
        }.into_any(),
    }
}

#[component]
pub fn NavigationShell(
    active_tab: ReadSignal<NavTab>,
    set_active_tab: WriteSignal<NavTab>,
) -> impl IntoView {
    let (expanded, set_expanded) = signal(false);
    let tabs = [NavTab::Photos, NavTab::Sync, NavTab::Settings, NavTab::About];

    view! {
        <>
            <aside class=move || if expanded.get() { "nav-rail expanded" } else { "nav-rail" }>
                <div class="nav-rail-header">
                    <button
                        class="rail-toggle-btn"
                        title="Toggle navigation rail"
                        on:click=move |_| set_expanded.update(|v| *v = !*v)
                    >
                        <svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                            <line x1="3" y1="6" x2="21" y2="6"/>
                            <line x1="3" y1="12" x2="21" y2="12"/>
                            <line x1="3" y1="18" x2="21" y2="18"/>
                        </svg>
                    </button>
                    {move || expanded.get().then(|| view! {
                        <span class="brand-title">"MiragePhotos"</span>
                    })}
                </div>

                <nav class="nav-items">
                    {tabs.into_iter().map(|tab| {
                        view! {
                            <button
                                class=move || if active_tab.get() == tab { "nav-item active" } else { "nav-item" }
                                on:click=move |_| set_active_tab.set(tab)
                            >
                                <span class="nav-item-pill">{tab_icon(tab)}</span>
                                <span class="nav-label">{tab.label()}</span>
                            </button>
                        }
                    }).collect_view()}
                </nav>
            </aside>

            <nav class="mobile-bottom-pill" aria-label="Mobile Navigation">
                {tabs.into_iter().map(|tab| {
                    view! {
                        <button
                            class=move || if active_tab.get() == tab { "mobile-pill-btn active" } else { "mobile-pill-btn" }
                            on:click=move |_| set_active_tab.set(tab)
                        >
                            {tab_icon(tab)}
                            <span>{tab.label()}</span>
                        </button>
                    }
                }).collect_view()}
            </nav>
        </>
    }
}
