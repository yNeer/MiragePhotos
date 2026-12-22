use gphotos_core::DISCLAIMER_TEXT;
use leptos::prelude::*;

#[component]
pub fn DisclaimerGate(
    on_accept: Callback<()>,
    busy: ReadSignal<bool>,
    error: ReadSignal<Option<String>>,
) -> impl IntoView {
    view! {
        <div class="disclaimer-overlay" role="dialog" aria-modal="true" aria-labelledby="disclaimer-heading">
            <div class="disclaimer-modal">
                <span class="disclaimer-badge">
                    "Personal Use & Account Safety Notice"
                </span>
                <div>
                    <h1 id="disclaimer-heading" class="page-title">"Before You Continue"</h1>
                    <p class="page-subtitle">
                        "Please review and accept this notice to unlock the isolated Google Photos workspace."
                    </p>
                </div>

                <blockquote class="disclaimer-quote">
                    {DISCLAIMER_TEXT}
                </blockquote>

                {move || error.get().map(|err| view! {
                    <div class="error-banner">{err}</div>
                })}

                <div class="btn-row" style="justify-content: flex-end;">
                    <button
                        class="m3-btn filled"
                        disabled=move || busy.get()
                        on:click=move |_| on_accept.run(())
                    >
                        {move || if busy.get() { "Saving..." } else { "I Understand & Accept" }}
                    </button>
                </div>
            </div>
        </div>
    }
}
