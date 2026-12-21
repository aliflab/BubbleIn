use crate::icons::icon;
use crate::store::Store;
use leptos::prelude::*;

#[component]
pub fn Toolbar() -> impl IntoView {
    let store = expect_context::<Store>();
    let file_input = NodeRef::<leptos::html::Input>::new();
    let image_input = NodeRef::<leptos::html::Input>::new();
    let reading = RwSignal::new(false);
    let copied = RwSignal::new(false);
    let choosing = RwSignal::new(false);
    let days = RwSignal::new(7u32);
    let copy_btn = NodeRef::<leptos::html::Button>::new();
    Effect::new(move |_| if let Some(b) = copy_btn.get() { let _ = b.focus(); });
    let share = move || {
        choosing.set(false);
        let days = days.get_untracked();
        let vp = store.vp.get_untracked();
        let Some(board) = store.with_board_untracked(|b| crate::model::Board { viewport: vp, ..b.clone() }) else { return };
        let exp = js_sys::Date::now() + f64::from(days) * 86_400_000.0;
        leptos::task::spawn_local(async move {
            let link = match crate::share::link(&board, exp).await {
                Ok(l) => l,
                Err(msg) => { let _ = window().alert_with_message(&format!("Could not make a share link: {msg}")); return }
            };
            let p = window().navigator().clipboard().write_text(&link);
            if wasm_bindgen_futures::JsFuture::from(p).await.is_ok() {
                copied.set(true);
                set_timeout(move || copied.set(false), std::time::Duration::from_secs(2));
            } else {
                // Clipboard can be blocked (no permission, http page): let the user copy it by hand.
                let _ = window().prompt_with_message_and_default("Copy this link to share the board:", &link);
            }
        });
    };
    let paste = store.paste;
    let no_selection = move || store.selected.with(Vec::is_empty);
    let zoom = move || format!("{}%", (store.vp.get().zoom * 100.0).round());
    view! {
        <div class="toolbar">
            <button class=move || if store.select_mode.get() { "tb icon on" } else { "tb icon" }
                title="Select tool (V): drag a box or click bubbles to select several, then group them"
                aria-pressed=move || store.select_mode.get().to_string()
                on:click=move |_| store.select_mode.set(true)>
                {icon("pointer")}
            </button>
            <button class=move || if store.select_mode.get() { "tb icon" } else { "tb icon on" }
                title="Hand tool (H): drag the canvas to move around"
                aria-pressed=move || (!store.select_mode.get()).to_string()
                on:click=move |_| store.select_mode.set(false)>
                {icon("hand")}
            </button>
            <div class="sep"></div>
            <button class="tb primary" title="Add central node (C)" on:click=move |_| store.add_central(None)>
                {icon("central")}<span class="lbl">"Central"</span>
            </button>
            <button class="tb" title="Add connected node to the selection (Tab)" disabled=no_selection
                on:click=move |_| store.add_connected(None)>
                {icon("branch")}<span class="lbl">"Connected"</span>
            </button>
            <button
                class=move || if store.connect_mode.get() { "tb on" } else { "tb" }
                title="Connect two bubbles (L)"
                on:click=move |_| {
                    let on = !store.connect_mode.get_untracked();
                    store.connect_mode.set(on);
                    store.connect_from.set(if on { store.selected.get_untracked().first().cloned() } else { None });
                }
            >
                {icon("link")}<span class="lbl">"Connect"</span>
            </button>
            <div class="sep"></div>
            <button class="tb icon" title="Zoom out (-)" on:click=move |_| store.zoom_by(1.0 / 1.2)>{icon("minus")}</button>
            <span class="zoom">{zoom}</span>
            <button class="tb icon" title="Zoom in (+)" on:click=move |_| store.zoom_by(1.2)>{icon("plus")}</button>
            <button class="tb icon" title="Fit to screen (F)" on:click=move |_| store.fit_view()>{icon("fit")}</button>
            <button class="tb icon" title="Reset view (0)" on:click=move |_| store.reset_view()>{icon("reset")}</button>
            <button class="tb" title="Add an image and pick notes from its text" disabled=move || reading.get()
                on:click=move |_| if let Some(i) = image_input.get_untracked() { i.click() }>
                {icon("image")}<span class="lbl">{move || if reading.get() { "Reading…" } else { "Image" }}</span>
            </button>
            <input type="file" accept="image/*" style="display:none" node_ref=image_input
                on:change=move |_| {
                    let Some(input) = image_input.get_untracked() else { return };
                    let Some(file) = input.files().and_then(|f| f.get(0)) else { return };
                    input.set_value("");
                    reading.set(true);
                    leptos::task::spawn_local(async move {
                        let res = crate::ocr::read_image(&file).await;
                        reading.set(false);
                        match res {
                            Ok(r) => store.review.set(Some(crate::ocr::Review {
                                name: file.name(),
                                suggestions: crate::ocr::pick_nodes(&r.paras, &r.sparse),
                                thumb: r.thumb,
                            })),
                            Err(msg) => { let _ = window().alert_with_message(&format!("Could not read the image: {msg}")); }
                        }
                    });
                }
            />
            <button class="tb" title="Paste text and pick notes from it" on:click=move |_| paste.set(Some(String::new()))>
                {icon("copy")}<span class="lbl">"Paste text"</span>
            </button>
            <div class="sep"></div>
            <button class="tb" title="Undo the last change (Ctrl+Z)" disabled=move || store.history.with(Vec::is_empty)
                on:click=move |_| store.undo()>
                {icon("undo")}<span class="lbl">"Undo"</span>
            </button>
            <button class="tb" title="Save to this browser (Ctrl+S)" on:click=move |_| store.save_manual()>
                {icon("save")}
                <span class="lbl">{move || match store.saved.get() {
                    Some(true) => "Saved ✓",
                    Some(false) => "Save failed",
                    None => "Save",
                }}</span>
            </button>
            <button class="tb" title="Export this board as CSV" on:click=move |_| store.export_csv()>
                {icon("download")}<span class="lbl">"Export CSV"</span>
            </button>
            <button class="tb" title="Share a read-only link to this board that expires" on:click=move |_| choosing.set(true)>
                {icon("share")}<span class="lbl">{move || if copied.get() { "Link copied ✓" } else { "Share" }}</span>
            </button>
            <button class="tb" title="Import a CSV as a new board" on:click=move |_| {
                if let Some(i) = file_input.get_untracked() { i.click() }
            }>
                {icon("upload")}<span class="lbl">"Import CSV"</span>
            </button>
            <input type="file" accept=".csv,text/csv" style="display:none" node_ref=file_input
                on:change=move |_| {
                    let Some(input) = file_input.get_untracked() else { return };
                    let Some(file) = input.files().and_then(|f| f.get(0)) else { return };
                    input.set_value(""); // allow re-importing the same file
                    leptos::task::spawn_local(async move {
                        let res = match wasm_bindgen_futures::JsFuture::from(file.text()).await {
                            Ok(v) => store.import_csv(&v.as_string().unwrap_or_default()),
                            Err(_) => Err("Could not read the file".into()),
                        };
                        if let Err(msg) = res {
                            let _ = window().alert_with_message(&format!("Import failed: {msg}"));
                        }
                    });
                }
            />
        </div>
        <Show when=move || choosing.get()>
            <div class="modal-backdrop share-modal" on:keydown=move |e| {
                    e.stop_propagation(); // keep board shortcuts (C, Del, …) from acting behind the window
                    if e.key() == "Escape" { choosing.set(false) }
                }
                on:click=move |e| if e.target() == e.current_target() { choosing.set(false) }>
                <div class="modal" role="dialog" aria-modal="true" aria-label="Share board">
                    <div class="panel-title">"Share board"</div>
                    <div class="muted">"Anyone with the link can view this board read-only. They can't edit it, and it isn't added to their boards."</div>
                    <div class="panel-label">"Link expires in"</div>
                    <div class="seg" role="group" aria-label="Link expires in">
                        {[1u32, 3, 7].map(|d| view! {
                            <button class=move || if days.get() == d { "on" } else { "" } aria-pressed=move || (days.get() == d).to_string()
                                on:click=move |_| days.set(d)>{if d == 1 { "1 day".to_string() } else { format!("{d} days") }}</button>
                        }).collect_view()}
                    </div>
                    <div class="modal-actions">
                        <button class="btn" on:click=move |_| choosing.set(false)>"Cancel"</button>
                        <button class="btn primary" node_ref=copy_btn on:click=move |_| share()>{icon("share")}"Copy link"</button>
                    </div>
                </div>
            </div>
        </Show>
    }
}

