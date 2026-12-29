use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Central,
    Connected,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Central => "Central",
            Kind::Connected => "Connected",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub id: String,
    pub text: String,
    pub kind: Kind,
    /// Center of the bubble in world coordinates.
    pub x: f64,
    pub y: f64,
    /// Small JPEG data URL for image bubbles (kept small: it lives in localStorage).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// Bubbles sharing a group id are selected and moved together.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// Fill and text colors (#rrggbb); None = the default look for its kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_color: Option<String>,
    /// Hyperlink opened on double-click (always http(s) or mailto, see `safe_url`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

/// Undirected relationship between two nodes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Edge {
    pub id: String,
    pub a: String,
    pub b: String,
    #[serde(default)]
    pub label: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Viewport {
    pub x: f64,
    pub y: f64,
    pub zoom: f64,
}

impl Default for Viewport {
    fn default() -> Self {
        Self { x: 0.0, y: 0.0, zoom: 1.0 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Board {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub nodes: Vec<Node>,
    #[serde(default)]
    pub edges: Vec<Edge>,
    #[serde(default)]
    pub viewport: Viewport,
    /// Background color (#rrggbb) of each group that has one, by group id.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub group_colors: HashMap<String, String>,
}

/// Black or white, whichever reads better on `bg` (#rrggbb); None if `bg` isn't that format.
pub fn contrast_text(bg: &str) -> Option<&'static str> {
    let h = bg.strip_prefix('#').filter(|h| h.len() == 6)?;
    let c = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok().map(f64::from);
    let lum = 0.299 * c(0)? + 0.587 * c(2)? + 0.114 * c(4)?;
    Some(if lum > 150.0 { "#1d2130" } else { "#ffffff" })
}

/// Normalizes a typed link: bare domains get https://; anything but http(s)/mailto (e.g. javascript:) is refused.
pub fn safe_url(s: &str) -> Option<String> {
    let s = s.trim();
    let scheme = s.split_once(':').map(|(a, _)| a.to_ascii_lowercase());
    match scheme.as_deref() {
        _ if s.is_empty() || s.chars().any(char::is_whitespace) => None,
        Some("http" | "https" | "mailto") => Some(s.to_string()),
        // "example.com:8080/x" has a colon but no scheme
        Some(a) if !a.contains('.') => None,
        _ => Some(format!("https://{s}")),
    }
}

pub fn new_id(prefix: &str) -> String {
    #[cfg(target_arch = "wasm32")]
    {
        let r = || (js_sys::Math::random() * 4294967296.0) as u32;
        format!("{prefix}{:08x}{:08x}", r(), r())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::sync::atomic::{AtomicU64, Ordering};
        static N: AtomicU64 = AtomicU64::new(1);
        format!("{prefix}{:016x}", N.fetch_add(1, Ordering::Relaxed))
    }
}

impl Board {
    pub fn new(name: &str) -> Self {
        Self {
            id: new_id("b_"),
            name: name.to_string(),
            nodes: vec![],
            edges: vec![],
            viewport: Viewport::default(),
            group_colors: HashMap::new(),
        }
    }

    pub fn node(&self, id: &str) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }

    pub fn node_mut(&mut self, id: &str) -> Option<&mut Node> {
        self.nodes.iter_mut().find(|n| n.id == id)
    }

    pub fn add_node(&mut self, text: &str, kind: Kind, x: f64, y: f64) -> String {
        let id = new_id("n_");
        self.nodes.push(Node { id: id.clone(), text: text.to_string(), kind, x, y, image: None, group: None, color: None, text_color: None, url: None });
        id
    }

    /// `ids` plus every other member of their groups, in board order (unknown ids dropped).
    pub fn with_groups(&self, ids: &[String]) -> Vec<String> {
        let groups: HashSet<&str> = self.nodes.iter().filter(|n| ids.contains(&n.id)).filter_map(|n| n.group.as_deref()).collect();
        self.nodes
            .iter()
            .filter(|n| ids.contains(&n.id) || n.group.as_deref().is_some_and(|g| groups.contains(g)))
            .map(|n| n.id.clone())
            .collect()
    }

    /// Puts `ids` in one new group (Some) or takes them out of any group (None).
    pub fn set_group(&mut self, ids: &[String], group: Option<String>) {
        for n in self.nodes.iter_mut().filter(|n| ids.contains(&n.id)) {
            n.group = group.clone();
        }
        let used: HashSet<&str> = self.nodes.iter().filter_map(|n| n.group.as_deref()).collect();
        self.group_colors.retain(|g, _| used.contains(g.as_str()));
    }

    /// Returns the new edge id, or None for self-links, unknown nodes or an existing link.
    pub fn connect(&mut self, a: &str, b: &str) -> Option<String> {
        let exists = self
            .edges
            .iter()
            .any(|e| (e.a == a && e.b == b) || (e.a == b && e.b == a));
        if a == b || exists || self.node(a).is_none() || self.node(b).is_none() {
            return None;
        }
        let id = new_id("e_");
        self.edges.push(Edge { id: id.clone(), a: a.into(), b: b.into(), label: String::new() });
        Some(id)
    }

    pub fn disconnect(&mut self, edge_id: &str) {
        self.edges.retain(|e| e.id != edge_id);
    }

    pub fn delete_nodes(&mut self, ids: &[String]) {
        self.nodes.retain(|n| !ids.contains(&n.id));
        self.edges.retain(|e| !ids.contains(&e.a) && !ids.contains(&e.b));
    }

    /// Combines `others` into `into`: texts are appended (one per line), the first image is kept,
    /// the result is central if any part was, and all links move to `into` (self-links dropped,
    /// duplicates folded with their labels kept).
    /// Undoes a merge: splits a bubble's text at blank lines (or at every line if there are none).
    /// The first piece stays in the bubble, with its image; each other piece becomes a new bubble
    /// of the same kind at the same spot, with the same links and labels. Returns the new ids.
    pub fn split(&mut self, id: &str) -> Vec<String> {
        let Some(n) = self.node(id).cloned() else { return vec![] };
        let text = n.text.replace("\r\n", "\n");
        let text = text.trim();
        let sep = if text.lines().any(|l| l.trim().is_empty()) { "\n\n" } else { "\n" };
        let parts: Vec<&str> = text.split(sep).map(str::trim).filter(|p| !p.is_empty()).collect();
        if parts.len() < 2 {
            return vec![];
        }
        self.node_mut(id).unwrap().text = parts[0].to_string();
        let links: Vec<(String, String)> = self
            .edges
            .iter()
            .filter_map(|e| if e.a == id { Some((e.b.clone(), e.label.clone())) } else if e.b == id { Some((e.a.clone(), e.label.clone())) } else { None })
            .collect();
        parts[1..]
            .iter()
            .map(|t| {
                let new = self.add_node(t, n.kind, n.x, n.y);
                self.node_mut(&new).unwrap().group = n.group.clone();
                for (other, label) in &links {
                    if self.connect(other, &new).is_some() {
                        self.edges.last_mut().unwrap().label = label.clone();
                    }
                }
                new
            })
            .collect()
    }

    pub fn merge(&mut self, into: &str, others: &[String]) {
        let others: Vec<String> = others.iter().filter(|o| *o != into && self.node(o).is_some()).cloned().collect();
        let Some(target) = self.node(into).cloned() else { return };
        if others.is_empty() {
            return;
        }
        let mut merged = target;
        for o in &others {
            let n = self.node(o).unwrap();
            if !n.text.trim().is_empty() {
                merged.text = if merged.text.trim().is_empty() { n.text.clone() } else { format!("{}\n{}", merged.text, n.text) };
            }
            merged.image = merged.image.or_else(|| n.image.clone());
            if n.kind == Kind::Central {
                merged.kind = Kind::Central;
            }
        }
        *self.node_mut(into).unwrap() = merged;

        let mut kept: Vec<Edge> = vec![];
        for mut e in std::mem::take(&mut self.edges) {
            if others.contains(&e.a) { e.a = into.to_string(); }
            if others.contains(&e.b) { e.b = into.to_string(); }
            if e.a == e.b {
                continue;
            }
            match kept.iter_mut().find(|k| (k.a == e.a && k.b == e.b) || (k.a == e.b && k.b == e.a)) {
                Some(k) if k.label.trim().is_empty() => k.label = e.label,
                Some(k) if !e.label.trim().is_empty() && k.label != e.label => k.label = format!("{} / {}", k.label, e.label),
                Some(_) => {}
                None => kept.push(e),
            }
        }
        self.edges = kept;
        self.nodes.retain(|n| !others.contains(&n.id));
    }

    pub fn neighbors<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.edges.iter().filter_map(move |e| {
            if e.a == id {
                Some(e.b.as_str())
            } else if e.b == id {
                Some(e.a.as_str())
            } else {
                None
            }
        })
    }

