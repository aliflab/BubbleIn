//! localStorage persistence. Swap this module to move to IndexedDB or a backend.
use crate::model::Board;
use leptos::logging::error;
use serde::{Deserialize, Serialize};

const KEY: &str = "bubblein.v1";

#[derive(Serialize, Deserialize)]
pub struct Saved {
    pub active: String,
    pub boards: Vec<Board>,
}

fn local() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

pub fn load() -> Option<Saved> {
    let s = local()?;
    let raw = s.get_item(KEY).ok()??;
    match serde_json::from_str(&raw) {
        Ok(v) => Some(v),
        Err(e) => {
            // Keep the unreadable data instead of letting the next save overwrite it.
            let backup = format!("{KEY}.corrupt-{}", js_sys::Date::now() as u64);
            let _ = s.set_item(&backup, &raw);
            error!("BubbleIn: saved data unreadable ({e}); backed up to {backup}");
            None
        }
    }
}

/// Returns true when the data was written.
pub fn save(data: &Saved) -> bool {
    let Some(s) = local() else { return false };
    match serde_json::to_string(data) {
        Ok(json) => match s.set_item(KEY, &json) {
            Ok(()) => true,
            Err(e) => {
                error!("BubbleIn: save failed (storage full?): {e:?}");
                false
            }
        },
        Err(e) => {
            error!("BubbleIn: serialize failed: {e}");
            false
        }
    }
}
