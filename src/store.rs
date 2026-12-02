use crate::{csv, download, drive, layout, model::*, storage};
use leptos::{html, prelude::*};
use std::collections::{HashMap, HashSet};

/// Room an image thumbnail takes in a bubble before the DOM has measured it (see .thumb in styles.css).
const IMAGE_H: f64 = 170.0;

/// All app state. Copy handle shared through context.
#[derive(Clone, Copy)]
pub struct Store {
    pub boards: RwSignal<Vec<Board>>,
    pub active: RwSignal<String>,
    /// Viewport of the active board; written back into the board on switch/save.
    pub vp: RwSignal<Viewport>,
    pub selected: RwSignal<Vec<String>>,
    pub sel_edge: RwSignal<Option<String>>,
    pub editing: RwSignal<Option<String>>,
    pub connect_mode: RwSignal<bool>,
    pub connect_from: RwSignal<Option<String>>,
    /// Select tool: dragging empty canvas draws a selection box, clicks add/remove bubbles.
    pub select_mode: RwSignal<bool>,
    /// Selected nodes plus their direct neighbors, None when nothing is selected.
    pub focus: Memo<Option<HashSet<String>>>,
    /// Measured bubble sizes (not persisted).
    pub sizes: StoredValue<HashMap<String, (f64, f64)>>,
    pub canvas: NodeRef<html::Div>,
    /// Result of the last manual save while it is shown; None hides it.
    pub saved: RwSignal<Option<bool>>,
    save_seq: StoredValue<u64>,
    /// Google Drive setup and which Drive file each board saves to.
    pub drive: RwSignal<drive::DriveState>,
    pub drive_open: RwSignal<bool>,
    /// A Save is uploading to Drive.
    pub syncing: RwSignal<bool>,
    /// OCR result shown in the review pop-up; None when it is closed.
    pub review: RwSignal<Option<crate::ocr::Review>>,
    /// Text in the paste pop-up; None when it is closed.
    pub paste: RwSignal<Option<String>>,
    /// Bubble the dragged bubbles will merge into if dropped now.
    pub merge_target: RwSignal<Option<String>>,
    /// Undo stack: board snapshots from before each settled change, newest last.
    pub history: RwSignal<Vec<Vec<Board>>>,
    /// The boards as of the last snapshot; compared against to detect a change.
    committed: StoredValue<Vec<Board>>,
    hist_seq: StoredValue<u64>,
}

const HISTORY_MAX: usize = 50;

/// Same content, ignoring viewports (switching boards writes those, which isn't an edit).
fn same_content(a: &[Board], b: &[Board]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| x.id == y.id && x.name == y.name && x.nodes == y.nodes && x.edges == y.edges && x.group_colors == y.group_colors)
}

impl Store {
    pub fn new() -> Self {
        let (boards, active) = match storage::load() {
            Some(s) if !s.boards.is_empty() => {
                let a = if s.boards.iter().any(|b| b.id == s.active) { s.active } else { s.boards[0].id.clone() };
                (s.boards, a)
            }
            _ => {
                let b = sample_board();
                let id = b.id.clone();
                (vec![b], id)
            }
        };
        let vp0 = boards.iter().find(|b| b.id == active).map(|b| b.viewport).unwrap_or_default();
        let committed = StoredValue::new(boards.clone());
        let boards = RwSignal::new(boards);
        let active = RwSignal::new(active);
        let selected = RwSignal::new(Vec::<String>::new());
        let focus = Memo::new(move |_| {
            let sel = selected.get();
            if sel.is_empty() {
                return None;
            }
            let id = active.get();
            let mut set: HashSet<String> = sel.iter().cloned().collect();
            boards.with(|bs| {
                if let Some(b) = bs.iter().find(|b| b.id == id) {
                    for e in &b.edges {
                        if sel.contains(&e.a) { set.insert(e.b.clone()); }
                        if sel.contains(&e.b) { set.insert(e.a.clone()); }
                    }
                }
            });
            Some(set)
        });
        Self {
            boards,
            active,
            vp: RwSignal::new(vp0),
            selected,
            sel_edge: RwSignal::new(None),
            editing: RwSignal::new(None),
            connect_mode: RwSignal::new(false),
            connect_from: RwSignal::new(None),
            select_mode: RwSignal::new(false),
            focus,
            sizes: StoredValue::new(HashMap::new()),
            canvas: NodeRef::new(),
            saved: RwSignal::new(None),
            save_seq: StoredValue::new(0),
            drive: RwSignal::new(drive::DriveState::load()),
            drive_open: RwSignal::new(false),
            syncing: RwSignal::new(false),
            review: RwSignal::new(None),
            paste: RwSignal::new(None),
            merge_target: RwSignal::new(None),
            history: RwSignal::new(vec![]),
            committed,
            hist_seq: StoredValue::new(0),
        }
    }

