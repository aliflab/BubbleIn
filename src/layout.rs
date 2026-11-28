use crate::model::Kind;
use std::f64::consts::TAU;

/// (center x, center y, width, height)
pub type Rect = (f64, f64, f64, f64);

const GAP: f64 = 24.0;

/// Rough bubble size before the DOM has measured it. Mirrors the CSS in styles.css.
pub fn estimate_size(text: &str, kind: Kind) -> (f64, f64) {
    let (cw, maxw, lh, padx, pady) = match kind {
        Kind::Central => (9.0, 228.0, 22.0, 52.0, 36.0),
        Kind::Connected => (7.6, 208.0, 19.0, 35.0, 23.0),
    };
    let per_line = ((maxw / cw) as usize).max(1);
    let (mut lines, mut longest) = (0, 0);
    for l in text.split('\n') {
        let n = l.chars().count();
        longest = longest.max(n.min(per_line));
        lines += n.max(1).div_ceil(per_line);
    }
    ((longest.max(4) as f64 * cw).min(maxw) + padx, lines.max(1) as f64 * lh + pady)
}

fn overlaps(rects: &[Rect], x: f64, y: f64, (w, h): (f64, f64)) -> bool {
    rects
        .iter()
        .any(|&(rx, ry, rw, rh)| (x - rx).abs() < (w + rw) / 2.0 + GAP && (y - ry).abs() < (h + rh) / 2.0 + GAP)
}

/// Searches rings around `anchor`, starting at `start_angle` and fanning out both ways,
/// for the first spot where a bubble of `size` overlaps nothing.
pub fn find_free_spot(
    rects: &[Rect],
    anchor: (f64, f64),
    size: (f64, f64),
    start_r: f64,
    step: f64,
    start_angle: f64,
) -> (f64, f64) {
    for ring in 0..40 {
        let r = start_r + ring as f64 * step;
        if r <= 0.0 {
            if !overlaps(rects, anchor.0, anchor.1, size) {
                return anchor;
            }
            continue;
        }
        let count = ((TAU * r / 90.0) as usize).max(6);
        for k in 0..count {
            let sign = if k % 2 == 1 { 1.0 } else { -1.0 };
            let a = start_angle + sign * ((k + 1) / 2) as f64 * TAU / count as f64;
            let (x, y) = (anchor.0 + r * a.cos(), anchor.1 + r * a.sin());
            if !overlaps(rects, x, y, size) {
                return (x, y);
            }
        }
    }
    (anchor.0 + start_r, anchor.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_spot_avoids_existing() {
        let mut rects: Vec<Rect> = vec![(0.0, 0.0, 200.0, 60.0)];
        for _ in 0..12 {
            let s = (120.0, 40.0);
            let (x, y) = find_free_spot(&rects, (0.0, 0.0), s, 150.0, 90.0, 0.0);
            assert!(!overlaps(&rects, x, y, s));
            rects.push((x, y, s.0, s.1));
        }
    }

    #[test]
    fn empty_anchor_is_used() {
        assert_eq!(find_free_spot(&[], (5.0, 7.0), (100.0, 40.0), 0.0, 100.0, 0.0), (5.0, 7.0));
    }
}
