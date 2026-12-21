use crate::components::{canvas::Canvas, ocr_review::OcrReview, panel::Panel, settings::Settings, sidebar::Sidebar, toolbar::{PasteBox, Toolbar}, chat::Chat};
use crate::icons::icon;
use crate::store::Store;
use leptos::{ev, prelude::*};
use std::time::Duration;

#[component]
pub fn App() -> impl IntoView {
    let store = Store::new();
    provide_context(store);
    // Chat sessions and AI keys: used by the chat and the Settings window.
    let chat = RwSignal::new(crate::ai::ChatState::load());
    Effect::new(move |_| chat.with(crate::ai::ChatState::save));
    provide_context(chat);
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

    // Opened from a share link: show the board read-only unless it has expired. The hash is dropped
    // so the address bar doesn't keep the board, so reloading returns to the user's own boards.
    let hash = window().location().hash().unwrap_or_default();
    if hash.starts_with(crate::share::PREFIX) {
        let loc = window().location();
        let clean = format!("{}{}", loc.pathname().unwrap_or_default(), loc.search().unwrap_or_default());
        let _ = window().history().and_then(|h| h.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&clean)));
        leptos::task::spawn_local(async move {
            match crate::share::read(&hash).await {
                Ok((_, Some(exp))) if exp <= js_sys::Date::now() => {
                    let _ = window().alert_with_message(&format!("This share link expired on {}.", date(exp)));
                }
                Ok((b, exp)) => store.open_shared(b, exp),
                Err(msg) => { let _ = window().alert_with_message(&format!("This share link is broken or incomplete ({msg}).")); }
            }
        });
    }

    let wide = window().inner_width().ok().and_then(|w| w.as_f64()).is_none_or(|w| w >= 768.0);
    let open = RwSignal::new(wide);

    let viewing = move || store.shared.with(Option::is_some);
    let banner = move || store.shared.with(|s| s.as_ref().map(|(b, exp)| match exp {
        Some(e) => format!("{} · read-only · link expires {}", b.name, date(*e)),
        None => format!("{} · read-only", b.name),
    }));

    view! {
        <div class=move || match (viewing(), open.get()) { (true, _) => "app read-only", (false, true) => "app sidebar-open", _ => "app" }>
            <Show when=move || !viewing()>
                <Sidebar open />
            </Show>
            <main class="workspace">
                <Canvas />
                <Show when=viewing fallback=move || view! {
                    <div class="topbar">
                    <div class="topleft">
                        <button class="sidebar-toggle" title="Toggle boards" on:click=move |_| open.update(|o| *o = !*o)>
                            {icon("menu")}
                        </button>
                        <button class="sidebar-toggle" title="Settings" aria-label="Settings" on:click=move |_| store.settings_open.set(true)>
                            {icon("gear")}
                        </button>
                    </div>
                    <Toolbar />
                    </div>
                    <Panel />
                    <Chat />
                    <PasteBox />
                    <OcrReview />
                    <Settings />
                }>
                    <div class="topbar">
                        <div class="toolbar shared-bar" role="status">
                            <span>{banner}</span>
                            <button class="tb" title="Fit to screen (F)" on:click=move |_| store.fit_view()>{icon("fit")}</button>
                            <button class="tb" title="Leave this shared board and go to your own boards" on:click=move |_| store.close_shared()>"Close"</button>
                        </div>
                    </div>
                </Show>
            </main>
        </div>
    }
}

/// A local date like "Dec 24, 2026, 3:05 PM" for an expiry in ms since the epoch.
fn date(ms: f64) -> String {
    let opts = js_sys::Object::new();
    let _ = js_sys::Reflect::set(&opts, &"dateStyle".into(), &"medium".into());
    let _ = js_sys::Reflect::set(&opts, &"timeStyle".into(), &"short".into());
    js_sys::Date::new(&ms.into()).to_locale_string("default", &opts).into()
}
