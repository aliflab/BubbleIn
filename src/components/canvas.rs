use crate::icons::icon;
use crate::model::{Kind, Viewport};
use crate::store::Store;
use leptos::{ev, html, prelude::*};
use wasm_bindgen::{closure::Closure, JsCast};
use web_sys::{KeyboardEvent, PointerEvent, WheelEvent};

#[derive(Clone)]
enum Drag {
    None,
    Pan { sx: f64, sy: f64, vx: f64, vy: f64, moved: bool },
    Nodes { sx: f64, sy: f64, origin: Vec<(String, f64, f64)>, moved: bool, hit: String, additive: bool },
    Marquee { sx: f64, sy: f64, additive: bool },
    Link { from: String },
}

type NodeCb = Callback<(PointerEvent, String)>;

const DRAG_THRESHOLD: f64 = 3.0;
const DOUBLE_CLICK_MS: f64 = 350.0;

#[component]
pub fn Canvas() -> impl IntoView {
    let store = expect_context::<Store>();
    let el = store.canvas;
    let drag = StoredValue::new(Drag::None);
    let marquee = RwSignal::new(None::<(f64, f64, f64, f64)>);
    let link = RwSignal::new(None::<(String, f64, f64)>);
    let last_click = StoredValue::new((String::new(), 0.0f64));

    let rel = move |ev: &PointerEvent| -> (f64, f64) {
        el.get_untracked()
            .map(|e| {
                let r = e.get_bounding_client_rect();
                (ev.client_x() as f64 - r.left(), ev.client_y() as f64 - r.top())
            })
            .unwrap_or_default()
    };
    let capture = move |ev: &PointerEvent| {
        if let Some(e) = el.get_untracked() {
            let _ = e.set_pointer_capture(ev.pointer_id());
        }
    };
    // Manual double-click detection: pointer capture redirects native dblclick targets.
    let is_double = move |key: &str| -> bool {
        let t = js_sys::Date::now();
        let dbl = last_click.with_value(|(k, lt)| k == key && t - lt < DOUBLE_CLICK_MS);
        last_click.set_value(if dbl { (String::new(), 0.0) } else { (key.to_string(), t) });
        dbl
    };

    let on_node_down: NodeCb = Callback::new(move |(ev, id): (PointerEvent, String)| {
        if ev.button() != 0 {
            return;
        }
        ev.stop_propagation();
        if store.connect_mode.get_untracked() {
            match store.connect_from.get_untracked() {
                None => store.connect_from.set(Some(id)),
                Some(from) if from != id => {
                    store.connect(&from, &id);
                    store.connect_from.set(None);
                    store.connect_mode.set(false);
                    store.select_one(id);
                }
                _ => {}
            }
            return;
        }
        let additive = store.select_mode.get_untracked() || ev.shift_key() || ev.ctrl_key() || ev.meta_key();
        let group = store.with_groups(&[id.clone()]);
        store.sel_edge.set(None);
        if additive {
            store.selected.update(|s| if s.contains(&id) {
                s.retain(|x| !group.contains(x));
            } else {
                group.iter().for_each(|g| if !s.contains(g) { s.push(g.clone()) });
            });
        } else if !store.selected.get_untracked().contains(&id) {
            store.selected.set(group);
        }
        let sel = store.selected.get_untracked();
        let origin = store
            .with_board_untracked(|b| {
                b.nodes.iter().filter(|n| sel.contains(&n.id)).map(|n| (n.id.clone(), n.x, n.y)).collect()
            })
            .unwrap_or_default();
        let (sx, sy) = rel(&ev);
        drag.set_value(Drag::Nodes { sx, sy, origin, moved: false, hit: id, additive });
        capture(&ev);
    });

    let on_handle_down: NodeCb = Callback::new(move |(ev, id): (PointerEvent, String)| {
        if ev.button() != 0 {
            return;
        }
        ev.stop_propagation();
        let (sx, sy) = rel(&ev);
        let (wx, wy) = store.screen_to_world(sx, sy);
        drag.set_value(Drag::Link { from: id.clone() });
        link.set(Some((id, wx, wy)));
        capture(&ev);
    });

    let on_bg_down = move |ev: PointerEvent| {
        if ev.button() != 0 && ev.button() != 1 {
            return;
        }
        let (sx, sy) = rel(&ev);
        if (ev.shift_key() || store.select_mode.get_untracked()) && ev.button() == 0 {
            drag.set_value(Drag::Marquee { sx, sy, additive: ev.shift_key() });
            marquee.set(Some((sx, sy, sx, sy)));
        } else {
            let v = store.vp.get_untracked();
            drag.set_value(Drag::Pan { sx, sy, vx: v.x, vy: v.y, moved: false });
        }
        capture(&ev);
    };

    let on_move = move |ev: PointerEvent| {
        let (x, y) = rel(&ev);
        drag.update_value(|d| match d {
            Drag::None => {}
            Drag::Pan { sx, sy, vx, vy, moved } => {
                if (x - *sx).abs() + (y - *sy).abs() > DRAG_THRESHOLD {
                    *moved = true;
                }
                let zoom = store.vp.get_untracked().zoom;
                store.vp.set(Viewport { x: *vx + x - *sx, y: *vy + y - *sy, zoom });
            }
            Drag::Nodes { sx, sy, origin, moved, .. } => {
                if !*moved && (x - *sx).abs() + (y - *sy).abs() > DRAG_THRESHOLD {
                    *moved = true;
                }
                if *moved && !store.read_only() {
                    let z = store.vp.get_untracked().zoom;
                    let (dx, dy) = ((x - *sx) / z, (y - *sy) / z);
                    store.update_board(|b| {
                        for (id, ox, oy) in origin.iter() {
                            if let Some(n) = b.node_mut(id) {
                                n.x = ox + dx;
                                n.y = oy + dy;
                            }
                        }
                    });
                    // Bubble under the pointer (not one being dragged) becomes the merge target.
                    let (wx, wy) = store.screen_to_world(x, y);
                    let ids: Vec<String> = origin.iter().map(|o| o.0.clone()).collect();
                    let target = store.node_at(wx, wy, &ids);
                    if store.merge_target.with_untracked(|t| *t != target) {
                        store.merge_target.set(target);
                    }
                }
            }
            Drag::Marquee { sx, sy, .. } => marquee.set(Some((*sx, *sy, x, y))),
            Drag::Link { .. } => {
                let (wx, wy) = store.screen_to_world(x, y);
                link.update(|l| if let Some(l) = l { l.1 = wx; l.2 = wy; });
            }
        });
    };

    let on_up = move |ev: PointerEvent| {
        let (x, y) = rel(&ev);
        let d = drag.get_value();
        drag.set_value(Drag::None);
        match d {
            Drag::Pan { moved: false, .. } if ev.button() == 0 => {
                store.clear_selection();
                store.connect_from.set(None);
                if is_double("__canvas") {
                    store.add_central(Some(store.screen_to_world(x, y)));
                }
            }
            Drag::Nodes { moved: true, origin, .. } => {
                if let Some(target) = store.merge_target.get_untracked() {
                    store.merge_target.set(None);
                    let ids: Vec<String> = origin.into_iter().map(|o| o.0).collect();
                    store.merge_nodes(&target, &ids);
                }
            }
            Drag::Nodes { moved: false, hit, additive, .. } => {
                if !additive {
                    store.selected.set(store.with_groups(&[hit.clone()]));
                    if is_double(&hit) {
                        match store.with_board_untracked(|b| b.node(&hit).and_then(|n| n.url.clone())).flatten() {
                            Some(url) => open_url(&url),
                            None if !store.read_only() => store.editing.set(Some(hit)),
                            None => {}
                        }
                    }
                }
            }
            Drag::Marquee { sx, sy, additive } => {
                let (x0, y0) = store.screen_to_world(sx.min(x), sy.min(y));
                let (x1, y1) = store.screen_to_world(sx.max(x), sy.max(y));
                let ids: Vec<String> = store
                    .with_board_untracked(|b| {
                        b.nodes
                            .iter()
                            .filter(|n| n.x >= x0 && n.x <= x1 && n.y >= y0 && n.y <= y1)
                            .map(|n| n.id.clone())
                            .collect()
                    })
                    .unwrap_or_default();
                let ids = store.with_groups(&ids);
                store.sel_edge.set(None);
                if additive {
                    store.selected.update(|s| ids.into_iter().for_each(|id| if !s.contains(&id) { s.push(id) }));
                } else {
                    store.selected.set(ids);
                }
                marquee.set(None);
            }
            Drag::Link { from } => {
                let (wx, wy) = store.screen_to_world(x, y);
                if let Some(target) = store.node_at(wx, wy, &[]) {
                    store.connect(&from, &target);
                }
                link.set(None);
            }
            _ => {}
        }
    };

    let on_cancel = move |_: PointerEvent| {
        drag.set_value(Drag::None);
        marquee.set(None);
        link.set(None);
        store.merge_target.set(None);
    };

    // Wheel zoom needs a non-passive listener so preventDefault works.
    Effect::new(move |_| {
        let Some(e) = el.get() else { return };
        let target = e.clone();
        let cb = Closure::<dyn FnMut(WheelEvent)>::new(move |ev: WheelEvent| {
            ev.prevent_default();
            let r = target.get_bounding_client_rect();
            let mut dy = ev.delta_y();
            if ev.delta_mode() == 1 {
                dy *= 16.0;
            }
            let speed = if ev.ctrl_key() { 0.01 } else { 0.0015 };
            store.zoom_at(ev.client_x() as f64 - r.left(), ev.client_y() as f64 - r.top(), (-dy * speed).exp());
        });
        let opts = web_sys::AddEventListenerOptions::new();
        opts.set_passive(false);
        let _ = e.add_event_listener_with_callback_and_add_event_listener_options("wheel", cb.as_ref().unchecked_ref(), &opts);
        cb.forget();
        // First run with an untouched viewport (e.g. the seeded sample board): frame the content.
        if store.vp.get_untracked() == Viewport::default() {
            request_animation_frame(move || store.fit_view());
        }
    });

    let _ = window_event_listener(ev::keydown, move |ev: KeyboardEvent| {
        // The OCR review pop-up handles its own keys; don't edit the board behind it.
        if store.review.with_untracked(Option::is_some) {
            return;
        }
        // Ctrl/Cmd+S works even while typing, and must not open the browser's "Save page".
        if (ev.ctrl_key() || ev.meta_key()) && ev.key().eq_ignore_ascii_case("s") {
            ev.prevent_default();
            store.save_manual();
            return;
        }
        let typing = ev
            .target()
            .and_then(|t| t.dyn_into::<web_sys::HtmlElement>().ok())
            .is_some_and(|t| matches!(t.tag_name().as_str(), "INPUT" | "TEXTAREA" | "SELECT") || t.is_content_editable());
        if typing {
            return;
        }
        let m = ev.ctrl_key() || ev.meta_key();
        // Read-only: only keys that move the view or the selection.
        if store.read_only() && !matches!(ev.key().as_str(), "Escape" | "f" | "F" | "0" | "+" | "=" | "-" | "v" | "V" | "h" | "H") {
            return;
        }
        let handled = match ev.key().as_str() {
            "Escape" => {
                if store.connect_mode.get_untracked() {
                    store.connect_mode.set(false);
                    store.connect_from.set(None);
                } else {
                    store.clear_selection();
                }
                true
            }
            "c" | "C" if !m => { store.add_central(None); true }
            "Tab" => { store.add_connected(None); true }
            "Enter" | "F2" => {
                let sel = store.selected.get_untracked();
                if let [id] = sel.as_slice() {
                    store.editing.set(Some(id.clone()));
                }
                true
            }
            "Delete" | "Backspace" => { store.delete_selected(); true }
            "f" | "F" if !m => { store.fit_view(); true }
            "0" if !m => { store.reset_view(); true }
            "l" | "L" if !m => {
                store.connect_mode.update(|c| *c = !*c);
                store.connect_from.set(store.selected.get_untracked().first().cloned().filter(|_| store.connect_mode.get_untracked()));
                true
            }
            "v" | "V" if !m => { store.select_mode.set(true); true }
            "h" | "H" if !m => { store.select_mode.set(false); true }
            "g" | "G" if m => { store.group_selected(!ev.shift_key()); true }
            "+" | "=" if !m => { store.zoom_by(1.2); true }
            "-" if !m => { store.zoom_by(1.0 / 1.2); true }
            "a" | "A" if m => { store.select_all(); true }
            "z" | "Z" if m && !ev.shift_key() => { store.undo(); true }
            _ => false,
        };
        if handled {
            ev.prevent_default();
        }
    });

    let node_ids = Memo::new(move |_| {
        store.with_board(|b| b.nodes.iter().map(|n| n.id.clone()).collect::<Vec<_>>()).unwrap_or_default()
    });
    let layer_style = move || {
        let v = store.vp.get();
        format!("transform:translate({}px,{}px) scale({})", v.x, v.y, v.zoom)
    };
    let bg_style = move || {
        let v = store.vp.get();
        let s = 22.0 * v.zoom;
        format!("background-size:{s}px {s}px;background-position:{}px {}px", v.x, v.y)
    };

    view! {
        <div
            class=move || if store.connect_mode.get() { "canvas linking" } else if store.select_mode.get() { "canvas selecting" } else { "canvas" }
            style=bg_style
            node_ref=el
            on:pointerdown=on_bg_down
            on:pointermove=on_move
            on:pointerup=on_up
            on:pointercancel=on_cancel
        >
            <Edges link />
            <div class="layer" style=layer_style>
                <Groups />
                <For
                    each=move || node_ids.get()
                    key=|id| id.clone()
                    children=move |id| view! { <Bubble id on_down=on_node_down on_handle=on_handle_down /> }
                />
            </div>
            {move || marquee.get().map(|(a, b, c, d)| {
                let s = format!("left:{}px;top:{}px;width:{}px;height:{}px", a.min(c), b.min(d), (a - c).abs(), (b - d).abs());
                view! { <div class="marquee" style=s></div> }
            })}
        </div>
        <Show when=move || node_ids.with(Vec::is_empty)>
            <div class="empty">
                <b>"This board is empty"</b>
                <span>"Double-click the canvas or press C to add a central bubble"</span>
            </div>
        </Show>
        <Show when=move || store.connect_mode.get()>
            <div class="banner">
                {move || if store.connect_from.get().is_some() { "Now click the bubble to connect to" } else { "Click the first bubble" }}
                " · Esc to cancel"
            </div>
        </Show>
        <div class="hints">
            "Double-click: new central · Tab: add connected · drag "<span class="dot"></span>" to connect · drop a bubble on another: merge · V: select · H: pan · Ctrl+G: group · Scroll: zoom"
        </div>
    }
}

