//! Share links: a whole board in the URL hash (see share.js). Opening one adds a copy of the board.
use crate::csv::image_url;
use crate::model::{hex_color, safe_url, Board};
use wasm_bindgen::JsValue;

pub const PREFIX: &str = "#share=";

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

pub async fn link(board: &Board) -> Result<String, String> {
    let json = serde_json::to_string(board).map_err(|e| e.to_string())?;
    call(js::pack(&json)).await
}

pub async fn read(hash: &str) -> Result<Board, String> {
    let data = hash.strip_prefix(PREFIX).ok_or("Not a share link")?;
    let json = call(js::unpack(data)).await?;
    let b: Board = serde_json::from_str(&json).map_err(|e| e.to_string())?;
    Ok(clean(b))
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
}