    /// Bubbles reachable from `id`: (direct neighbours, those further out). Other central
    /// bubbles are counted but not walked through, since they are hubs of their own.
    pub fn reach(&self, id: &str) -> (usize, usize) {
        let mut seen: HashSet<&str> = HashSet::from([id]);
        let mut frontier = vec![id];
        let mut counts = (0, 0);
        let mut frontier_is_start = true;
        while !frontier.is_empty() {
            let mut next = Vec::new();
            for n in frontier {
                if n != id && self.node(n).is_some_and(|n| n.kind == Kind::Central) {
                    continue;
                }
                next.extend(self.neighbors(n).filter(|m| seen.insert(m)));
            }
            if frontier_is_start { counts.0 = next.len() } else { counts.1 += next.len() }
            frontier_is_start = false;
            frontier = next;
        }
        counts
    }

    /// Deep copy with fresh ids for the board, nodes and edges.
    pub fn duplicate(&self) -> Board {
        let map: HashMap<&str, String> =
            self.nodes.iter().map(|n| (n.id.as_str(), new_id("n_"))).collect();
        Board {
            id: new_id("b_"),
            name: format!("{} copy", self.name),
            nodes: self
                .nodes
                .iter()
                .map(|n| Node { id: map[n.id.as_str()].clone(), ..n.clone() })
                .collect(),
            edges: self
                .edges
                .iter()
                .filter_map(|e| {
                    Some(Edge {
                        id: new_id("e_"),
                        a: map.get(e.a.as_str())?.clone(),
                        b: map.get(e.b.as_str())?.clone(),
                        label: e.label.clone(),
                    })
                })
                .collect(),
            viewport: self.viewport,
            group_colors: self.group_colors.clone(),
        }
    }
}