/// Dashed box around each group's bubbles.
#[component]
fn Groups() -> impl IntoView {
    let store = expect_context::<Store>();
    let boxes = Memo::new(move |_| {
        store
            .with_board(|b| {
                // shortcut: sizes aren't reactive, so a box trails a bubble's re-measure until the next board change
                let rects = store.rects(b);
                let mut boxes: Vec<(String, [f64; 4])> = vec![];
                for (n, &(x, y, w, h)) in b.nodes.iter().zip(&rects) {
                    let Some(g) = &n.group else { continue };
                    let r = [x - w / 2.0, y - h / 2.0, x + w / 2.0, y + h / 2.0];
                    match boxes.iter_mut().find(|(id, _)| id == g) {
                        Some((_, bx)) => *bx = [bx[0].min(r[0]), bx[1].min(r[1]), bx[2].max(r[2]), bx[3].max(r[3])],
                        None => boxes.push((g.clone(), r)),
                    }
                }
                boxes.into_iter().map(|(g, r)| (b.group_colors.get(&g).cloned(), r)).collect::<Vec<_>>()
            })
            .unwrap_or_default()
    });
    move || {
        boxes.get().into_iter().map(|(color, [x0, y0, x1, y1])| {
            const PAD: f64 = 10.0;
            // An ellipse √2 times the box's half-size still contains every corner of the box.
            let (rx, ry) = ((x1 - x0) / 2.0 * std::f64::consts::SQRT_2 + PAD, (y1 - y0) / 2.0 * std::f64::consts::SQRT_2 + PAD);
            let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
            let mut s = format!("left:{}px;top:{}px;width:{}px;height:{}px", cx - rx, cy - ry, 2.0 * rx, 2.0 * ry);
            if let Some(c) = color {
                s += &format!(";background:{c}38;border-color:{c}"); // 38 = ~22% alpha
            }
            view! { <div class="group-box" style=s></div> }
        }).collect_view()
    }
}

