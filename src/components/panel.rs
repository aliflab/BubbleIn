use crate::icons::icon;
use crate::model::Kind;
use crate::store::Store;
use leptos::prelude::*;

/// Compact properties panel for the current selection.
#[component]
pub fn Panel() -> impl IntoView {
    let store = expect_context::<Store>();
    move || {
        if let Some(e) = store.sel_edge.get() {
            return view! { <EdgePanel id=e /> }.into_any();
        }
        let sel = store.selected.get();
        match sel.len() {
            0 => ().into_any(),
            1 => view! { <NodePanel id=sel[0].clone() /> }.into_any(),
            n => {
                // (one group holding exactly the selection, any selected bubble grouped)
                let info = Memo::new(move |_| store
                    .with_board(|b| {
                        let groups: Vec<_> = b.nodes.iter().filter(|x| sel.contains(&x.id)).map(|x| x.group.clone()).collect();
                        let first = groups.first().cloned().flatten();
                        let whole = first.is_some() && groups.iter().all(|g| *g == first) && b.nodes.iter().filter(|x| x.group == first).count() == sel.len();
                        (whole, groups.iter().any(Option::is_some))
                    })
                    .unwrap_or_default());
                let one_group = move || info.get().0;
                view! {
                    <div class="panel">
                        <div class="panel-title">{move || if one_group() { format!("Group of {n} bubbles") } else { format!("{n} bubbles selected") }}</div>
                        <div class="muted">"Drag any of them to move all · actions apply to all"</div>
                        <div class="seg">
                            <button on:click=move |_| store.set_kind_selected(Kind::Central)>"All central"</button>
                            <button on:click=move |_| store.set_kind_selected(Kind::Connected)>"All connected"</button>
                        </div>
                        <div class="panel-actions">
                            <Show when=move || !one_group()>
                                <button class="btn" title="Ctrl+G" on:click=move |_| store.group_selected(true)>{icon("central")}"Group"</button>
                            </Show>
                            <Show when=move || info.get().1>
                                <button class="btn" title="Ctrl+Shift+G" on:click=move |_| store.group_selected(false)>"Ungroup"</button>
                            </Show>
                            <button class="btn danger" on:click=move |_| store.delete_selected()>{icon("trash")}"Delete"</button>
                        </div>
                    </div>
                }
                .into_any()
            }
        }
    }
}

#[component]
fn NodePanel(id: String) -> impl IntoView {
    let store = expect_context::<Store>();
    let node = {
        let id = id.clone();
        Memo::new(move |_| store.with_board(|b| b.node(&id).cloned()).flatten())
    };
    let neighbors = {
        let id = id.clone();
        Memo::new(move |_| {
            store
                .with_board(|b| {
                    b.neighbors(&id).filter_map(|n| b.node(n)).map(|n| (n.id.clone(), n.text.clone(), n.kind)).collect::<Vec<_>>()
                })
                .unwrap_or_default()
        })
    };
    let kind = move || node.with(|n| n.as_ref().map_or(Kind::Connected, |n| n.kind));
    let text = move || node.with(|n| n.as_ref().map(|n| n.text.clone()).unwrap_or_default());
    let (id_in, id_blur, id_c, id_k, id_add, id_del, id_split) = (id.clone(), id.clone(), id.clone(), id.clone(), id.clone(), id.clone(), id.clone());

    view! {
        <div class="panel">
            <div class="panel-head">
                <span class=move || if kind() == Kind::Central { "pill central" } else { "pill" }>{move || kind().label()}</span>
                <span class="muted">{move || match neighbors.with(Vec::len) { 1 => "1 connection".to_string(), n => format!("{n} connections") }}</span>
            </div>
            <textarea
                class="panel-text"
                rows="3"
                prop:value=text
                on:input=move |ev| store.set_text(&id_in, event_target_value(&ev))
                on:blur=move |_| if text().trim().is_empty() { store.set_text(&id_blur, "Untitled".into()) }
            ></textarea>
            <div class="seg">
                <button class=move || if kind() == Kind::Central { "on" } else { "" } on:click=move |_| store.set_kind(&id_c, Kind::Central)>"Central"</button>
                <button class=move || if kind() == Kind::Connected { "on" } else { "" } on:click=move |_| store.set_kind(&id_k, Kind::Connected)>"Connected"</button>
            </div>
            <Show when=move || !neighbors.with(Vec::is_empty)>
                <div class="panel-label">"Connected to"</div>
                <div class="chips">
                    <For
                        each=move || neighbors.get()
                        key=|n| n.clone()
                        children=move |(nid, t, k)| view! {
                            <button class=if k == Kind::Central { "chip central" } else { "chip" } on:click=move |_| store.select_one(nid.clone())>
                                {t}
                            </button>
                        }
                    />
                </div>
            </Show>
            <div class="panel-actions">
                <button class="btn" on:click=move |_| store.add_connected(Some(id_add.clone()))>{icon("plus")}"Add connected"</button>
                <Show when=move || text().trim().contains('\n')>
                    <button class="btn" title="One bubble per paragraph (or per line), each keeping these links"
                        on:click={let id = id_split.clone(); move |_| store.split_node(&id)}>{icon("swap")}"Split"</button>
                </Show>
                <button class="btn danger" on:click=move |_| store.delete_nodes(&[id_del.clone()])>{icon("trash")}"Delete"</button>
            </div>
        </div>
    }
}

#[component]
fn EdgePanel(id: String) -> impl IntoView {
    let store = expect_context::<Store>();
    let info = {
        let id = id.clone();
        Memo::new(move |_| {
            store
                .with_board(|b| {
                    let e = b.edges.iter().find(|e| e.id == id)?;
                    let name = |n: &str| b.node(n).map(|n| n.text.clone()).unwrap_or_default();
                    Some((name(&e.a), name(&e.b), e.label.clone()))
                })
                .flatten()
        })
    };
    let part = move |i: usize| move || info.with(|x| x.as_ref().map(|x| [&x.0, &x.1, &x.2][i].clone()).unwrap_or_default());
    let (id_in, id_del) = (id.clone(), id.clone());
    view! {
        <div class="panel">
            <div class="panel-title">"Connection"</div>
            <div class="edge-ends"><span>{part(0)}</span><b>"↔"</b><span>{part(1)}</span></div>
            <div class="panel-label">"Relationship label"</div>
            <input
                class="panel-input"
                placeholder="e.g. uses, owns, part of"
                prop:value=part(2)
                on:input=move |ev| store.set_edge_label(&id_in, event_target_value(&ev))
            />
            <div class="panel-actions">
                <button class="btn danger" on:click=move |_| store.disconnect(&id_del)>{icon("trash")}"Disconnect"</button>
            </div>
        </div>
    }
}
