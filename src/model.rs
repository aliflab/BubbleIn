use serde::{Deserialize, Serialize};
use std::collections::HashMap;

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
        self.nodes.push(Node { id: id.clone(), text: text.to_string(), kind, x, y, image: None });
        id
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
        }
    }
}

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
    fn duplicate_remaps_ids() {
        let b = sample_board();
        let d = b.duplicate();
        assert_eq!(d.nodes.len(), b.nodes.len());
        assert_eq!(d.edges.len(), b.edges.len());
        assert!(d.nodes.iter().all(|n| b.node(&n.id).is_none()));
        assert!(d.edges.iter().all(|e| d.node(&e.a).is_some() && d.node(&e.b).is_some()));
    }
}