#[component]
fn Bubble(id: String, on_down: NodeCb, on_handle: NodeCb) -> impl IntoView {
    let store = expect_context::<Store>();
    let el = NodeRef::<html::Div>::new();
    let node = {
        let id = id.clone();
        Memo::new(move |_| store.with_board(|b| b.node(&id).cloned()).flatten())
    };
    let content = Memo::new(move |_| node.with(|n| n.as_ref().map(|n| (n.text.clone(), n.kind))));
    let image = Memo::new(move |_| node.with(|n| n.as_ref().and_then(|n| n.image.clone())));
    let url = Memo::new(move |_| node.with(|n| n.as_ref().and_then(|n| n.url.clone())));
    let is_edit = {
        let id = id.clone();
        Memo::new(move |_| store.editing.with(|e| e.as_deref() == Some(id.as_str())))
    };

    // Measure the rendered size whenever the content changes (used for layout, fit and hit-testing).
    {
        let id = id.clone();
        Effect::new(move |_| {
            content.track();
            is_edit.track();
            let id = id.clone();
            request_animation_frame(move || {
                if let Some(e) = el.get_untracked() {
                    let size = (e.offset_width() as f64, e.offset_height() as f64);
                    store.sizes.update_value(|m| { m.insert(id, size); });
                }
            });
        });
    }

    let class = {
        let id = id.clone();
        move || {
            let kind = content.with(|c| c.as_ref().map(|c| c.1)).unwrap_or(Kind::Connected);
            let mut c = String::from(if kind == Kind::Central { "bubble central" } else { "bubble connected" });
            if store.selected.with(|s| s.contains(&id)) { c += " selected"; }
            if is_edit.get() { c += " editing"; }
            if image.with(Option::is_some) { c += " has-image"; }
            if store.merge_target.with(|t| t.as_deref() == Some(id.as_str())) { c += " merge-target"; }
            if store.focus.with(|f| f.as_ref().is_some_and(|f| !f.contains(&id))) { c += " dim"; }
            if store.connect_from.with(|f| f.as_deref() == Some(id.as_str())) { c += " link-src"; }
            c
        }
    };
    let style = move || {
        node.with(|n| {
            let Some(n) = n else { return String::new() };
            let mut s = format!("left:{}px;top:{}px", n.x, n.y);
            if let Some(c) = &n.color {
                s += &format!(";background:{c}");
            }
            // Unset text color on a custom fill: pick black/white so it stays readable.
            if let Some(t) = n.text_color.as_deref().or_else(|| n.color.as_deref().and_then(crate::model::contrast_text)) {
                s += &format!(";color:{t}");
            }
            s
        })
    };
    let text = move || content.with(|c| c.as_ref().map(|c| c.0.clone()).unwrap_or_default());

    let (id_down, id_handle, id_edit, id_editor) = (id.clone(), id.clone(), id.clone(), id.clone());
    let (id_add, id_link, id_kind, id_del) = (id.clone(), id.clone(), id.clone(), id.clone());
    let id_img = id.clone();

    view! {
        <div class=class style=style node_ref=el on:pointerdown=move |ev| on_down.run((ev, id_down.clone()))>
            {move || image.get().map(|src| { let id_img = id_img.clone(); view! {
                <img class="thumb" src=src alt="" draggable="false"
                    on:load=move |_| if let Some(e) = el.get_untracked() {
                        // re-measure once the picture has its real size
                        let size = (e.offset_width() as f64, e.offset_height() as f64);
                        store.sizes.update_value(|m| { m.insert(id_img.clone(), size); });
                    } />
            }})}
            {move || url.get().map(|u| view! {
                <span class="bubble-link" title=format!("{u}\nDouble-click to open")>{icon("link")}</span>
            })}
            <Show
                when=move || is_edit.get()
                fallback=move || view! { <div class="text">{text}</div> }
            >
                <Editor id=id_editor.clone() initial=text() />
            </Show>
            <div
                class="handle"
                title="Drag to another bubble to connect"
                on:pointerdown=move |ev| on_handle.run((ev, id_handle.clone()))
            ></div>
            <div class="actions" on:pointerdown=|ev| ev.stop_propagation()>
                <div class="actions-inner">
                    <button class="icon-btn" title="Edit (Enter)" on:click=move |_| store.editing.set(Some(id_edit.clone()))>
                        {icon("edit")}
                    </button>
                    <button class="icon-btn" title="Add connected node (Tab)" on:click=move |_| store.add_connected(Some(id_add.clone()))>
                        {icon("plus")}
                    </button>
                    <button class="icon-btn" title="Connect to another bubble" on:click=move |_| {
                        store.connect_mode.set(true);
                        store.connect_from.set(Some(id_link.clone()));
                    }>
                        {icon("link")}
                    </button>
                    <button class="icon-btn" title="Toggle central / connected" on:click=move |_| store.toggle_kind(&id_kind)>
                        {icon("swap")}
                    </button>
                    <button class="icon-btn danger" title="Delete (Del)" on:click=move |_| store.delete_nodes(&[id_del.clone()])>
                        {icon("trash")}
                    </button>
                </div>
            </div>
        </div>
    }
}

