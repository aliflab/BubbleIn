use crate::layout;
use crate::model::{hex_color, new_id, safe_url, Board, Kind};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

const HEADER: [&str; 16] = [
    "Board", "Node ID", "Node Text", "Node Type",
    "Connected Node ID", "Connected Node Text", "Relationship", "Edge ID", "X", "Y", "Link",
    "Group", "Color", "Text Color", "Group Color", "Image",
];

/// Only base64 picture data URLs may become an <img src> on import.
pub(crate) fn image_url(s: &str) -> Option<String> {
    let s = s.trim();
    let data = ["jpeg", "png", "webp", "gif"].iter().find_map(|t| s.strip_prefix(&format!("data:image/{t};base64,")))?;
    (!data.is_empty() && data.bytes().all(|c| c.is_ascii_alphanumeric() || b"+/=".contains(&c))).then(|| s.to_string())
}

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
        let (x, y) = (n.x.to_string(), n.y.to_string());
        let link = n.url.as_deref().unwrap_or("");
        let s = |o: &Option<String>| o.clone().unwrap_or_default();
        let group = s(&n.group);
        let style = [link, &group, &s(&n.color), &s(&n.text_color), &s(&n.group.as_ref().and_then(|g| b.group_colors.get(g).cloned()))]
            .map(str::to_string);
        let style: Vec<&str> = style.iter().map(String::as_str).collect();
        let mut linked = false;
        // The picture goes on the bubble's first row only (import reads that row), to keep the file small.
        let mut image = n.image.as_deref().unwrap_or("");
        for e in b.edges.iter().filter(|e| e.a == n.id || e.b == n.id) {
            linked = true;
            let other_id = if e.a == n.id { &e.b } else { &e.a };
            let other = b.node(other_id);
            let rel = if e.label.trim().is_empty() {
                format!("{} ↔ {}", n.kind.label(), other.map_or("?", |o| o.kind.label()))
            } else {
                e.label.clone()
            };
            push_row(&mut out, &[&[b.name.as_str(),
                &n.id, &n.text, n.kind.label(), other_id,
                other.map_or("", |o| o.text.as_str()), &rel, &e.id, &x, &y,
            ][..], &style, &[std::mem::take(&mut image)]].concat());
        }
        if !linked {
            push_row(&mut out, &[&[b.name.as_str(), &n.id, &n.text, n.kind.label(), "", "", "", "", &x, &y][..], &style, &[image]].concat());
        }
    }
    out
}

/// RFC 4180 rows: quoted fields, "" escapes, embedded newlines, CRLF or LF. Strips a BOM.
fn parse_rows(s: &str) -> Vec<Vec<String>> {
    let mut rows = vec![];
    let (mut row, mut cur) = (vec![], String::new());
    let (mut quoted, mut any) = (false, false);
    let mut it = s.trim_start_matches('\u{FEFF}').chars().peekable();
    while let Some(c) = it.next() {
        if quoted {
            match c {
                '"' if it.peek() == Some(&'"') => { it.next(); cur.push('"'); }
                '"' => quoted = false,
                _ => cur.push(c),
            }
            continue;
        }
        any = true;
        match c {
            '"' => quoted = true,
            ',' => row.push(std::mem::take(&mut cur)),
            '\r' => {}
            '\n' => {
                row.push(std::mem::take(&mut cur));
                rows.push(std::mem::take(&mut row));
                any = false;
            }
            _ => cur.push(c),
        }
    }
    if any || !cur.is_empty() {
        row.push(cur);
        rows.push(row);
    }
    rows
}

/// The label export writes for an unlabeled edge, e.g. "Central ↔ Connected".
fn is_auto_label(s: &str) -> bool {
    let kinds = ["Central", "Connected", "?"];
    s.split_once(" ↔ ").is_some_and(|(a, b)| kinds.contains(&a) && kinds.contains(&b))
}

