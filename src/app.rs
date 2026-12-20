use crate::components::{canvas::Canvas, ocr_review::OcrReview, panel::Panel, sidebar::Sidebar, toolbar::{PasteBox, Toolbar}, chat::Chat};
use crate::icons::icon;
use crate::store::Store;
use leptos::{ev, prelude::*};
use std::time::Duration;

#[component]
pub fn App() -> impl IntoView {
    let store = Store::new();
    provide_context(store);
    store.track_history();

    // Debounced autosave on any change to boards, viewport or active board.
    let generation = StoredValue::new(0u64);
    Effect::new(move |_| {
        store.boards.track();
        store.vp.track();
        store.active.track();
        generation.update_value(|g| *g += 1);
        let g = generation.get_value();
        set_timeout(move || if generation.get_value() == g { store.save_now(); }, Duration::from_millis(300));
    });
    let _ = window_event_listener(ev::beforeunload, move |_| { store.save_now(); });

    // Opened from a share link: add the board, then drop the hash so a reload doesn't add it again.
    let hash = window().location().hash().unwrap_or_default();
    if hash.starts_with(crate::share::PREFIX) {
        let loc = window().location();
        let clean = format!("{}{}", loc.pathname().unwrap_or_default(), loc.search().unwrap_or_default());
        let _ = window().history().and_then(|h| h.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&clean)));
        leptos::task::spawn_local(async move {
            match crate::share::read(&hash).await {
                Ok(b) => store.add_board(b),
                Err(msg) => { let _ = window().alert_with_message(&format!("This share link is broken or incomplete ({msg}).")); }
            }
        });
    }

    let wide = window().inner_width().ok().and_then(|w| w.as_f64()).is_none_or(|w| w >= 768.0);
    let open = RwSignal::new(wide);

    view! {
        <div class=move || if open.get() { "app sidebar-open" } else { "app" }>
            <Sidebar open />
            <main class="workspace">
                <Canvas />
                <div class="topbar">
                <div class="topleft">
                    <button class="sidebar-toggle" title="Toggle boards" on:click=move |_| open.update(|o| *o = !*o)>
                        {icon("menu")}
                    </button>
                </div>
                <Toolbar />
                </div>
                <Panel />
                <Chat />
                <PasteBox />
                <OcrReview />
            </main>
        </div>
    }
}
