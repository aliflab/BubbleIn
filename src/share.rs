//! Share links: a whole board in the URL hash (see share.js), opened read-only until it expires.
//! shortcut: expiry is checked by the app, but the board is still inside the link, so someone who decodes
//! it by hand can read an expired one; move boards to a server if links must truly stop working.
use crate::csv::image_url;
use crate::model::{hex_color, safe_url, Board};
use wasm_bindgen::JsValue;

pub const PREFIX: &str = "#share=";

/// What a link carries. `exp` sits beside the board's own fields, so links made before expiry still parse.
#[derive(serde::Serialize, serde::Deserialize)]
struct Payload {
    /// Expiry, ms since the Unix epoch; absent in older links.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    exp: Option<f64>,
    #[serde(flatten)]
    board: Board,
}

mod js {
    use wasm_bindgen::prelude::*;
    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_name = bubbleinPack, catch)]
        pub fn pack(json: &str) -> Result<js_sys::Promise, JsValue>;
        #[wasm_bindgen(js_name = bubbleinUnpack, catch)]
        pub fn unpack(data: &str) -> Result<js_sys::Promise, JsValue>;
    }
}

fn js_err(e: JsValue) -> String {
    js_sys::Error::from(e).message().as_string().filter(|m| !m.is_empty()).unwrap_or_else(|| "unreadable data".into())
}

async fn call(p: Result<js_sys::Promise, JsValue>) -> Result<String, String> {
    let p = p.map_err(|_| "The share script is missing".to_string())?;
    Ok(wasm_bindgen_futures::JsFuture::from(p).await.map_err(js_err)?.as_string().unwrap_or_default())
}

/// Link to a read-only copy of `board` that stops opening at `exp` (ms since the epoch).
pub async fn link(board: &Board, exp: f64) -> Result<String, String> {
    let json = serde_json::to_string(&Payload { exp: Some(exp), board: board.clone() }).map_err(|e| e.to_string())?;
    call(js::pack(&json)).await
}

/// The board in a share link and its expiry, if it has one.
pub async fn read(hash: &str) -> Result<(Board, Option<f64>), String> {
    let data = hash.strip_prefix(PREFIX).ok_or("Not a share link")?;
    parse(&call(js::unpack(data)).await?)
}

fn parse(json: &str) -> Result<(Board, Option<f64>), String> {
    let p: Payload = serde_json::from_str(json).map_err(|e| e.to_string())?;
    Ok((clean(p.board), p.exp))
}

/// Link content is untrusted: keep only values safe in style attributes, img src and hrefs, and give fresh ids.
fn clean(b: Board) -> Board {
    let mut out = b.duplicate();
    out.name = b.name;
    for n in &mut out.nodes {
        n.color = n.color.as_deref().and_then(hex_color);
        n.text_color = n.text_color.as_deref().and_then(hex_color);
        n.url = n.url.as_deref().and_then(safe_url);
        n.image = n.image.as_deref().and_then(image_url);
    }
    out.group_colors = std::mem::take(&mut out.group_colors).into_iter().filter_map(|(g, c)| Some((g, hex_color(&c)?))).collect();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Kind;

    #[test]
    fn clean_drops_unsafe_values_and_remaps_ids() {
        let mut b = Board::new("Shared");
        let a = b.add_node("a", Kind::Central, 0.0, 0.0);
        let c = b.add_node("c", Kind::Connected, 0.0, 0.0);
        b.connect(&a, &c);
        let n = b.node_mut(&a).unwrap();
        n.color = Some("red;position:fixed".into());
        n.text_color = Some("#ABCDEF".into());
        n.url = Some("javascript:alert(1)".into());
        n.image = Some(r#"data:image/png;base64,x" onerror="alert(1)"#.into());
        n.group = Some("g".into());
        b.node_mut(&c).unwrap().url = Some("example.com".into());
        b.group_colors.insert("g".into(), "url(x)".into());

        let out = clean(b.clone());
        assert_eq!(out.name, "Shared");
        assert!(out.id != b.id && out.nodes.iter().all(|n| b.node(&n.id).is_none()));
        let (na, nc) = (&out.nodes[0], &out.nodes[1]);
        assert_eq!((na.color.as_deref(), na.text_color.as_deref(), na.url.as_deref(), na.image.as_deref()), (None, Some("#abcdef"), None, None));
        assert_eq!(nc.url.as_deref(), Some("https://example.com"));
        assert!(out.group_colors.is_empty());
        assert!(out.edges[0].a == na.id && out.edges[0].b == nc.id);
    }

    #[test]
    fn payload_carries_expiry_and_old_links_still_parse() {
        let mut b = Board::new("Shared");
        b.add_node("a", Kind::Central, 0.0, 0.0);
        let json = serde_json::to_string(&Payload { exp: Some(123.0), board: b.clone() }).unwrap();
        let (out, exp) = parse(&json).unwrap();
        assert_eq!((out.name.as_str(), out.nodes.len(), exp), ("Shared", 1, Some(123.0)));
        let (_, exp) = parse(&serde_json::to_string(&b).unwrap()).unwrap();
        assert_eq!(exp, None);
    }
}