/// Builds a new board with fresh ids from an exported CSV. Positions come from the X/Y
/// columns; nodes without them (older exports) are laid out automatically.
pub fn csv_to_board(s: &str) -> Result<Board, String> {
    let rows = parse_rows(s);
    let header = rows.first().ok_or("The file is empty")?;
    if header.len() < 8 || header[..8].iter().zip(&HEADER[..8]).any(|(h, e)| h.trim() != *e) {
        return Err("Not a BubbleIn CSV export (unexpected header)".into());
    }
    fn col(r: &[String], i: usize) -> &str { r.get(i).map_or("", |v| v.as_str()) }
    let data: Vec<&Vec<String>> = rows[1..].iter().filter(|r| r.iter().any(|c| !c.is_empty())).collect();
    let name = data.first().map(|r| col(r, 0).trim()).filter(|n| !n.is_empty()).unwrap_or("Imported board");
    let mut b = Board::new(name);

    let mut map: HashMap<String, String> = HashMap::new();
    let mut groups: HashMap<String, String> = HashMap::new();
    let mut unplaced = vec![];
    for r in &data {
        let old = col(r, 1);
        if old.is_empty() || map.contains_key(old) {
            continue;
        }
        let kind = if col(r, 3).trim().eq_ignore_ascii_case("central") { Kind::Central } else { Kind::Connected };
        let pos = col(r, 8).trim().parse::<f64>().ok().zip(col(r, 9).trim().parse::<f64>().ok())
            .filter(|(x, y)| x.is_finite() && y.is_finite());
        let (x, y) = pos.unwrap_or_default();
        let id = b.add_node(col(r, 2), kind, x, y);
        // The file may have been edited by hand: same validation as the Link field.
        let group = Some(col(r, 11).trim()).filter(|g| !g.is_empty())
            .map(|g| groups.entry(g.to_string()).or_insert_with(|| new_id("g_")).clone());
        if let (Some(g), Some(c)) = (&group, hex_color(col(r, 14))) {
            b.group_colors.insert(g.clone(), c);
        }
        let n = b.node_mut(&id).unwrap();
        n.url = safe_url(col(r, 10));
        n.color = hex_color(col(r, 12));
        n.text_color = hex_color(col(r, 13));
        n.group = group;
        n.image = image_url(col(r, 15));
        if pos.is_none() {
            unplaced.push(id.clone());
        }
        map.insert(old.to_string(), id);
    }

    let mut seen = HashSet::new();
    for r in &data {
        let eid = col(r, 7);
        if eid.is_empty() || !seen.insert(eid) {
            continue;
        }
        let (Some(a), Some(c)) = (map.get(col(r, 1)), map.get(col(r, 4))) else { continue };
        if let Some(new_e) = b.connect(a, c) {
            let rel = col(r, 6);
            if !is_auto_label(rel) {
                b.edges.iter_mut().find(|e| e.id == new_e).unwrap().label = rel.to_string();
            }
        }
    }

    layout_unplaced(&mut b, &unplaced);
    Ok(b)
}