/// One board change asked for by the AI. Ids are existing bubble ids or the `ref` of an earlier `add`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
    Add {
        #[serde(rename = "ref", default)]
        key: Option<String>,
        text: String,
        #[serde(default)]
        kind: Option<Kind>,
        #[serde(default)]
        parent: Option<String>,
    },
    Edit { id: String, text: String },
    Delete { id: String },
    Connect { a: String, b: String, #[serde(default)] label: Option<String> },
    Disconnect { a: String, b: String },
    #[serde(rename = "kind")]
    SetKind { id: String, kind: Kind },
    /// Some("") resets a color; None leaves it.
    Color { id: String, #[serde(default)] color: Option<String>, #[serde(default)] text_color: Option<String> },
    /// "" removes the link; anything `safe_url` refuses is skipped.
    Link { id: String, url: String },
    Group { ids: Vec<String> },
    Ungroup { ids: Vec<String> },
    RenameBoard { name: String },
}

#[derive(Default, Debug, PartialEq)]
pub struct OpSummary {
    pub added: usize,
    pub edited: usize,
    pub deleted: usize,
    pub linked: usize,
    pub unlinked: usize,
    pub recolored: usize,
    pub grouped: usize,
    pub renamed: bool,
    pub skipped: usize,
}

impl OpSummary {
    pub fn changed(&self) -> bool {
        *self != OpSummary { skipped: self.skipped, ..Default::default() }
    }
}

impl std::fmt::Display for OpSummary {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let n = |c: usize, one: &str, many: &str| match c { 0 => None, 1 => Some(format!("1 {one}")), c => Some(format!("{c} {many}")) };
        let parts: Vec<String> = [
            n(self.added, "bubble added", "bubbles added"),
            n(self.edited, "edited", "edited"),
            n(self.deleted, "deleted", "deleted"),
            n(self.linked, "link added", "links added"),
            n(self.unlinked, "link removed", "links removed"),
            n(self.recolored, "recolored", "recolored"),
            n(self.grouped, "group changed", "groups changed"),
            self.renamed.then(|| "board renamed".to_string()),
            n(self.skipped, "change skipped (unknown bubble or bad value)", "changes skipped (unknown bubble or bad value)"),
        ]
        .into_iter()
        .flatten()
        .collect();
        if parts.is_empty() { write!(f, "No changes") } else { write!(f, "{}", parts.join(" · ")) }
    }
}

