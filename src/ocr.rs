//! Image OCR: Tesseract.js does the reading (see ocr.js); this module turns everything it
//! read into suggested notes, and flags the ones it is unsure about.
use serde::Deserialize;
use std::collections::HashSet;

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

/// One suggested note. `sure` is false when OCR was unsure, so it starts unticked.
#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    pub text: String,
    pub sure: bool,
}

/// An image read by OCR, waiting for the user to pick which notes to add.
#[derive(Clone)]
pub struct Review {
    pub name: String,
    pub thumb: String,
    pub suggestions: Vec<Suggestion>,
}

#[derive(Deserialize)]
pub struct OcrResult {
    pub thumb: String,
    /// Automatic-layout pass: paragraphs with their lines.
    pub paras: Vec<Para>,
    /// Sparse-text pass: loose lines, used to catch text the first pass missed.
    #[serde(default)]
    pub sparse: Vec<Line>,
}

mod js {
    use wasm_bindgen::prelude::*;
    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_name = bubbleinOcr, catch)]
        pub fn ocr(file: &web_sys::File) -> Result<js_sys::Promise, JsValue>;
        #[wasm_bindgen(js_name = bubbleinClearCache, catch)]
        pub fn clear_cache() -> Result<js_sys::Promise, JsValue>;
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

const SURE_CONFIDENCE: f64 = 55.0;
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

