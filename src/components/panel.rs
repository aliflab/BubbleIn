use crate::icons::icon;
use crate::components::canvas::open_url;
use crate::model::{frequent_colors, safe_url, Kind, Node};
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
            0 => view! { <BoardPanel /> }.into_any(),
            1 => view! { <NodePanel id=sel[0].clone() /> }.into_any(),
            n => {
                // (group id if one group holds exactly the selection, any selected bubble grouped)
                let ids = sel.clone();
                let info = Memo::new(move |_| store
                    .with_board(|b| {
                        let groups: Vec<_> = b.nodes.iter().filter(|x| sel.contains(&x.id)).map(|x| x.group.clone()).collect();
                        let first = groups.first().cloned().flatten();
                        let whole = first.is_some() && groups.iter().all(|g| *g == first) && b.nodes.iter().filter(|x| x.group == first).count() == sel.len();
                        (first.filter(|_| whole), groups.iter().any(Option::is_some))
                    })
                    .unwrap_or_default());
                let one_group = move || info.with(|i| i.0.is_some());
                let group_color = Signal::derive(move || {
                    let g = info.with(|i| i.0.clone())?;
                    store.with_board(|b| b.group_colors.get(&g).cloned()).flatten()
                });
                let set_group_color = Callback::new(move |c: Option<String>| if let Some(g) = info.with_untracked(|i| i.0.clone()) { store.set_group_color(&g, c) });
                view! {
                    <div class="panel">
                        <div class="panel-title">{move || if one_group() { format!("Group of {n} bubbles") } else { format!("{n} bubbles selected") }}</div>
                        <div class="muted">"Drag any of them to move all · actions apply to all"</div>
                        <div class="seg">
                            <button on:click=move |_| store.set_kind_selected(Kind::Central)>"All central"</button>
                            <button on:click=move |_| store.set_kind_selected(Kind::Connected)>"All connected"</button>
                        </div>
                        <Show when=one_group>
                            <ColorRow label="Group background" current=group_color set=set_group_color />
                        </Show>
                        <NodeColors ids=ids />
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

const SWATCHES: [&str; 10] = [
    "#ffffff", "#fef3c7", "#dcfce7", "#e0f2fe", "#ede9fe", "#fee2e2", "#f59e0b", "#10b981", "#5b5bf0", "#1d2130",
];

/// Bubble fill + text color rows for `ids`; shows the first bubble's colors as current.
#[component]
fn NodeColors(ids: Vec<String>) -> impl IntoView {
    let store = expect_context::<Store>();
    let ids = StoredValue::new(ids);
    let first = move |f: fn(&Node) -> Option<String>| {
        Signal::derive(move || store.with_board(|b| ids.with_value(|ids| b.node(ids.first()?).and_then(f))).flatten())
    };
    let set = move |f: fn(&mut Node, Option<String>)| {
        Callback::new(move |c: Option<String>| ids.with_value(|ids| store.paint(ids, |n| f(n, c.clone()))))
    };
    view! {
        <ColorRow label="Bubble color" current=first(|n| n.color.clone()) set=set(|n, c| n.color = c) />
        <ColorRow label="Text color" current=first(|n| n.text_color.clone()) set=set(|n, c| n.text_color = c) />
    }
}

/// A label, a "default" chip (None), preset swatches, a custom color picker and the user's most used other colors.
#[component]
fn ColorRow(label: &'static str, current: Signal<Option<String>>, set: Callback<Option<String>>) -> impl IntoView {
    let store = expect_context::<Store>();
    let frequent = Memo::new(move |_| store.boards.with(|bs| frequent_colors(bs, &SWATCHES, 5)));
    view! {
        <div class="panel-label">{label}</div>
        <div class="swatches" role="group" aria-label=label>
            <button class=move || if current.with(Option::is_none) { "swatch none on" } else { "swatch none" }
                title="Default" aria-label="Default" on:click=move |_| set.run(None)></button>
            {SWATCHES.iter().map(|&c| view! {
                <button class=move || if current.with(|v| v.as_deref() == Some(c)) { "swatch on" } else { "swatch" }
                    style=format!("background:{c}") title=c aria-label=c on:click=move |_| set.run(Some(c.to_string()))></button>
            }).collect_view()}
            <input type="color" class="swatch custom" title="Custom color" aria-label=format!("Custom {}", label.to_lowercase())
                prop:value=move || current.get().unwrap_or_else(|| "#ffffff".into())
                on:input=move |e| set.run(Some(event_target_value(&e))) />
            <For each=move || frequent.get() key=|c| c.clone() let:c>
                {
                    let (on, pick, title) = (c.clone(), c.clone(), format!("Frequently used: {c}"));
                    view! {
                        <button class=move || if current.with(|v| v.as_ref() == Some(&on)) { "swatch on" } else { "swatch" }
                            style=format!("background:{c}") title=title.clone() aria-label=title on:click=move |_| set.run(Some(pick.clone()))></button>
                    }
                }
            </For>
        </div>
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
    let reach = {
        let id = id.clone();
        Memo::new(move |_| store.with_board(|b| b.reach(&id)).unwrap_or_default())
    };
    let kind = move || node.with(|n| n.as_ref().map_or(Kind::Connected, |n| n.kind));
    let text = move || node.with(|n| n.as_ref().map(|n| n.text.clone()).unwrap_or_default());
    let (id_in, id_blur, id_c, id_k, id_add, id_del, id_split) = (id.clone(), id.clone(), id.clone(), id.clone(), id.clone(), id.clone(), id.clone());
    let url = move || node.with(|n| n.as_ref().and_then(|n| n.url.clone()));
    let bad_url = RwSignal::new(false);
    let id_url = StoredValue::new(id.clone());
    let set_url = move |v: String| {
        let u = safe_url(&v);
        bad_url.set(u.is_none() && !v.trim().is_empty());
        if !bad_url.get_untracked() {
            store.paint(&[id_url.get_value()], |n| n.url = u.clone());
        }
    };

    view! {
        <div class="panel">
            <div class="panel-head">
                <span class=move || if kind() == Kind::Central { "pill central" } else { "pill" }>{move || kind().label()}</span>
            </div>
            {move || {
                let (direct, further) = reach.get();
                view! {
                    <div class="reach-info" title="Nodes: linked directly to this bubble · Subnodes: linked further out · Another central bubble is counted but not looked past">
                        <div><b>{direct}</b><span class="muted">{if direct == 1 { "node" } else { "nodes" }}</span></div>
                        <div><b>{further}</b><span class="muted">{if further == 1 { "subnode" } else { "subnodes" }}</span></div>
                        <div><b>{direct + further}</b><span class="muted">"in total"</span></div>
                    </div>
                }
            }}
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
            <div class="panel-label">"Link"</div>
            <div class="link-row">
                <input class="panel-input" type="url" spellcheck="false" placeholder="https://… (double-click bubble to open)"
                    aria-label="Link" aria-invalid=move || bad_url.get().to_string()
                    prop:value=move || url().unwrap_or_default()
                    on:change=move |e| set_url(event_target_value(&e)) />
                <Show when=move || url().is_some()>
                    <button class="icon-btn" title="Open link" aria-label="Open link" on:click=move |_| if let Some(u) = url() { open_url(&u) }>{icon("link")}</button>
                </Show>
            </div>
            <Show when=move || bad_url.get()>
                <div class="muted link-bad" role="alert">"Use a web address (https://…) or mailto: link."</div>
            </Show>
            <NodeColors ids=vec![id.clone()] />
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

/// Shown when nothing is selected: what the board holds.
#[component]
fn BoardPanel() -> impl IntoView {
    let store = expect_context::<Store>();
    let info = Memo::new(move |_| store.with_board(|b| {
        let central = b.nodes.iter().filter(|n| n.kind == Kind::Central).count();
        (b.name.clone(), central, b.nodes.len() - central, b.edges.len())
    }).unwrap_or_default());
    let stat = move |label: &'static str, f: fn(&(String, usize, usize, usize)) -> usize| view! {
        <div><b>{move || info.with(f)}</b><span class="muted">{label}</span></div>
    };
    view! {
        <div class="panel">
            <div class="panel-title">{move || info.with(|i| i.0.clone())}</div>
            <div class="reach-info four">
                {stat("central", |i| i.1)}
                {stat("branch", |i| i.2)}
                {stat("bubbles", |i| i.1 + i.2)}
                {stat("links", |i| i.3)}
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