#[component]
fn Editor(id: String, initial: String) -> impl IntoView {
    let store = expect_context::<Store>();
    let ta = NodeRef::<html::Textarea>::new();
    let done = StoredValue::new(false);
    // Next frame: the value prop is applied after mount, so selecting earlier selects nothing.
    Effect::new(move |_| {
        if ta.get().is_some() {
            request_animation_frame(move || {
                if let Some(t) = ta.get_untracked() {
                    let _ = t.focus();
                    t.select();
                }
            });
        }
    });
    let commit = move || {
        if done.get_value() {
            return;
        }
        done.set_value(true);
        if let Some(t) = ta.get_untracked() {
            let v = t.value();
            let v = v.trim();
            if !v.is_empty() {
                store.set_text(&id, v.to_string());
            }
        }
        store.editing.set(None);
    };
    let commit2 = commit.clone();
    view! {
        <textarea
            class="editor"
            rows="1"
            node_ref=ta
            prop:value=initial
            on:pointerdown=|ev| ev.stop_propagation()
            on:keydown=move |ev: KeyboardEvent| {
                if ev.key() == "Enter" && !ev.shift_key() {
                    ev.prevent_default();
                    commit();
                } else if ev.key() == "Escape" {
                    done.set_value(true);
                    store.editing.set(None);
                }
            }
            on:blur=move |_| commit2()
        ></textarea>
    }
}

