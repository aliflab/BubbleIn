use crate::icons::icon;
use crate::store::Store;
use leptos::{html, prelude::*};
use web_sys::KeyboardEvent;

#[component]
pub fn Sidebar(open: RwSignal<bool>) -> impl IntoView {
    let store = expect_context::<Store>();
    let renaming = RwSignal::new(None::<String>);
    let rows = Memo::new(move |_| {
        store.boards.with(|bs| bs.iter().map(|b| (b.id.clone(), b.name.clone(), b.nodes.len())).collect::<Vec<_>>())
    });
    let narrow = || window().inner_width().ok().and_then(|w| w.as_f64()).is_some_and(|w| w < 768.0);

    view! {
        <aside class="sidebar">
            <div class="brand">
                <svg class="logo" viewBox="0 0 32 32" width="28" height="28">
                    <line x1="11" y1="17" x2="23" y2="9" stroke="#a5a8ff" stroke-width="2"></line>
                    <line x1="11" y1="17" x2="22" y2="25" stroke="#a5a8ff" stroke-width="2"></line>
                    <circle cx="11" cy="17" r="8" fill="url(#lg)"></circle>
                    <circle cx="24" cy="8.5" r="4.5" fill="#fff" stroke="#6d6af5" stroke-width="2"></circle>
                    <circle cx="23" cy="25" r="4" fill="#fff" stroke="#6d6af5" stroke-width="2"></circle>
                    <defs>
                        <linearGradient id="lg" x1="0" y1="0" x2="1" y2="1">
                            <stop offset="0" stop-color="#5b5bf0"></stop>
                            <stop offset="1" stop-color="#8b5cf6"></stop>
                        </linearGradient>
                    </defs>
                </svg>
                <span>"BubbleIn"</span>
            </div>
            <div class="side-label">"Boards"</div>
            <div class="boards">
                <For
                    each=move || rows.get()
                    key=|r| r.clone()
                    children=move |(id, name, count)| {
                        let (id_click, id_cls, id_ren, id_ren2, id_dup, id_del) =
                            (id.clone(), id.clone(), id.clone(), id.clone(), id.clone(), id.clone());
                        let name_del = name.clone();
                        view! {
                            <div
                                class=move || if store.active.get() == id_cls { "board-row active" } else { "board-row" }
                                on:click=move |_| {
                                    store.switch_board(id_click.clone());
                                    if narrow() { open.set(false); }
                                }
                                on:dblclick=move |_| renaming.set(Some(id_ren.clone()))
                            >
                                <span class="board-dot"></span>
                                {move || if renaming.get().as_deref() == Some(id.as_str()) {
                                    view! { <RenameInput id=id.clone() initial=name.clone() renaming /> }.into_any()
                                } else {
                                    view! { <span class="name" title=name.clone()>{name.clone()}</span> }.into_any()
                                }}
                                <span class="count">{count}</span>
                                <div class="row-actions" on:click=|ev| ev.stop_propagation()>
                                    <button class="icon-btn" title="Rename" on:click=move |_| renaming.set(Some(id_ren2.clone()))>
                                        {icon("edit")}
                                    </button>
                                    <button class="icon-btn" title="Duplicate" on:click=move |_| store.duplicate_board(&id_dup)>
                                        {icon("copy")}
                                    </button>
                                    <button class="icon-btn danger" title="Delete" on:click=move |_| {
                                        let msg = format!("Delete board \"{name_del}\" and all its bubbles? This cannot be undone.");
                                        if window().confirm_with_message(&msg).unwrap_or(false) {
                                            store.delete_board(&id_del);
                                        }
                                    }>
                                        {icon("trash")}
                                    </button>
                                </div>
                            </div>
                        }
                    }
                />
            </div>
            <button class="new-board" on:click=move |_| {
                let id = store.create_board("Untitled board");
                renaming.set(Some(id));
            }>
                {icon("plus")} "New board"
            </button>
            <button class="clear-data" title="Delete every board, chat, saved API key and cached file in this browser" on:click=move |_| {
                let msg = "Delete ALL boards, AI chats and saved API keys, and clear the cache, in this browser? This cannot be undone. Export any board you want to keep as CSV first.";
                if window().confirm_with_message(msg).unwrap_or(false) {
                    crate::storage::clear_all();
                    leptos::task::spawn_local(async {
                        crate::ocr::clear_cache().await;
                        let _ = window().location().reload();
                    });
                }
            }>
                {icon("trash")} "Clear all data"
            </button>
        </aside>
    }
}

#[component]
fn RenameInput(id: String, initial: String, renaming: RwSignal<Option<String>>) -> impl IntoView {
    let store = expect_context::<Store>();
    let input = NodeRef::<html::Input>::new();
    let done = StoredValue::new(false);
    Effect::new(move |_| {
        if input.get().is_some() {
            request_animation_frame(move || {
                if let Some(i) = input.get_untracked() {
                    let _ = i.focus();
                    i.select();
                }
            });
        }
    });
    let commit = move || {
        if done.get_value() {
            return;
        }
        done.set_value(true);
        if let Some(i) = input.get_untracked() {
            store.rename_board(&id, &i.value());
        }
        renaming.set(None);
    };
    let commit2 = commit.clone();
    view! {
        <input
            class="rename"
            node_ref=input
            prop:value=initial
            on:click=|ev| ev.stop_propagation()
            on:dblclick=|ev| ev.stop_propagation()
            on:keydown=move |ev: KeyboardEvent| match ev.key().as_str() {
                "Enter" => commit(),
                "Escape" => { done.set_value(true); renaming.set(None); }
                _ => {}
            }
            on:blur=move |_| commit2()
        />
    }
}
