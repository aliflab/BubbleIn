//! Image OCR: Tesseract.js does the reading (see ocr.js); this module decides which
//! pieces of the recognised text are worth a bubble each.
use serde::Deserialize;

#[derive(Deserialize, Default)]
pub struct Line {
    pub text: String,
    pub confidence: f64,
}

#[derive(Deserialize, Default)]
pub struct Para {
    #[serde(default)]
    pub lines: Vec<Line>,
}

/// An image read by OCR, waiting for the user to pick which notes to add.
#[derive(Clone)]
pub struct Review {
    pub name: String,
    pub thumb: String,
    pub suggestions: Vec<String>,
}

#[derive(Deserialize)]
pub struct OcrResult {
    pub thumb: String,
    pub paras: Vec<Para>,
}

mod js {
    use wasm_bindgen::prelude::*;
    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_name = bubbleinOcr, catch)]
        pub fn ocr(file: &web_sys::File) -> Result<js_sys::Promise, JsValue>;
    }
}

pub async fn read_image(file: &web_sys::File) -> Result<OcrResult, String> {
    let err = |e: wasm_bindgen::JsValue| {
        js_sys::Error::from(e).message().as_string().unwrap_or_else(|| "OCR failed".into())
    };
    let promise = js::ocr(file).map_err(|_| "The OCR script is missing".to_string())?;
    let json = wasm_bindgen_futures::JsFuture::from(promise).await.map_err(err)?;
    serde_json::from_str(&json.as_string().unwrap_or_default()).map_err(|e| e.to_string())
}

const MIN_CONFIDENCE: f64 = 55.0;
const MAX_NODES: usize = 12;
const MAX_LEN: usize = 220;

fn is_bullet(s: &str) -> bool {
    let s = s.trim_start();
    s.starts_with(['•', '-', '*', '–', '·', '>', '▪', '○'])
        || s.split_once(['.', ')']).is_some_and(|(n, _)| !n.is_empty() && n.len() <= 3 && n.chars().all(|c| c.is_ascii_alphanumeric()))
}

fn strip_bullet(s: &str) -> &str {
    let s = s.trim();
    let t = s.trim_start_matches(['•', '-', '*', '–', '·', '>', '▪', '○']);
    if t.len() != s.len() {
        return t.trim_start();
    }
    match s.split_once(['.', ')']) {
        Some((n, rest)) if !n.is_empty() && n.len() <= 3 && n.chars().all(|c| c.is_ascii_alphanumeric()) => rest.trim_start(),
        _ => s,
    }
}

/// Mostly letters/digits, at least two of them, and the OCR engine was fairly sure.
fn is_readable(l: &Line) -> bool {
    let t = l.text.trim();
    let alnum = t.chars().filter(|c| c.is_alphanumeric()).count();
    let visible = t.chars().filter(|c| !c.is_whitespace()).count();
    l.confidence >= MIN_CONFIDENCE && alnum >= 2 && alnum * 2 >= visible
}

/// Splits long prose at sentence ends into pieces of at most ~MAX_LEN chars.
fn chunk_prose(text: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    for word in text.split_whitespace() {
        if !cur.is_empty() && cur.len() + word.len() >= MAX_LEN && cur.ends_with(['.', '!', '?', ':', ';']) {
            out.push(std::mem::take(&mut cur));
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(word);
        if cur.len() >= MAX_LEN * 3 / 2 {
            out.push(std::mem::take(&mut cur)); // no sentence end in sight
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Picks the bubbles to create from OCR paragraphs:
/// - unreadable / low-confidence lines are dropped;
/// - list-like paragraphs (bullets, numbering, or 3+ short lines) give one bubble per line;
/// - prose paragraphs are joined (fixing hyphenated line breaks) and split at sentences if long;
/// - duplicates are removed and the result is capped, with the overflow kept in the last bubble.
pub fn pick_nodes(paras: &[Para]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for p in paras {
        let lines: Vec<String> = p
            .lines
            .iter()
            .filter(|l| is_readable(l))
            .map(|l| l.text.split_whitespace().collect::<Vec<_>>().join(" "))
            .collect();
        if lines.is_empty() {
            continue;
        }
        let bullets = lines.iter().filter(|l| is_bullet(l)).count();
        let short = lines.iter().all(|l| l.chars().count() <= 40);
        if (lines.len() >= 2 && bullets * 2 >= lines.len()) || (lines.len() >= 3 && short) {
            out.extend(lines.iter().map(|l| strip_bullet(l).to_string()));
        } else {
            let mut joined = String::new();
            for l in &lines {
                if joined.ends_with('-') && l.starts_with(char::is_lowercase) {
                    joined.pop();
                } else if !joined.is_empty() {
                    joined.push(' ');
                }
                joined.push_str(l);
            }
            out.extend(chunk_prose(&joined));
        }
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|t| !t.is_empty() && seen.insert(t.to_lowercase()));
    if out.len() > MAX_NODES {
        // shortcut: overflow is merged into one bubble rather than dropped; revisit if images with lots of text are common.
        let rest = out.split_off(MAX_NODES - 1).join("\n");
        out.push(rest);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn para(lines: &[(&str, f64)]) -> Para {
        Para { lines: lines.iter().map(|(t, c)| Line { text: t.to_string(), confidence: *c }).collect() }
    }

    #[test]
    fn list_splits_per_line_and_strips_bullets() {
        let p = para(&[("• Apples", 90.0), ("• Pears", 90.0), ("2) Plums", 90.0)]);
        assert_eq!(pick_nodes(&[p]), vec!["Apples", "Pears", "Plums"]);
    }

    #[test]
    fn prose_joins_lines_and_fixes_hyphens() {
        let p = para(&[("The quick brown fox jumps over the lazy dog and keeps run-", 92.0), ("ning far away.", 92.0)]);
        assert_eq!(pick_nodes(&[p]), vec!["The quick brown fox jumps over the lazy dog and keeps running far away."]);
    }

    #[test]
    fn drops_junk_and_low_confidence_and_dupes() {
        let p1 = para(&[("|~ — ;", 90.0), ("Real title", 95.0)]);
        let p2 = para(&[("garbled", 20.0)]);
        let p3 = para(&[("real TITLE", 90.0)]);
        assert_eq!(pick_nodes(&[p1, p2, p3]), vec!["Real title"]);
    }

    #[test]
    fn long_prose_is_chunked_and_output_capped() {
        let sentence = "This sentence is about forty characters. ";
        let p = para(&[(&sentence.repeat(20), 90.0)]);
        let nodes = pick_nodes(&[p]);
        assert!(nodes.len() > 1 && nodes.iter().all(|n| n.len() <= MAX_LEN + 45), "{nodes:?}");

        let many: Vec<Para> = (0..20).map(|i| para(&[(&format!("Item number {i}"), 90.0)])).collect();
        let nodes = pick_nodes(&many);
        assert_eq!(nodes.len(), MAX_NODES);
        assert!(nodes.last().unwrap().contains("Item number 19"));
    }
}
