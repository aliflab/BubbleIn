use crate::model::Board;
use std::borrow::Cow;

const HEADER: [&str; 8] = [
    "Board", "Node ID", "Node Text", "Node Type",
    "Connected Node ID", "Connected Node Text", "Relationship", "Edge ID",
];

fn field(s: &str) -> Cow<'_, str> {
    if s.contains([',', '"', '\r', '\n']) {
        Cow::Owned(format!("\"{}\"", s.replace('"', "\"\"")))
    } else {
        Cow::Borrowed(s)
    }
}

fn push_row(out: &mut String, cols: &[&str]) {
    let row: Vec<Cow<str>> = cols.iter().map(|c| field(c)).collect();
    out.push_str(&row.join(","));
    out.push_str("\r\n");
}

/// One row per (node, incident edge); isolated nodes get one row with empty link columns.
/// Starts with a UTF-8 BOM so Excel detects the encoding.
pub fn board_to_csv(b: &Board) -> String {
    let mut out = String::from("\u{FEFF}");
    push_row(&mut out, &HEADER);
    for n in &b.nodes {
        let mut linked = false;
        for e in b.edges.iter().filter(|e| e.a == n.id || e.b == n.id) {
            linked = true;
            let other_id = if e.a == n.id { &e.b } else { &e.a };
            let other = b.node(other_id);
            let rel = if e.label.trim().is_empty() {
                format!("{} ↔ {}", n.kind.label(), other.map_or("?", |o| o.kind.label()))
            } else {
                e.label.clone()
            };
            push_row(&mut out, &[
                &b.name, &n.id, &n.text, n.kind.label(), other_id,
                other.map_or("", |o| o.text.as_str()), &rel, &e.id,
            ]);
        }
        if !linked {
            push_row(&mut out, &[&b.name, &n.id, &n.text, n.kind.label(), "", "", "", ""]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Kind;

    #[test]
    fn escapes_and_rows() {
        let mut b = Board::new("My, \"Board\"");
        let a = b.add_node("Line1\nLine2", Kind::Central, 0.0, 0.0);
        let x = b.add_node("plain", Kind::Connected, 0.0, 0.0);
        let y = b.add_node("y", Kind::Connected, 0.0, 0.0);
        b.add_node("lonely", Kind::Connected, 0.0, 0.0);
        b.connect(&a, &x);
        b.connect(&a, &y).unwrap();
        b.edges[1].label = "uses, a lot".into();
        let csv = board_to_csv(&b);
        assert!(csv.starts_with('\u{FEFF}'));
        let rows: Vec<&str> = csv.trim_start_matches('\u{FEFF}').split("\r\n").collect();
        // header + a×2 + x + y + lonely, then trailing empty
        assert_eq!(rows.len(), 7, "{rows:?}");
        assert!(rows[1].starts_with("\"My, \"\"Board\"\"\","));
        assert!(rows[1].contains("\"Line1\nLine2\""));
        assert!(rows[2].contains("\"uses, a lot\""));
        assert!(rows[1].contains("Central ↔ Connected"));
        assert!(rows[5].ends_with("lonely,Connected,,,,"));
    }
}
