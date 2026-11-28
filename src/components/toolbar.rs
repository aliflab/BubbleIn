use crate::icons::icon;
use crate::store::Store;
use leptos::prelude::*;

#[component]
pub fn Toolbar() -> impl IntoView {
    let store = expect_context::<Store>();
    let no_selection = move || store.selected.with(Vec::is_empty);
    let zoom = move || format!("{}%", (store.vp.get().zoom * 100.0).round());
    view! {
        <div class="toolbar">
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
            <div class="sep"></div>
            <button class="tb" title="Export this board as CSV" on:click=move |_| store.export_csv()>
                {icon("download")}<span class="lbl">"Export CSV"</span>
            </button>
        </div>
    }
}