    // ---- undo ----

    /// Records an undo step 400 ms after board changes settle, so a drag or a burst of typing is one step.
    pub fn track_history(&self) {
        let s = *self;
        Effect::new(move |_| {
            s.boards.track();
            s.hist_seq.update_value(|v| *v += 1);
            let mine = s.hist_seq.get_value();
            set_timeout(move || if s.hist_seq.get_value() == mine { s.commit_history() }, std::time::Duration::from_millis(400));
        });
    }

    fn commit_history(&self) {
        let cur = self.boards.get_untracked();
        if self.committed.with_value(|c| same_content(c, &cur)) {
            return;
        }
        let mut prev = cur;
        self.committed.update_value(|c| std::mem::swap(c, &mut prev));
        self.history.update(|h| {
            h.push(prev);
            if h.len() > HISTORY_MAX {
                h.remove(0);
            }
        });
    }

    /// Rolls the boards back to before the last change.
    pub fn undo(&self) {
        self.commit_history(); // a change still settling counts as the step to undo
        let Some(prev) = self.history.try_update(|h| h.pop()).flatten() else { return };
        self.committed.set_value(prev.clone());
        self.clear_selection();
        self.editing.set(None);
        self.connect_mode.set(false);
        self.connect_from.set(None);
        self.boards.set(prev);
        // The active board may not exist in the older state (e.g. undoing "new board").
        let active = self.active.get_untracked();
        if let Some(first) = self.boards.with_untracked(|bs| (!bs.iter().any(|b| b.id == active)).then(|| bs.first().map(|b| b.id.clone())).flatten()) {
            self.switch_board(first);
        }
    }

    // ---- board access ----

    pub fn with_board<R>(&self, f: impl FnOnce(&Board) -> R) -> Option<R> {
        let id = self.active.get();
        self.boards.with(|bs| bs.iter().find(|b| b.id == id).map(f))
    }

    pub fn with_board_untracked<R>(&self, f: impl FnOnce(&Board) -> R) -> Option<R> {
        let id = self.active.get_untracked();
        self.boards.with_untracked(|bs| bs.iter().find(|b| b.id == id).map(f))
    }

    pub fn update_board(&self, f: impl FnOnce(&mut Board)) {
        let id = self.active.get_untracked();
        self.boards.update(|bs| {
            if let Some(b) = bs.iter_mut().find(|b| b.id == id) {
                f(b)
            }
        });
    }

    pub fn save_now(&self) -> bool {
        let vp = self.vp.get_untracked();
        let active = self.active.get_untracked();
        let mut boards = self.boards.get_untracked();
        if let Some(b) = boards.iter_mut().find(|b| b.id == active) {
            b.viewport = vp;
        }
        storage::save(&storage::Saved { active, boards })
    }

    /// Save on demand (also to Google Drive when this board is linked) and flash the result in the toolbar.
    pub fn save_manual(&self) {
        let ok = self.save_now();
        let linked = self.drive.with_untracked(|d| d.files.contains_key(&self.active.get_untracked()));
        if !ok || !linked || self.syncing.get_untracked() {
            return self.flash_saved(ok);
        }
        let s = *self;
        s.syncing.set(true);
        leptos::task::spawn_local(async move {
            let res = s.sync_drive().await;
            s.syncing.set(false);
            s.flash_saved(res.is_ok());
            if let Err(e) = res {
                let _ = window().alert_with_message(&format!("Saved in this browser, but not to Google Drive: {e}"));
            }
        });
    }