#[component]
fn Edges(link: RwSignal<Option<(String, f64, f64)>>) -> impl IntoView {
    let store = expect_context::<Store>();
    let ids = Memo::new(move |_| {
        store.with_board(|b| b.edges.iter().map(|e| e.id.clone()).collect::<Vec<_>>()).unwrap_or_default()
    });
    let transform = move || {
        let v = store.vp.get();
        format!("translate({} {}) scale({})", v.x, v.y, v.zoom)
    };
    let preview = move || {
        let (from, x, y) = link.get()?;
        let (fx, fy) = store.with_board(|b| b.node(&from).map(|n| (n.x, n.y))).flatten()?;
        Some(view! {
            <line class="link-preview" x1=fx.to_string() y1=fy.to_string() x2=x.to_string() y2=y.to_string()></line>
        })
    };
    view! {
        <svg class="edges">
            <g transform=transform>
                <For each=move || ids.get() key=|id| id.clone() children=move |id| view! { <EdgeView id /> } />
                {preview}
            </g>
        </svg>
    }
}

#[component]
fn EdgeView(id: String) -> impl IntoView {
    let store = expect_context::<Store>();
    let geo = {
        let id = id.clone();
        Memo::new(move |_| {
            store
                .with_board(|b| {
                    let e = b.edges.iter().find(|e| e.id == id)?;
                    let (p, q) = (b.node(&e.a)?, b.node(&e.b)?);
                    Some((p.x, p.y, q.x, q.y, e.a.clone(), e.b.clone(), e.label.clone()))
                })
                .flatten()
        })
    };
    // Gentle quadratic bend so lines through the same area don't sit exactly on top of each other.
    let curve = move || {
        geo.with(|g| {
            g.as_ref().map(|&(x1, y1, x2, y2, ..)| {
                let (dx, dy) = (x2 - x1, y2 - y1);
                let len = (dx * dx + dy * dy).sqrt().max(1.0);
                let bend = len * 0.06;
                let (cx, cy) = ((x1 + x2) / 2.0 - dy / len * bend, (y1 + y2) / 2.0 + dx / len * bend);
                let mid = ((x1 + 2.0 * cx + x2) / 4.0, (y1 + 2.0 * cy + y2) / 4.0);
                (format!("M{x1},{y1} Q{cx},{cy} {x2},{y2}"), mid)
            })
        })
    };
    let d = move || curve().map(|c| c.0).unwrap_or_default();
    let mid = move || curve().map_or((0.0, 0.0), |c| c.1);
    let is_sel = {
        let id = id.clone();
        Memo::new(move |_| store.sel_edge.with(|s| s.as_deref() == Some(id.as_str())))
    };
    let class = move || {
        let (a, b) = geo.with(|g| g.as_ref().map(|g| (g.4.clone(), g.5.clone()))).unwrap_or_default();
        let touches = store.selected.with(|s| s.contains(&a) || s.contains(&b));
        let mut c = String::from("edge");
        if is_sel.get() { c += " sel"; }
        if touches { c += " hl"; } else if store.focus.with(Option::is_some) { c += " dim"; }
        c
    };
    let label = move || geo.with(|g| g.as_ref().map(|g| g.6.clone()).unwrap_or_default());
    let (id_sel, id_del) = (id.clone(), id.clone());
    view! {
        <g class=class>
            <path class="edge-hit" d=d on:pointerdown=move |ev: PointerEvent| {
                if ev.button() != 0 { return; }
                ev.stop_propagation();
                store.selected.set(vec![]);
                store.sel_edge.set(Some(id_sel.clone()));
            }></path>
            <path class="edge-line" d=d></path>
            <Show when=move || !label().is_empty()>
                <text class="edge-label" x=move || mid().0.to_string() y=move || (mid().1 - 12.0).to_string()>{label}</text>
            </Show>
            <Show when=move || is_sel.get()>
                <g
                    class="edge-del"
                    transform=move || format!("translate({} {})", mid().0, mid().1)
                    on:pointerdown={
                        let id_del = id_del.clone();
                        move |ev: PointerEvent| {
                            ev.stop_propagation();
                            store.disconnect(&id_del);
                        }
                    }
                >
                    <title>"Disconnect"</title>
                    <circle r="10"></circle>
                    <path d="M-3.5,-3.5L3.5,3.5M3.5,-3.5L-3.5,3.5"></path>
                </g>
            </Show>
        </g>
    }
}

/// Opens a bubble's link in a new tab; `noopener` keeps the page from reaching back into BubbleIn.
pub fn open_url(url: &str) {
    if let Some(w) = web_sys::window() {
        let _ = w.open_with_url_and_target_and_features(url, "_blank", "noopener,noreferrer");
    }
}