/// "#rrggbb" lowercased; anything else is rejected (the value goes into a style attribute).
pub fn hex_color(c: &str) -> Option<String> {
    let h = c.trim().strip_prefix('#')?;
    (h.len() == 6 && h.chars().all(|c| c.is_ascii_hexdigit())).then(|| format!("#{}", h.to_ascii_lowercase()))
}

/// The `max` colors used most across `boards` (bubbles, text, groups), most used first, without those in `skip`.
pub fn frequent_colors(boards: &[Board], skip: &[&str], max: usize) -> Vec<String> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for b in boards {
        let nodes = b.nodes.iter().flat_map(|n| [&n.color, &n.text_color]).flatten();
        for c in nodes.chain(b.group_colors.values()).filter(|c| !skip.contains(&c.as_str())) {
            *counts.entry(c).or_default() += 1;
        }
    }
    let mut colors: Vec<_> = counts.into_iter().collect();
    colors.sort_by_key(|&(c, n)| (std::cmp::Reverse(n), c));
    colors.into_iter().take(max).map(|(c, _)| c.to_string()).collect()
}

/// Ok(None) = leave as is; Ok(Some(None)) = reset; Err = invalid.
fn color_change(c: &Option<String>) -> Result<Option<Option<String>>, ()> {
    match c.as_deref().map(str::trim) {
        None => Ok(None),
        Some("" | "default" | "none") => Ok(Some(None)),
        Some(v) => hex_color(v).map(|h| Some(Some(h))).ok_or(()),
    }
}

impl Board {
    fn resolve(&self, refs: &HashMap<String, String>, id: &str) -> Option<String> {
        refs.get(id).cloned().or_else(|| self.node(id).map(|n| n.id.clone()))
    }