/// Centrals first, spread around the origin; others next to their first placed neighbor.
fn layout_unplaced(b: &mut Board, ids: &[String]) {
    if ids.is_empty() {
        return;
    }
    let todo: HashSet<&String> = ids.iter().collect();
    let mut rects: Vec<layout::Rect> = b.nodes.iter().filter(|n| !todo.contains(&n.id))
        .map(|n| { let (w, h) = layout::estimate_size(&n.text, n.kind); (n.x, n.y, w, h) })
        .collect();
    let mut placed: HashSet<String> = b.nodes.iter().filter(|n| !todo.contains(&n.id)).map(|n| n.id.clone()).collect();
    let mut order: Vec<&String> = ids.iter().collect();
    order.sort_by_key(|id| b.node(id).map(|n| n.kind != Kind::Central));
    for id in order {
        let n = b.node(id).unwrap();
        let size = layout::estimate_size(&n.text, n.kind);
        let parent = b.neighbors(id).find(|p| placed.contains(*p)).and_then(|p| b.node(p));
        let (x, y) = match parent {
            Some(p) => {
                let (pw, ph) = layout::estimate_size(&p.text, p.kind);
                layout::find_free_spot(&rects, (p.x, p.y), size, pw.max(ph) / 2.0 + 110.0, 90.0, 0.0)
            }
            None => layout::find_free_spot(&rects, (0.0, 0.0), size, 0.0, 320.0, 0.0),
        };
        rects.push((x, y, size.0, size.1));
        placed.insert(id.clone());
        let n = b.node_mut(id).unwrap();
        (n.x, n.y) = (x, y);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::sample_board;

    #[test]
    fn escapes_and_rows() {
        let mut b = Board::new("My, \"Board\"");
        let a = b.add_node("Line1\nLine2", Kind::Central, 0.0, 0.0);
        let x = b.add_node("plain", Kind::Connected, 0.0, 0.0);
        let y = b.add_node("y", Kind::Connected, 0.0, 0.0);
        b.add_node("lonely", Kind::Connected, 1.5, -2.0);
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
        assert!(rows[5].ends_with("lonely,Connected,,,,,1.5,-2,,,,,,"));
    }

    #[test]
    fn round_trip_keeps_diagram_with_fresh_ids() {
        let mut b = sample_board();
        b.nodes[0].text = "Quote \"x\", line\nbreak".into();
        b.add_node("lonely", Kind::Connected, 900.0, 900.0);
        b.nodes[1].url = Some("https://example.com/a,b".into());
        b.nodes[1].color = Some("#fef3c7".into());
        b.nodes[2].text_color = Some("#ffffff".into());
        b.nodes[0].image = Some("data:image/jpeg;base64,/9j/4AAQ+x==".into());
        let ids = [b.nodes[1].id.clone(), b.nodes[2].id.clone()];
        b.set_group(&ids, Some("g_old".into()));
        b.group_colors.insert("g_old".into(), "#10b981".into());
        let r = csv_to_board(&board_to_csv(&b)).unwrap();
        assert_eq!(r.name, b.name);
        assert_ne!(r.id, b.id);
        assert_eq!(r.nodes.len(), b.nodes.len());
        for (o, n) in b.nodes.iter().zip(&r.nodes) {
            assert_ne!(o.id, n.id);
            assert_eq!((&o.text, o.kind, o.x, o.y, &o.url), (&n.text, n.kind, n.x, n.y, &n.url));
            assert_eq!((&o.color, &o.text_color, o.group.is_some(), &o.image), (&n.color, &n.text_color, n.group.is_some(), &n.image));
        }
        let g = r.nodes[1].group.clone().unwrap();
        assert_ne!(g, "g_old");
        assert_eq!(r.nodes[2].group.as_ref(), Some(&g));
        assert_eq!(r.group_colors.get(&g).map(String::as_str), Some("#10b981"));
        assert_eq!(r.edges.len(), b.edges.len());
        assert!(r.edges.iter().all(|e| b.edges.iter().all(|o| o.id != e.id)));
        let labels: Vec<&str> = r.edges.iter().map(|e| e.label.as_str()).filter(|l| !l.is_empty()).collect();
        assert_eq!(labels, vec!["feeds events"]);
        // same topology, compared by text
        let txt = |bd: &Board, id: &str| bd.node(id).unwrap().text.clone();
        let mut ea: Vec<_> = b.edges.iter().map(|e| { let mut p = [txt(&b, &e.a), txt(&b, &e.b)]; p.sort(); p }).collect();
        let mut eb: Vec<_> = r.edges.iter().map(|e| { let mut p = [txt(&r, &e.a), txt(&r, &e.b)]; p.sort(); p }).collect();
        ea.sort();
        eb.sort();
        assert_eq!(ea, eb);
    }

    #[test]
    fn legacy_csv_without_positions_gets_laid_out() {
        let csv = board_to_csv(&sample_board());
        let legacy: String = csv.split("\r\n")
            .map(|l| { let mut p: Vec<&str> = l.rsplitn(9, ',').collect(); p.reverse(); if p.len() == 9 { p[0].to_string() } else { l.to_string() } })
            .collect::<Vec<_>>().join("\r\n");
        assert!(!legacy.contains(",X,Y"));
        let r = csv_to_board(&legacy).unwrap();
        assert_eq!(r.nodes.len(), 10);
        for (i, a) in r.nodes.iter().enumerate() {
            let sa = layout::estimate_size(&a.text, a.kind);
            for c in &r.nodes[i + 1..] {
                let sc = layout::estimate_size(&c.text, c.kind);
                let apart = (a.x - c.x).abs() >= (sa.0 + sc.0) / 2.0 || (a.y - c.y).abs() >= (sa.1 + sc.1) / 2.0;
                assert!(apart, "{} overlaps {}", a.text, c.text);
            }
        }
    }

    #[test]
    fn imported_links_are_validated() {
        let mut b = Board::new("t");
        b.add_node("a", Kind::Central, 0.0, 0.0);
        b.nodes[0].url = Some("https://ok.io".into());
        b.nodes[0].color = Some("#ffffff".into());
        assert_eq!(image_url(r#"data:image/png;base64,x" onerror="alert(1)"#), None);
        assert_eq!(image_url("data:text/html;base64,PGI+"), None);
        assert!(image_url(" data:image/png;base64,iVBOR= ").is_some());
        let csv = board_to_csv(&b).replace("https://ok.io", "javascript:alert(1)").replace("#ffffff", "red;position:fixed");
        let n = &csv_to_board(&csv).unwrap().nodes[0];
        assert_eq!((&n.url, &n.color), (&None, &None));
    }

    #[test]
    fn rejects_foreign_csv() {
        assert!(csv_to_board("").is_err());
        assert!(csv_to_board("a,b,c\r\n1,2,3\r\n").is_err());
    }
}