fn clean(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Lowercase letters/digits only: used to spot the same text read twice.
fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// OCR was confident and the text is mostly letters/digits rather than stray symbols.
fn looks_sure(text: &str, confidence: f64) -> bool {
    let alnum = text.chars().filter(|c| c.is_alphanumeric()).count();
    let visible = text.chars().filter(|c| !c.is_whitespace()).count();
    confidence >= SURE_CONFIDENCE && alnum * 2 >= visible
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

/// Turns everything OCR read into suggested notes. Nothing with a letter or digit is dropped:
/// - list-like paragraphs (bullets, numbering, or 3+ short lines) give one note per line;
/// - prose paragraphs are joined (fixing hyphenated line breaks) and split at sentences if long;
/// - lines only the sparse pass found (scattered labels) are added one note each;
/// - repeats are removed; low-confidence or symbol-heavy notes are kept but marked unsure.
pub fn pick_nodes(paras: &[Para], sparse: &[Line]) -> Vec<Suggestion> {
    let mut out: Vec<Suggestion> = vec![];
    let mut push = |text: &str, sure: bool| out.push(Suggestion { text: text.to_string(), sure });
    for p in paras {
        let lines: Vec<(String, f64)> = p
            .lines
            .iter()
            .filter(|l| l.text.chars().any(char::is_alphanumeric))
            .map(|l| (clean(&l.text), l.confidence))
            .collect();
        if lines.is_empty() {
            continue;
        }
        let bullets = lines.iter().filter(|l| is_bullet(&l.0)).count();
        let short = lines.iter().all(|l| l.0.chars().count() <= 40);
        if (lines.len() >= 2 && bullets * 2 >= lines.len()) || (lines.len() >= 3 && short) {
            for (t, c) in &lines {
                push(strip_bullet(t), looks_sure(t, *c));
            }
        } else {
            let mut joined = String::new();
            for (l, _) in &lines {
                if joined.ends_with('-') && l.starts_with(char::is_lowercase) {
                    joined.pop();
                } else if !joined.is_empty() {
                    joined.push(' ');
                }
                joined.push_str(l);
            }
            let mean = lines.iter().map(|l| l.1).sum::<f64>() / lines.len() as f64;
            for chunk in chunk_prose(&joined) {
                push(&chunk, looks_sure(&chunk, mean));
            }
        }
    }

    // Everything pass 1 read, normalised, to tell which sparse lines are new.
    let seen_text: String = paras.iter().flat_map(|p| &p.lines).map(|l| norm(&l.text) + "|").collect();
    let seen_words: HashSet<String> = paras.iter().flat_map(|p| &p.lines).flat_map(|l| l.text.split_whitespace().map(norm)).collect();
    for l in sparse {
        let n = norm(&l.text);
        // Short labels must match a whole word, or "DB" would hide inside "feedback".
        let already = if n.chars().count() < 4 { seen_words.contains(&n) } else { seen_text.contains(&n) };
        if !n.is_empty() && !already {
            let t = clean(&l.text);
            push(strip_bullet(&t), looks_sure(&t, l.confidence));
        }
    }

    let mut seen = HashSet::new();
    out.retain(|s| {
        let n = norm(&s.text);
        !n.is_empty() && seen.insert(n)
    });
    out
}

/// Pasted text as a review: blank lines split paragraphs, then the same rules as OCR.
/// A short first line followed by more text becomes the hub bubble's name.
pub fn review_from_paste(text: &str) -> Review {
    let text = text.trim();
    let (first, rest) = text.split_once('\n').unwrap_or((text, ""));
    let (name, body) = if first.trim().chars().count() <= 60 && !rest.trim().is_empty() {
        (clean(strip_bullet(first)), rest)
    } else {
        ("Pasted text".to_string(), text)
    };
    let mut paras = vec![Para::default()];
    for l in body.lines() {
        if l.trim().is_empty() {
            paras.push(Para::default());
        } else {
            paras.last_mut().unwrap().lines.push(Line { text: l.to_string(), confidence: 100.0 });
        }
    }
    Review { name, thumb: String::new(), suggestions: pick_nodes(&paras, &[]) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn para(lines: &[(&str, f64)]) -> Para {
        Para { lines: lines.iter().map(|(t, c)| Line { text: t.to_string(), confidence: *c }).collect() }
    }
    fn texts(s: &[Suggestion]) -> Vec<&str> {
        s.iter().map(|s| s.text.as_str()).collect()
    }

    #[test]
    fn list_splits_per_line_and_strips_bullets() {
        let p = para(&[("• Apples", 90.0), ("• Pears", 90.0), ("2) Plums", 90.0)]);
        let s = pick_nodes(&[p], &[]);
        assert_eq!(texts(&s), vec!["Apples", "Pears", "Plums"]);
        assert!(s.iter().all(|s| s.sure));
    }

    #[test]
    fn prose_joins_lines_and_fixes_hyphens() {
        let p = para(&[("The quick brown fox jumps over the lazy dog and keeps run-", 92.0), ("ning far away.", 92.0)]);
        assert_eq!(texts(&pick_nodes(&[p], &[])), vec!["The quick brown fox jumps over the lazy dog and keeps running far away."]);
    }

    #[test]
    fn keeps_unsure_text_but_flags_it() {
        let p1 = para(&[("Real title", 95.0)]);
        let p2 = para(&[("garbled", 20.0)]);
        let p3 = para(&[("|~ — ; x", 90.0)]);
        let p4 = para(&[("— ;", 90.0), ("real TITLE", 90.0)]);
        let s = pick_nodes(&[p1, p2, p3, p4], &[]);
        assert_eq!(s, vec![
            Suggestion { text: "Real title".into(), sure: true },
            Suggestion { text: "garbled".into(), sure: false },
            Suggestion { text: "|~ — ; x".into(), sure: false },
        ]);
    }

    #[test]
    fn single_digits_and_short_labels_are_kept() {
        let s = pick_nodes(&[para(&[("5", 90.0)]), para(&[("Q3", 90.0)])], &[]);
        assert_eq!(texts(&s), vec!["5", "Q3"]);
    }

    #[test]
    fn sparse_pass_adds_only_new_text() {
        let p = para(&[("Load Balancer feedback", 90.0)]);
        let sparse = [
            Line { text: "load balancer".into(), confidence: 80.0 },
            Line { text: "DB".into(), confidence: 80.0 },
            Line { text: "Database".into(), confidence: 80.0 },
            Line { text: "Cache".into(), confidence: 30.0 },
        ];
        let s = pick_nodes(&[p], &sparse);
        assert_eq!(texts(&s), vec!["Load Balancer feedback", "DB", "Database", "Cache"]);
        assert!(!s[3].sure);
    }

    #[test]
    fn paste_uses_title_as_hub_and_splits_like_ocr() {
        let r = review_from_paste("Fruit\r\n- Apples\n- Pears\r\n  \r\nThey grow on trees\nin orchards.\r\n");
        assert_eq!(r.name, "Fruit");
        assert_eq!(texts(&r.suggestions), vec!["Apples", "Pears", "They grow on trees in orchards."]);
        assert!(r.suggestions.iter().all(|s| s.sure));
        assert_eq!(review_from_paste("just one line").name, "Pasted text");
    }

    #[test]
    fn long_prose_is_chunked_and_nothing_is_capped() {
        let sentence = "This sentence is about forty characters. ";
        let nodes = pick_nodes(&[para(&[(&sentence.repeat(20), 90.0)])], &[]);
        assert!(nodes.len() > 1 && nodes.iter().all(|n| n.text.len() <= MAX_LEN + 45), "{nodes:?}");

        let many: Vec<Para> = (0..30).map(|i| para(&[(&format!("Item number {i}"), 90.0)])).collect();
        assert_eq!(pick_nodes(&many, &[]).len(), 30);
    }
}

/// Deletes the cached OCR language data; errors are ignored (nothing cached is fine).
pub async fn clear_cache() {
    if let Ok(p) = js::clear_cache() {
        let _ = wasm_bindgen_futures::JsFuture::from(p).await;
    }
}