    /// Uploads the active board as CSV to its Drive file (creating and linking one if needed).
    pub async fn sync_drive(self) -> Result<(), String> {
        let client = self.drive.with_untracked(|d| d.client());
        if client.is_empty() {
            return Err("Set up Google Drive first (toolbar → Drive).".into());
        }
        let board = self.active.get_untracked();
        let (name, data) = self.with_board_untracked(|b| (csv_file_name(&b.name), csv::board_to_csv(b))).ok_or("No board is open")?;
        let file = self.drive.with_untracked(|d| d.files.get(&board).cloned());
        let id = drive::save(&client, file.as_deref(), &name, &data).await?;
        self.drive.update(|d| { d.files.insert(board, id); });
        self.drive.with_untracked(|d| d.save());
        Ok(())
    }

    /// Opens a Drive CSV as a new board that saves back to that file.
    pub async fn open_from_drive(self, file: &str) -> Result<(), String> {
        let client = self.drive.with_untracked(|d| d.client());
        let text = drive::open(&client, file).await?;
        self.import_csv(&text)?;
        let board = self.active.get_untracked();
        self.drive.update(|d| {
            d.files.retain(|_, f| f != file); // one board per file, so two boards never overwrite each other
            d.files.insert(board, file.to_string());
        });
        self.drive.with_untracked(|d| d.save());
        Ok(())
    }

    fn flash_saved(&self, ok: bool) {
        self.saved.set(Some(ok));
        let (saved, n) = (self.saved, self.save_seq);
        n.update_value(|v| *v += 1);
        let mine = n.get_value();
        set_timeout(move || if n.get_value() == mine { saved.set(None) }, std::time::Duration::from_secs(2));
    }

    // ---- boards ----

    pub fn switch_board(&self, id: String) {
        if id == self.active.get_untracked() {
            return;
        }
        let vp = self.vp.get_untracked();
        self.update_board(|b| b.viewport = vp);
        let next = self.boards.with_untracked(|bs| bs.iter().find(|b| b.id == id).map(|b| b.viewport));
        let Some(next) = next else { return };
        self.clear_selection();
        self.editing.set(None);
        self.connect_mode.set(false);
        self.connect_from.set(None);
        self.active.set(id);
        self.vp.set(next);
    }

    pub fn create_board(&self, name: &str) -> String {
        let b = Board::new(name);
        let id = b.id.clone();
        self.boards.update(|bs| bs.push(b));
        self.switch_board(id.clone());
        id
    }