/// Pop-up where text is pasted; its notes then go to the same review pop-up as an image's.
/// Rendered outside the toolbar's row, which ignores pointer events.
#[component]
pub fn PasteBox() -> impl IntoView {
    let store = expect_context::<Store>();
    let paste = store.paste;
    let paste_open = Memo::new(move |_| paste.with(Option::is_some)); // so typing doesn't re-render the box
    {move || paste_open.get().then(|| {
        let submit = move || {
            let text = paste.get_untracked().unwrap_or_default();
            if text.trim().is_empty() { return }
            paste.set(None);
            store.review.set(Some(crate::ocr::review_from_paste(&text)));
        };
        view! {
            <div class="modal-backdrop" on:keydown=move |e| if e.key() == "Escape" { paste.set(None) }>
                <div class="modal" role="dialog" aria-modal="true" aria-label="Paste text">
                    <div class="panel-title">"Paste text"</div>
                    <div class="muted">"A short first line becomes the central bubble; each list item or paragraph becomes a suggested note."</div>
                    <textarea class="panel-text" rows="12" autofocus aria-label="Text to turn into bubbles"
                        on:input=move |e| paste.set(Some(event_target_value(&e)))></textarea>
                    <div class="modal-actions">
                        <button class="btn" on:click=move |_| paste.set(None)>"Cancel"</button>
                        <button class="btn primary" disabled=move || paste.with(|t| t.as_deref().unwrap_or("").trim().is_empty())
                            on:click=move |_| submit()>"Suggest bubbles"</button>
                    </div>
                </div>
            </div>
        }
    })}
}
