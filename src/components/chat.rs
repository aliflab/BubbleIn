use crate::ai::{self, ChatState, Msg, Provider, Role};
use crate::icons::icon;
use crate::store::Store;
use leptos::{html, prelude::*};

const EXAMPLES: [&str; 3] = [
    "Paste an article, meeting notes or a list here and I'll map it into bubbles",
    "Make every bubble about storage orange and group them",
    "Add three risks connected to the main topic",
];

/// Chat button (bottom right) and the AI chat side panel with saved sessions.
#[component]
pub fn Chat() -> impl IntoView {
    let store = expect_context::<Store>();
    let state = RwSignal::new(ChatState::load());
    Effect::new(move |_| state.with(ChatState::save));
    let open = RwSignal::new(false);
    let show_settings = RwSignal::new(false);
    let busy = RwSignal::new(false);
    let draft = RwSignal::new(String::new());
    let list = NodeRef::<html::Div>::new();

    let active = Memo::new(move |_| state.with(|s| s.active.clone()));
    let messages = Memo::new(move |_| {
        state.with(|s| s.sessions.iter().find(|x| x.id == s.active).map(|x| x.messages.clone()).unwrap_or_default())
    });
    // Keep the newest message in view.
    Effect::new(move |_| {
        messages.track();
        busy.track();
        open.track();
        request_animation_frame(move || if let Some(l) = list.get_untracked() { l.set_scroll_top(l.scroll_height()) });
    });

    let push = move |sid: &str, m: Msg| {
        state.update(|s| {
            if let Some(x) = s.session_mut(sid) {
                if x.messages.is_empty() && m.role == Role::User {
                    x.title = ai::title_from(&m.text);
                }
                x.messages.push(m);
            }
        })
    };

    let send = move || {
        let text = draft.get_untracked().trim().to_string();
        if text.is_empty() || busy.get_untracked() {
            return;
        }
        let settings = state.with_untracked(|s| s.settings.clone());
        if settings.key().is_empty() {
            show_settings.set(true);
            return;
        }
        let sid = active.get_untracked();
        push(&sid, Msg { role: Role::User, text, summary: None, undoable: false });
        draft.set(String::new());
        let history = state.with_untracked(|s| s.sessions.iter().find(|x| x.id == sid).map(|x| x.messages.clone()).unwrap_or_default());
        let system = store.with_board_untracked(ai::system_prompt).unwrap_or_default();
        let (url, headers, body) = ai::build_request(&settings, &system, &history);
        busy.set(true);
        leptos::task::spawn_local(async move {
            let res = ai::send(&url, &headers, &body).await.and_then(|b| ai::parse_reply(&b));
            busy.set(false);
            match res {
                Ok(r) => {
                    let summary = (!r.ops.is_empty()).then(|| store.apply_ops(&r.ops));
                    let undoable = summary.as_ref().is_some_and(|s| s.changed());
                    let mut line = summary.map(|s| s.to_string());
                    if r.unreadable > 0 {
                        let note = format!("{} unreadable change(s) ignored", r.unreadable);
                        line = Some(line.map_or(note.clone(), |l| format!("{l} · {note}")));
                    }
                    let text = if r.text.is_empty() { "Done.".to_string() } else { r.text };
                    push(&sid, Msg { role: Role::Assistant, text, summary: line, undoable });
                }
                Err(e) => push(&sid, Msg { role: Role::Error, text: e, summary: None, undoable: false }),
            }
        });
    };

    let undo_last = move || {
        store.undo();
        let sid = active.get_untracked();
        state.update(|s| {
            if let Some(m) = s.session_mut(&sid).and_then(|x| x.messages.last_mut()) {
                m.undoable = false;
                m.summary = m.summary.take().map(|t| format!("{t} · undone"));
            }
        });
    };

    let message_list = move || {
        let msgs = messages.get();
        if msgs.is_empty() {
            return view! {
                <div class="chat-empty">
                    <b>"Ask AI to build or change this board"</b>
                    {EXAMPLES.iter().map(|&e| view! {
                        <button class="chat-example" on:click=move |_| draft.set(if e.starts_with("Paste") { String::new() } else { e.to_string() })>{e}</button>
                    }).collect_view()}
                </div>
            }
            .into_any();
        }
        let last = msgs.len() - 1;
        msgs.into_iter()
            .enumerate()
            .map(|(i, m)| {
                let class = match m.role {
                    Role::User => "msg user",
                    Role::Assistant => "msg assistant",
                    Role::Error => "msg error",
                };
                let undo = (i == last && m.undoable).then(|| view! { <button class="link" on:click=move |_| undo_last()>"Undo"</button> });
                view! {
                    <div class=class>
                        <div class="msg-text">{m.text}</div>
                        {m.summary.map(|s| view! { <div class="msg-summary">{s}" "{undo}</div> })}
                    </div>
                }
            })
            .collect_view()
            .into_any()
    };

    view! {
        <Show when=move || !open.get()>
            <button class="chat-fab" title="AI chat" aria-label="Open AI chat" on:click=move |_| open.set(true)>{icon("chat")}</button>
        </Show>
        <Show when=move || open.get()>
            <aside class="chat-panel" aria-label="AI chat">
                <div class="chat-head">
                    <select class="panel-input chat-sessions" aria-label="Chat session"
                        on:change=move |e| { let v = event_target_value(&e); state.update(|s| s.active = v); show_settings.set(false) }>
                        {move || state.with(|s| s.sessions.iter().map(|x| {
                            let sel = x.id == s.active;
                            view! { <option value=x.id.clone() selected=sel>{x.title.clone()}</option> }
                        }).collect_view())}
                    </select>
                    <button class="icon-btn" title="New chat" aria-label="New chat"
                        on:click=move |_| { state.update(ChatState::new_session); show_settings.set(false) }>{icon("plus")}</button>
                    <button class="icon-btn danger" title="Delete this chat" aria-label="Delete this chat"
                        on:click=move |_| state.update(|s| { let a = s.active.clone(); s.delete_session(&a) })>{icon("trash")}</button>
                    <button class=move || if show_settings.get() { "icon-btn on" } else { "icon-btn" } title="AI provider and key" aria-label="AI settings"
                        on:click=move |_| show_settings.update(|v| *v = !*v)>{icon("gear")}</button>
                    <button class="icon-btn" title="Close" aria-label="Close chat" on:click=move |_| open.set(false)>{icon("x")}</button>
                </div>
                <Show when=move || show_settings.get() || state.with(|s| s.settings.key().is_empty())>
                    <ChatSettings state on_done=Callback::new(move |_| show_settings.set(false)) />
                </Show>
                <div class="chat-list" node_ref=list>
                    {message_list}
                    <Show when=move || busy.get()>
                        <div class="msg assistant thinking">"Thinking…"</div>
                    </Show>
                </div>
                <div class="chat-input">
                    <div class="composer">
                        <textarea class="composer-text" rows="1" aria-label="Message"
                            placeholder="Paste text or describe a change…"
                            prop:value=move || draft.get()
                            on:input=move |e| draft.set(event_target_value(&e))
                            on:keydown=move |e: web_sys::KeyboardEvent| if e.key() == "Enter" && !e.shift_key() { e.prevent_default(); send() }></textarea>
                        <button class=move || if busy.get() { "send-btn busy" } else { "send-btn" }
                            title="Send (Enter)" aria-label="Send"
                            disabled=move || busy.get() || draft.with(|d| d.trim().is_empty()) on:click=move |_| send()>{icon("send")}</button>
                    </div>
                    <div class="composer-hint">
                        <span><kbd>"Enter"</kbd>" send · "<kbd>"Shift+Enter"</kbd>" new line"</span>
                        <span>{move || state.with(|s| s.settings.provider.label())}</span>
                    </div>
                </div>
            </aside>
        </Show>
    }
}

#[component]
fn ChatSettings(state: RwSignal<ChatState>, on_done: Callback<()>) -> impl IntoView {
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
        <div class="chat-settings">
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
            <div class="chat-settings-actions">
                <button class="btn" disabled=move || testing.get() || settings.with(|s| s.key().is_empty())
                    title="Send a tiny request to check the key, model and connection" on:click=move |_| run_test()>
                    {move || if testing.get() { "Testing…" } else { "Test key" }}
                </button>
                <button class="btn primary" disabled=move || settings.with(|s| s.key().is_empty()) on:click=move |_| on_done.run(())>"Done"</button>
            </div>
        </div>
    }
}