    pub fn rename_board(&self, id: &str, name: &str) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        self.boards.update(|bs| {
            if let Some(b) = bs.iter_mut().find(|b| b.id == id) {
                b.name = name.to_string();
            }
        });
    }

    pub fn duplicate_board(&self, id: &str) {
        if id == self.active.get_untracked() {
            let vp = self.vp.get_untracked();
            self.update_board(|b| b.viewport = vp);
        }
        let mut new_id = None;
        self.boards.update(|bs| {
            if let Some(i) = bs.iter().position(|b| b.id == id) {
                let d = bs[i].duplicate();
                new_id = Some(d.id.clone());
                bs.insert(i + 1, d);
            }
        });
        if let Some(n) = new_id {
            self.switch_board(n);
        }
    }

    pub fn delete_board(&self, id: &str) {
        self.boards.update(|bs| {
            bs.retain(|b| b.id != id);
            if bs.is_empty() {
                bs.push(Board::new("Untitled board"));
            }
        });
        if self.active.get_untracked() == id {
            let first = self.boards.with_untracked(|bs| bs[0].id.clone());
            self.switch_board(first);
        }
    }

    // ---- geometry ----

    pub fn rects(&self, b: &Board) -> Vec<layout::Rect> {
        self.sizes.with_value(|m| {
            b.nodes
                .iter()
                .map(|n| {
                    let (w, h) = m.get(&n.id).copied().unwrap_or_else(|| {
                        let (w, h) = layout::estimate_size(&n.text, n.kind);
                        if n.image.is_some() { (w.max(250.0), h + IMAGE_H) } else { (w, h) }
                    });
                    (n.x, n.y, w, h)
                })
                .collect()
        })
    }

    pub fn canvas_size(&self) -> (f64, f64) {
        self.canvas
            .get_untracked()
            .map(|el| (el.client_width() as f64, el.client_height() as f64))
            .unwrap_or((1000.0, 700.0))
    }

    pub fn screen_to_world(&self, sx: f64, sy: f64) -> (f64, f64) {
        let v = self.vp.get_untracked();
        ((sx - v.x) / v.zoom, (sy - v.y) / v.zoom)
    }

    /// Topmost bubble under a world point, ignoring the ids in `skip`.
    pub fn node_at(&self, wx: f64, wy: f64, skip: &[String]) -> Option<String> {
        self.with_board_untracked(|b| {
            let rects = self.rects(b);
            b.nodes
                .iter()
                .zip(rects)
                .rev()
                .filter(|(n, _)| !skip.contains(&n.id))
                .find(|(_, (x, y, w, h))| (wx - x).abs() <= w / 2.0 && (wy - y).abs() <= h / 2.0)
                .map(|(n, _)| n.id.clone())
        })
        .flatten()
    }

    // ---- viewport ----

    pub fn zoom_at(&self, sx: f64, sy: f64, factor: f64) {
        self.vp.update(|v| {
            let z = (v.zoom * factor).clamp(0.15, 3.0);
            let k = z / v.zoom;
            v.x = sx - (sx - v.x) * k;
            v.y = sy - (sy - v.y) * k;
            v.zoom = z;
        });
    }

    pub fn zoom_by(&self, factor: f64) {
        let (w, h) = self.canvas_size();
        self.zoom_at(w / 2.0, h / 2.0, factor);
    }

    fn bounds(&self) -> Option<(f64, f64, f64, f64)> {
        let rects = self.with_board_untracked(|b| self.rects(b))?;
        if rects.is_empty() {
            return None;
        }
        let mut bb = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for (x, y, w, h) in rects {
            bb = (bb.0.min(x - w / 2.0), bb.1.min(y - h / 2.0), bb.2.max(x + w / 2.0), bb.3.max(y + h / 2.0));
        }
        Some(bb)
    }

    pub fn fit_view(&self) {
        let (w, h) = self.canvas_size();
        let Some((x0, y0, x1, y1)) = self.bounds() else { return self.reset_view() };
        let pad = 80.0;
        let z = ((w - 2.0 * pad) / (x1 - x0).max(1.0)).min((h - 2.0 * pad) / (y1 - y0).max(1.0)).clamp(0.2, 1.5);
        let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        self.vp.set(Viewport { x: w / 2.0 - cx * z, y: h / 2.0 - cy * z, zoom: z });
    }

    pub fn reset_view(&self) {
        let (w, h) = self.canvas_size();
        let (cx, cy) = self.bounds().map_or((0.0, 0.0), |(a, b, c, d)| ((a + c) / 2.0, (b + d) / 2.0));
        self.vp.set(Viewport { x: w / 2.0 - cx, y: h / 2.0 - cy, zoom: 1.0 });
    }

    // ---- selection ----

    pub fn select_one(&self, id: String) {
        self.sel_edge.set(None);
        self.selected.set(vec![id]);
    }

    pub fn clear_selection(&self) {
        self.sel_edge.set(None);
        self.selected.set(vec![]);
    }

    pub fn select_all(&self) {
        let all = self.with_board_untracked(|b| b.nodes.iter().map(|n| n.id.clone()).collect()).unwrap_or_default();
        self.sel_edge.set(None);
        self.selected.set(all);
    }

    // ---- nodes & edges ----

    /// Adds a central node at `at` (world coords), or near the view center, and starts editing it.
    pub fn add_central(&self, at: Option<(f64, f64)>) {
        let anchor = at.unwrap_or_else(|| {
            let (w, h) = self.canvas_size();
            self.screen_to_world(w / 2.0, h / 2.0)
        });
        let mut new_id = None;
        self.update_board(|b| {
            let rects = self.rects(b);
            let text = "New topic";
            let (x, y) = layout::find_free_spot(&rects, anchor, layout::estimate_size(text, Kind::Central), 0.0, 160.0, 0.0);
            new_id = Some(b.add_node(text, Kind::Central, x, y));
        });
        if let Some(id) = new_id {
            self.select_one(id.clone());
            self.editing.set(Some(id));
        }
    }

    /// Adds a connected node next to `parent` (or the last selected node), linked to it.
    pub fn add_connected(&self, parent: Option<String>) {
        let Some(p) = parent.or_else(|| self.selected.get_untracked().last().cloned()) else { return };
        let mut new_id = None;
        self.update_board(|b| new_id = self.add_child(b, &p, "New detail"));
        if let Some(id) = new_id {
            self.select_one(id.clone());
            self.editing.set(Some(id));
        }
    }

    /// Adds a connected node with `text` in a free spot next to `p`, linked to it.
    fn add_child(&self, b: &mut Board, p: &str, text: &str) -> Option<String> {
        let pn = b.node(p).cloned()?;
        // Fan new children away from the parent's existing links.
        let (mut sx, mut sy) = (0.0, 0.0);
        for nb in b.neighbors(p).filter_map(|id| b.node(id)) {
            sx += nb.x - pn.x;
            sy += nb.y - pn.y;
        }
        let start = if sx == 0.0 && sy == 0.0 { 0.0 } else { (-sy).atan2(-sx) };
        let rects = self.rects(b);
        let (pw, ph) = b.nodes.iter().zip(&rects).find(|(n, _)| n.id == p).map_or((160.0, 50.0), |(_, r)| (r.2, r.3));
        let size = layout::estimate_size(text, Kind::Connected);
        let (x, y) = layout::find_free_spot(&rects, (pn.x, pn.y), size, pw.max(ph) / 2.0 + 110.0, 90.0, start);
        let id = b.add_node(text, Kind::Connected, x, y);
        b.connect(p, &id);
        Some(id)
    }

    /// Adds notes as connected bubbles. Each note is `(text, parent)`, where an empty parent means
    /// a new central bubble placed near the view center (showing `thumb` if given, else just `name`).
    /// That new bubble is created when there is a thumb or any note points at it.
    pub fn add_image(&self, name: &str, thumb: Option<String>, notes: &[(String, String)]) {
        let (w, h) = self.canvas_size();
        let anchor = self.screen_to_world(w / 2.0, h / 2.0);
        let mut select = None;
        self.update_board(|b| {
            let hub = (thumb.is_some() || notes.iter().any(|(_, p)| p.is_empty())).then(|| {
                let rects = self.rects(b);
                let mut size = layout::estimate_size(name, Kind::Central);
                if thumb.is_some() {
                    size = (size.0.max(250.0), size.1 + IMAGE_H);
                }
                let (x, y) = layout::find_free_spot(&rects, anchor, size, 0.0, 160.0, 0.0);
                let id = b.add_node(name, Kind::Central, x, y);
                if let Some(n) = b.node_mut(&id) {
                    n.image = thumb;
                }
                id
            });
            for (t, p) in notes {
                let parent = if p.is_empty() { hub.as_deref() } else { Some(p.as_str()) };
                if let Some(id) = parent.and_then(|p| self.add_child(b, p, t)) {
                    select.get_or_insert(id);
                }
            }
            if hub.is_some() {
                select = hub;
            }
        });
        if let Some(id) = select {
            self.select_one(id);
        }
    }

    /// (id, first line of text) of every central bubble on the active board.
    pub fn centrals(&self) -> Vec<(String, String)> {
        self.with_board_untracked(|b| {
            b.nodes
                .iter()
                .filter(|n| n.kind == Kind::Central)
                .map(|n| {
                    let first = n.text.lines().next().unwrap_or("").trim();
                    let label = if first.chars().count() > 40 { format!("{}…", first.chars().take(40).collect::<String>()) } else { first.to_string() };
                    (n.id.clone(), if label.is_empty() { "(untitled)".into() } else { label })
                })
                .collect()
        })
        .unwrap_or_default()
    }

    pub fn set_text(&self, id: &str, text: String) {
        self.update_board(|b| {
            if let Some(n) = b.node_mut(id) {
                n.text = text;
            }
        });
    }

    pub fn set_kind(&self, id: &str, kind: Kind) {
        self.update_board(|b| {
            if let Some(n) = b.node_mut(id) {
                n.kind = kind;
            }
        });
    }

    pub fn toggle_kind(&self, id: &str) {
        self.update_board(|b| {
            if let Some(n) = b.node_mut(id) {
                n.kind = if n.kind == Kind::Central { Kind::Connected } else { Kind::Central };
            }
        });
    }

    pub fn connect(&self, a: &str, b: &str) {
        self.update_board(|bd| {
            bd.connect(a, b);
        });
    }

    pub fn disconnect(&self, edge_id: &str) {
        self.update_board(|b| b.disconnect(edge_id));
        if self.sel_edge.get_untracked().as_deref() == Some(edge_id) {
            self.sel_edge.set(None);
        }
    }

    pub fn set_edge_label(&self, edge_id: &str, label: String) {
        self.update_board(|b| {
            if let Some(e) = b.edges.iter_mut().find(|e| e.id == edge_id) {
                e.label = label;
            }
        });
    }

    pub fn delete_nodes(&self, ids: &[String]) {
        self.update_board(|b| b.delete_nodes(ids));
        self.sizes.update_value(|m| ids.iter().for_each(|id| { m.remove(id); }));
        self.selected.update(|s| s.retain(|x| !ids.contains(x)));
        if self.editing.get_untracked().is_some_and(|e| ids.contains(&e)) {
            self.editing.set(None);
        }
    }

    /// Combines the `others` bubbles into `into` (see `Board::merge`) and selects the result.
    pub fn merge_nodes(&self, into: &str, others: &[String]) {
        self.update_board(|b| b.merge(into, others));
        self.sizes.update_value(|m| others.iter().for_each(|id| { m.remove(id); }));
        self.editing.set(None);
        self.select_one(into.to_string());
    }

    /// Splits a bubble into one bubble per paragraph/line, placed below it, and selects them all.
    pub fn split_node(&self, id: &str) {
        self.sizes.update_value(|m| { m.remove(id); }); // its text shrinks
        let mut ids = vec![id.to_string()];
        self.update_board(|b| {
            for nid in b.split(id) {
                let rects: Vec<_> = self.rects(b).into_iter().zip(&b.nodes).filter(|(_, n)| n.id != nid).map(|(r, _)| r).collect();
                let n = b.node(&nid).unwrap();
                let (x, y) = layout::find_free_spot(&rects, (n.x, n.y), layout::estimate_size(&n.text, n.kind), 0.0, 90.0, std::f64::consts::FRAC_PI_2);
                let n = b.node_mut(&nid).unwrap();
                (n.x, n.y) = (x, y);
                ids.push(nid);
            }
        });
        self.editing.set(None);
        self.sel_edge.set(None);
        self.selected.set(ids);
    }

    /// `ids` grown to whole groups.
    pub fn with_groups(&self, ids: &[String]) -> Vec<String> {
        self.with_board_untracked(|b| b.with_groups(ids)).unwrap_or_default()
    }

    /// Groups the selection (2+ bubbles), or with `false` ungroups it.
    pub fn group_selected(&self, on: bool) {
        let sel = self.selected.get_untracked();
        if on && sel.len() < 2 {
            return;
        }
        self.update_board(|b| b.set_group(&sel, on.then(|| new_id("g_"))));
    }

    /// Applies the AI's ops to the active board as one undo step; returns what changed.
    /// New bubbles with a parent fan out around it; others go near the view center.
    pub fn apply_ops(&self, ops: &[Op]) -> OpSummary {
        let (w, h) = self.canvas_size();
        let anchor = self.screen_to_world(w / 2.0, h / 2.0);
        let mut summary = OpSummary::default();
        self.update_board(|b| {
            summary = b.apply_ops(ops, |b, text, kind, parent| {
                let id = parent.and_then(|p| self.add_child(b, p, text)).unwrap_or_else(|| {
                    let rects = self.rects(b);
                    let (x, y) = layout::find_free_spot(&rects, anchor, layout::estimate_size(text, kind), 0.0, 160.0, 0.0);
                    b.add_node(text, kind, x, y)
                });
                if let Some(n) = b.node_mut(&id) {
                    n.kind = kind;
                }
                id
            });
        });
        self.clear_selection();
        self.editing.set(None);
        if summary.added > 0 {
            let s = *self;
            request_animation_frame(move || s.fit_view()); // after the new bubbles are measured
        }
        summary
    }

    /// Applies `f` to each bubble in `ids` (used for colors).
    pub fn paint(&self, ids: &[String], f: impl Fn(&mut Node)) {
        self.update_board(|b| b.nodes.iter_mut().filter(|n| ids.contains(&n.id)).for_each(&f));
    }

    pub fn set_group_color(&self, group: &str, color: Option<String>) {
        self.update_board(|b| match color {
            Some(c) => { b.group_colors.insert(group.to_string(), c); }
            None => { b.group_colors.remove(group); }
        });
    }

    pub fn set_kind_selected(&self, kind: Kind) {
        let sel = self.selected.get_untracked();
        self.update_board(|b| b.nodes.iter_mut().filter(|n| sel.contains(&n.id)).for_each(|n| n.kind = kind));
    }

    pub fn delete_selected(&self) {
        if let Some(e) = self.sel_edge.get_untracked() {
            return self.disconnect(&e);
        }
        let sel = self.selected.get_untracked();
        if !sel.is_empty() {
            self.delete_nodes(&sel);
        }
    }

    pub fn export_csv(&self) {
        let Some((file, data)) = self.with_board_untracked(|b| (csv_file_name(&b.name), csv::board_to_csv(b))) else { return };
        download::download_text(&file, "text/csv;charset=utf-8", &data);
    }

    /// Adds the CSV as a new board (fresh ids, unique name); existing boards are untouched.
    pub fn import_csv(&self, text: &str) -> Result<(), String> {
        let mut b = csv::csv_to_board(text)?;
        let base = b.name.clone();
        self.boards.with_untracked(|bs| {
            let mut i = 2;
            while bs.iter().any(|x| x.name == b.name) {
                b.name = format!("{base} ({i})");
                i += 1;
            }
        });
        let id = b.id.clone();
        self.boards.update(|bs| bs.push(b));
        self.switch_board(id);
        self.fit_view();
        Ok(())
    }
}

fn csv_file_name(board: &str) -> String {
    let safe: String = board.chars().map(|c| if c.is_alphanumeric() || matches!(c, '-' | '_' | ' ') { c } else { '_' }).collect();
    let safe = safe.trim();
    format!("{}.csv", if safe.is_empty() { "board" } else { safe })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn viewport_moves_are_not_edits() {
        let a = vec![sample_board()];
        let mut b = a.clone();
        b[0].viewport.zoom = 2.0;
        assert!(same_content(&a, &b), "switching boards only writes the viewport");
        b[0].nodes[0].x += 1.0;
        assert!(!same_content(&a, &b), "moving a bubble is an edit");
        assert!(!same_content(&a, &[]), "deleting a board is an edit");
    }
}