    /// Applies AI ops, skipping (and counting) any that name unknown bubbles or bad values.
    /// `add(board, text, kind, parent)` places a new bubble (linked to `parent` if given) and returns its id.
    pub fn apply_ops(&mut self, ops: &[Op], mut add: impl FnMut(&mut Board, &str, Kind, Option<&str>) -> String) -> OpSummary {
        let mut refs = HashMap::new();
        let mut s = OpSummary::default();
        for op in ops {
            let ok = match op {
                Op::Add { key, text, kind, parent } => {
                    let text = text.trim();
                    let parent = parent.as_deref().and_then(|p| self.resolve(&refs, p));
                    if text.is_empty() {
                        false
                    } else {
                        let kind = kind.unwrap_or(if parent.is_some() { Kind::Connected } else { Kind::Central });
                        let id = add(self, text, kind, parent.as_deref());
                        if let Some(k) = key {
                            refs.insert(k.clone(), id);
                        }
                        s.added += 1;
                        true
                    }
                }
                Op::Edit { id, text } => match (self.resolve(&refs, id), text.trim()) {
                    (Some(id), t) if !t.is_empty() => {
                        self.node_mut(&id).unwrap().text = t.to_string();
                        s.edited += 1;
                        true
                    }
                    _ => false,
                },
                Op::Delete { id } => match self.resolve(&refs, id) {
                    Some(id) => {
                        self.delete_nodes(&[id]);
                        s.deleted += 1;
                        true
                    }
                    None => false,
                },
                Op::Connect { a, b, label } => match (self.resolve(&refs, a), self.resolve(&refs, b)) {
                    (Some(a), Some(b)) if a != b => {
                        self.connect(&a, &b);
                        if let Some(l) = label {
                            if let Some(e) = self.edges.iter_mut().find(|e| (e.a == a && e.b == b) || (e.a == b && e.b == a)) {
                                e.label = l.trim().to_string();
                            }
                        }
                        s.linked += 1;
                        true
                    }
                    _ => false,
                },
                Op::Disconnect { a, b } => match (self.resolve(&refs, a), self.resolve(&refs, b)) {
                    (Some(a), Some(b)) => {
                        let before = self.edges.len();
                        self.edges.retain(|e| !((e.a == a && e.b == b) || (e.a == b && e.b == a)));
                        s.unlinked += before - self.edges.len();
                        before != self.edges.len()
                    }
                    _ => false,
                },
                Op::SetKind { id, kind } => match self.resolve(&refs, id) {
                    Some(id) => {
                        self.node_mut(&id).unwrap().kind = *kind;
                        s.edited += 1;
                        true
                    }
                    None => false,
                },
                Op::Color { id, color, text_color } => match (self.resolve(&refs, id), color_change(color), color_change(text_color)) {
                    (Some(id), Ok(c), Ok(t)) => {
                        let n = self.node_mut(&id).unwrap();
                        if let Some(c) = c {
                            n.color = c;
                        }
                        if let Some(t) = t {
                            n.text_color = t;
                        }
                        s.recolored += 1;
                        true
                    }
                    _ => false,
                },
                Op::Link { id, url } => {
                    let url = if url.trim().is_empty() { Some(None) } else { safe_url(url).map(Some) };
                    match (self.resolve(&refs, id), url) {
                        (Some(id), Some(u)) => {
                            self.node_mut(&id).unwrap().url = u;
                            s.edited += 1;
                            true
                        }
                        _ => false,
                    }
                }
                Op::Group { ids } | Op::Ungroup { ids } => {
                    let ids: Vec<String> = ids.iter().filter_map(|i| self.resolve(&refs, i)).collect();
                    let grouping = matches!(op, Op::Group { .. });
                    if ids.is_empty() || (grouping && ids.len() < 2) {
                        false
                    } else {
                        self.set_group(&ids, grouping.then(|| new_id("g_")));
                        s.grouped += 1;
                        true
                    }
                }
                Op::RenameBoard { name } if !name.trim().is_empty() => {
                    self.name = name.trim().to_string();
                    s.renamed = true;
                    true
                }
                Op::RenameBoard { .. } => false,
            };
            if !ok {
                s.skipped += 1;
            }
        }
        s
    }
}

