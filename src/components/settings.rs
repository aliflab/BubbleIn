use crate::ai::{self, ChatState, Msg, Provider, Role};
use crate::icons::icon;
use crate::store::Store;
use leptos::prelude::*;

/// Settings window (gear button): AI provider and key, and clearing everything saved in this browser.
#[component]
pub fn Settings() -> impl IntoView {
    let store = expect_context::<Store>();
    let state = expect_context::<RwSignal<ChatState>>();
    let open = store.settings_open;
    let close = Callback::new(move |_| open.set(false));
    let clear_all = move |_| {
        let msg = "Delete ALL boards, AI chats and saved API keys, and clear the cache, in this browser? This cannot be undone. Export any board you want to keep as CSV first.";
        if window().confirm_with_message(msg).unwrap_or(false) {
            crate::storage::clear_all();
            leptos::task::spawn_local(async {
                crate::ocr::clear_cache().await;
                let _ = window().location().reload();
            });
        }
    };
    view! {
        <Show when=move || open.get()>
            <div class="modal-backdrop" on:keydown=move |e| {
                    e.stop_propagation(); // keep board shortcuts from acting behind the window
                    if e.key() == "Escape" { open.set(false) }
                }
                on:click=move |e| if e.target() == e.current_target() { open.set(false) }>
                <div class="modal settings" role="dialog" aria-modal="true" aria-label="Settings">
                    <div class="modal-head">
                        <div class="panel-title">"Settings"</div>
                        <button class="icon-btn settings-close" title="Close" aria-label="Close settings" on:click=move |_| open.set(false)>{icon("x")}</button>
                    </div>
                    <h3 class="settings-h">"AI chat"</h3>
                    <AiSettings state on_done=close />
                    <h3 class="settings-h">"Data"</h3>
                    <div class="settings-section">
                        <div class="muted chat-note">"Boards, chats and keys are saved only in this browser, for this web address."</div>
                        <button class="btn danger" title="Delete every board, chat, saved API key and cached file in this browser" on:click=clear_all>
                            {icon("trash")}"Clear all data"
                        </button>
                    </div>
                </div>
            </div>
        </Show>
    }
}

#[component]
fn AiSettings(state: RwSignal<ChatState>, on_done: Callback<()>) -> impl IntoView {
    let provider = move || state.with(|s| s.settings.provider);
    // Result of the last key test; cleared whenever provider, key or model changes.
    let test = RwSignal::new(None::<Result<String, String>>);
    let testing = RwSignal::new(false);
    let settings = Memo::new(move |_| state.with(|s| s.settings.clone()));
    Effect::new(move |_| {
        settings.track();
        test.set(None);
    });
    let run_test = move || {
        let s = settings.get_untracked();
        if s.key().is_empty() || testing.get_untracked() {
            return;
        }
        let ping = [Msg { role: Role::User, text: "ping".into(), summary: None, undoable: false }];
        let (url, headers, body) = ai::build_request(&s, r#"Connection test. Answer with the JSON {"reply":"ok","ops":[]}."#, &ping);
        testing.set(true);
        leptos::task::spawn_local(async move {
            let res = ai::send(&url, &headers, &body).await.and_then(|b| ai::parse_reply(&b));
            testing.set(false);
            // Ignore a result for settings that changed while the test ran.
            if settings.get_untracked() == s {
                test.set(Some(res.map(|_| format!("Key works with {}", s.model()))));
            }
        });
    };
    view! {
        <div class="settings-section">
            <div class="panel-label">"Provider"</div>
            <select class="panel-input" aria-label="AI provider"
                on:change=move |e| { let p = Provider::from_id(&event_target_value(&e)); state.update(|s| s.settings.provider = p) }>
                {Provider::ALL.into_iter().map(|p| view! { <option value=p.id() selected=move || provider() == p>{p.label()}</option> }).collect_view()}
            </select>
            <div class="panel-label">"API key"</div>
            <input class="panel-input" type="password" autocomplete="off" spellcheck="false" placeholder="Paste your API key" aria-label="API key"
                prop:value=move || state.with(|s| s.settings.keys.get(&s.settings.provider).cloned().unwrap_or_default())
                on:input=move |e| { let v = event_target_value(&e); state.update(|s| { let p = s.settings.provider; s.settings.keys.insert(p, v); }) } />
            <div class="panel-label">"Model"</div>
            <input class="panel-input" spellcheck="false" aria-label="Model" placeholder=move || provider().default_model()
                prop:value=move || state.with(|s| s.settings.models.get(&s.settings.provider).cloned().unwrap_or_default())
                on:input=move |e| { let v = event_target_value(&e); state.update(|s| { let p = s.settings.provider; s.settings.models.insert(p, v); }) } />
            <div class="muted chat-note">
                "Your key is saved only in this browser and sent only to " {move || provider().label()} ". "
                <a href=move || provider().key_url() target="_blank" rel="noopener noreferrer">"Get a key"</a>
            </div>
            {move || test.get().map(|r| match r {
                Ok(m) => view! { <div class="key-test ok" role="status">"✓ "{m}</div> }.into_any(),
                Err(e) => view! { <div class="key-test fail" role="alert">"✕ "{e}</div> }.into_any(),
            })}
            <div class="settings-actions">
                <button class="btn" disabled=move || testing.get() || settings.with(|s| s.key().is_empty())
                    title="Send a tiny request to check the key, model and connection" on:click=move |_| run_test()>
                    {move || if testing.get() { "Testing…" } else { "Test key" }}
                </button>
                <button class="btn primary" on:click=move |_| on_done.run(())>"Done"</button>
            </div>
        </div>
    }
}