#[cfg(test)] // test fixture only; new users start on an empty board
pub fn sample_board() -> Board {
    use Kind::*;
    let mut b = Board::new("AWS Architecture");
    let web = b.add_node("Web Application", Central, -280.0, 0.0);
    let data = b.add_node("Data Platform", Central, 280.0, 0.0);
    let alb = b.add_node("Application\nLoad Balancer", Connected, -540.0, -150.0);
    let ec2 = b.add_node("EC2 Auto Scaling", Connected, -600.0, 30.0);
    let cf = b.add_node("CloudFront CDN", Connected, -460.0, 190.0);
    let s3 = b.add_node("S3 Bucket", Connected, 0.0, -180.0);
    let rds = b.add_node("RDS PostgreSQL", Connected, 0.0, 180.0);
    let glue = b.add_node("Glue ETL jobs", Connected, 540.0, -150.0);
    let athena = b.add_node("Athena queries", Connected, 600.0, 30.0);
    let qs = b.add_node("QuickSight dashboards", Connected, 470.0, 200.0);
    for (x, y) in [
        (&web, &alb), (&web, &ec2), (&web, &cf), (&web, &s3), (&web, &rds),
        (&data, &s3), (&data, &rds), (&data, &glue), (&data, &athena),
        (&athena, &qs), (&glue, &s3), (&cf, &s3), (&web, &data),
    ] {
        b.connect(x, y);
    }
    if let Some(e) = b.edges.last_mut() {
        e.label = "feeds events".into();
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connect_rejects_self_duplicate_and_unknown() {
        let mut b = Board::new("t");
        let a = b.add_node("a", Kind::Central, 0.0, 0.0);
        let c = b.add_node("c", Kind::Connected, 0.0, 0.0);
        assert!(b.connect(&a, &c).is_some());
        assert!(b.connect(&c, &a).is_none(), "reverse duplicate");
        assert!(b.connect(&a, &a).is_none(), "self link");
        assert!(b.connect(&a, "nope").is_none(), "unknown node");
        assert_eq!(b.edges.len(), 1);
    }

    #[test]
    fn delete_removes_incident_edges_only() {
        let mut b = Board::new("t");
        let a = b.add_node("a", Kind::Central, 0.0, 0.0);
        let x = b.add_node("x", Kind::Connected, 0.0, 0.0);
        let y = b.add_node("y", Kind::Connected, 0.0, 0.0);
        b.connect(&a, &x);
        b.connect(&x, &y);
        b.connect(&a, &y);
        b.delete_nodes(&[x.clone()]);
        assert_eq!(b.nodes.len(), 2);
        assert_eq!(b.edges.len(), 1);
        assert_eq!(b.neighbors(&a).collect::<Vec<_>>(), vec![y.as_str()]);
    }

    #[test]
    fn apply_ops_resolves_refs_and_skips_bad_ones() {
        let mut b = Board::new("t");
        let old = b.add_node("Old", Kind::Connected, 0.0, 0.0);
        let json = r##"[
            {"op":"add","ref":"c","text":"AWS","kind":"central"},
            {"op":"add","ref":"s3","text":"S3","parent":"c"},
            {"op":"connect","a":"s3","b":"OLD","label":"stores"},
            {"op":"color","id":"s3","color":"#FF0000"},
            {"op":"color","id":"s3","color":"red;position:fixed"},
            {"op":"edit","id":"nope","text":"x"},
            {"op":"group","ids":["c","s3"]},
            {"op":"rename_board","name":"Cloud"}
        ]"##
        .replace("OLD", &old);
        let ops: Vec<Op> = serde_json::from_str(&json).unwrap();
        let s = b.apply_ops(&ops, |b, text, kind, parent| {
            let id = b.add_node(text, kind, 0.0, 0.0);
            if let Some(p) = parent {
                b.connect(p, &id);
            }
            id
        });
        assert_eq!((s.added, s.linked, s.recolored, s.grouped, s.skipped, s.renamed), (2, 1, 1, 1, 2, true));
        let s3 = b.nodes.iter().find(|n| n.text == "S3").unwrap();
        let aws = b.nodes.iter().find(|n| n.text == "AWS").unwrap();
        assert_eq!((aws.kind, s3.kind, s3.color.as_deref()), (Kind::Central, Kind::Connected, Some("#ff0000")));
        assert!(s3.group.is_some() && s3.group == aws.group);
        assert!(b.edges.iter().any(|e| e.a == aws.id && e.b == s3.id));
        assert!(b.edges.iter().any(|e| e.a == s3.id && e.b == old && e.label == "stores"));
        assert_eq!(b.name, "Cloud");
        assert!(s.to_string().starts_with("2 bubbles added"), "{s}");
        assert!(s.changed() && !OpSummary { skipped: 3, ..Default::default() }.changed());
    }

    #[test]
    fn apply_ops_sets_and_clears_links() {
        let mut b = Board::new("t");
        let a = b.add_node("A", Kind::Central, 0.0, 0.0);
        let json = r#"[
            {"op":"link","id":"A","url":"rust-lang.org"},
            {"op":"link","id":"A","url":"javascript:alert(1)"}
        ]"#.replace("\"A\"", &format!("\"{a}\""));
        let ops: Vec<Op> = serde_json::from_str(&json).unwrap();
        let s = b.apply_ops(&ops, |_, _, _, _| unreachable!());
        assert_eq!((s.edited, s.skipped), (1, 1));
        assert_eq!(b.node(&a).unwrap().url.as_deref(), Some("https://rust-lang.org"));
        let clear: Vec<Op> = serde_json::from_str(&format!(r#"[{{"op":"link","id":"{a}","url":""}}]"#)).unwrap();
        b.apply_ops(&clear, |_, _, _, _| unreachable!());
        assert_eq!(b.node(&a).unwrap().url, None);
    }

    #[test]
    fn safe_url_allows_only_web_links() {
        assert_eq!(safe_url(" example.com/a "), Some("https://example.com/a".into()));
        assert_eq!(safe_url("HTTPS://x.io"), Some("HTTPS://x.io".into()));
        assert_eq!(safe_url("mailto:a@b.c"), Some("mailto:a@b.c".into()));
        assert_eq!(safe_url("example.com:8080/x"), Some("https://example.com:8080/x".into()));
        assert_eq!(safe_url("javascript:alert(1)"), None);
        assert_eq!(safe_url("data:text/html,x"), None);
        assert_eq!(safe_url("two words"), None);
        assert_eq!(safe_url(""), None);
    }

    #[test]
    fn contrast_text_picks_readable_ink() {
        assert_eq!(contrast_text("#ffffff"), Some("#1d2130"));
        assert_eq!(contrast_text("#1d2130"), Some("#ffffff"));
        assert_eq!(contrast_text("#facc15"), Some("#1d2130"));
        assert_eq!(contrast_text("red"), None);
    }

    #[test]
    fn frequent_colors_ranks_across_boards() {
        let (mut a, mut b) = (Board::new("a"), Board::new("b"));
        for (board, fill, text) in [(&mut a, "#111111", "#ffffff"), (&mut b, "#222222", "#111111")] {
            board.add_node("n", Kind::Connected, 0.0, 0.0);
            board.nodes[0].color = Some(fill.into());
            board.nodes[0].text_color = Some(text.into());
        }
        b.group_colors.insert("g".into(), "#333333".into());
        assert_eq!(frequent_colors(&[a, b], &["#ffffff"], 2), ["#111111", "#222222"]);
    }

    #[test]
    fn ungroup_drops_group_color() {
        let mut b = Board::new("t");
        let ids = vec![b.add_node("a", Kind::Connected, 0.0, 0.0), b.add_node("b", Kind::Connected, 0.0, 0.0)];
        b.set_group(&ids, Some("g".into()));
        b.group_colors.insert("g".into(), "#ff0000".into());
        b.set_group(&ids, None);
        assert!(b.group_colors.is_empty());
    }

    #[test]
    fn groups_expand_selection_and_ungroup() {
        let mut b = Board::new("t");
        let [a, c, d] = ["a", "c", "d"].map(|t| b.add_node(t, Kind::Connected, 0.0, 0.0));
        b.set_group(&[a.clone(), c.clone()], Some("g".into()));
        assert_eq!(b.with_groups(&[c.clone()]), vec![a.clone(), c.clone()]);
        assert_eq!(b.with_groups(&[d.clone()]), vec![d.clone()]);
        b.set_group(&[a.clone()], None);
        assert_eq!(b.with_groups(&[c.clone()]), vec![c.clone()]);
    }

    #[test]
    fn split_copies_links_and_undoes_merge() {
        let mut b = Board::new("t");
        let hub = b.add_node("hub", Kind::Central, 0.0, 0.0);
        let x = b.add_node("x\ny\n\n", Kind::Connected, 0.0, 0.0);
        b.connect(&hub, &x);
        b.edges[0].label = "uses".into();
        let new = b.split(&x);
        assert_eq!(new.len(), 1);
        assert_eq!((b.node(&x).unwrap().text.as_str(), b.node(&new[0]).unwrap().text.as_str()), ("x", "y"));
        assert!(b.edges.iter().any(|e| e.a == hub && e.b == new[0] && e.label == "uses"));

        let p = b.add_node("a\nstill a\n\nb", Kind::Connected, 0.0, 0.0);
        let new = b.split(&p);
        assert_eq!((b.node(&p).unwrap().text.as_str(), b.node(&new[0]).unwrap().text.as_str()), ("a\nstill a", "b"));
        assert!(b.split(&hub).is_empty(), "one line: nothing to split");
    }

    #[test]
    fn merge_combines_text_and_moves_links() {
        let mut b = Board::new("t");
        let hub = b.add_node("hub", Kind::Central, 0.0, 0.0);
        let x = b.add_node("x", Kind::Connected, 0.0, 0.0);
        let y = b.add_node("y", Kind::Connected, 0.0, 0.0);
        let z = b.add_node("z", Kind::Connected, 0.0, 0.0);
        b.connect(&hub, &x);
        b.connect(&hub, &y);
        b.connect(&x, &y); // becomes a self-link: dropped
        b.connect(&y, &z);
        b.edges[1].label = "uses".into(); // hub–y, folds into hub–x
        b.node_mut(&y).unwrap().image = Some("img".into());
        b.merge(&x, &[y.clone()]);
        assert_eq!(b.nodes.len(), 3);
        let m = b.node(&x).unwrap();
        assert_eq!((m.text.as_str(), m.kind, m.image.as_deref()), ("x\ny", Kind::Connected, Some("img")));
        assert_eq!(b.edges.len(), 2, "{:?}", b.edges);
        let hx = b.edges.iter().find(|e| e.a == hub || e.b == hub).unwrap();
        assert_eq!(hx.label, "uses");
        assert!(b.edges.iter().any(|e| (e.a == x && e.b == z) || (e.a == z && e.b == x)));
    }

    #[test]
    fn merge_many_centrals_and_ignores_bad_ids() {
        let mut b = Board::new("t");
        let a = b.add_node("A", Kind::Central, 0.0, 0.0);
        let c = b.add_node("C", Kind::Central, 0.0, 0.0);
        let d = b.add_node("D", Kind::Connected, 0.0, 0.0);
        b.merge(&d, &[a.clone(), c.clone(), d.clone(), "nope".into()]);
        assert_eq!(b.nodes.len(), 1);
        assert_eq!(b.nodes[0].text, "D\nA\nC");
        assert_eq!(b.nodes[0].kind, Kind::Central);
    }

    #[test]
    fn duplicate_remaps_ids() {
        let b = sample_board();
        let d = b.duplicate();
        assert_eq!(d.nodes.len(), b.nodes.len());
        assert_eq!(d.edges.len(), b.edges.len());
        assert!(d.nodes.iter().all(|n| b.node(&n.id).is_none()));
        assert!(d.edges.iter().all(|e| d.node(&e.a).is_some() && d.node(&e.b).is_some()));
    }

    #[test]
    fn reach_counts_levels_and_stops_at_other_hubs() {
        let mut b = Board::new("t");
        let [hub, a, a1, a2, other, o1] = ["hub", "a", "a1", "a2", "other", "o1"]
            .map(|t| b.add_node(t, if t == "hub" || t == "other" { Kind::Central } else { Kind::Connected }, 0.0, 0.0));
        b.connect(&hub, &a);
        b.connect(&a, &a1);
        b.connect(&a1, &a2);
        b.connect(&a2, &hub); // cycle back to the start is not double-counted
        b.connect(&a, &other);
        b.connect(&other, &o1); // behind another hub: not counted
        assert_eq!(b.reach(&hub), (2, 2)); // a, a2 | a1, other
        assert_eq!(b.reach(&o1), (1, 0));
    }
}
