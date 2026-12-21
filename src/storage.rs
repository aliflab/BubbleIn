//! localStorage persistence. Swap this module to move to IndexedDB or a backend.
use crate::model::Board;
use leptos::logging::error;
use serde::{de::DeserializeOwned, Deserialize, Serialize};

const KEY: &str = "bubblein.v1";

/// Set once everything is cleared, so the autosave on unload doesn't write it all back.
static CLEARED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[derive(Serialize, Deserialize)]
pub struct Saved {
    pub active: String,
    pub boards: Vec<Board>,
}

fn local() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

pub fn load() -> Option<Saved> {
    load_key(KEY)
}

/// Returns true when the data was written.
pub fn save(data: &Saved) -> bool {
    save_key(KEY, data)
}

pub fn load_key<T: DeserializeOwned>(key: &str) -> Option<T> {
    let s = local()?;
    let raw = s.get_item(key).ok()??;
    match serde_json::from_str(&raw) {
        Ok(v) => Some(v),
        Err(e) => {
            // Keep the unreadable data instead of letting the next save overwrite it.
            let backup = format!("{key}.corrupt-{}", js_sys::Date::now() as u64);
            let _ = s.set_item(&backup, &raw);
            error!("BubbleIn: saved data unreadable ({e}); backed up to {backup}");
            None
        }
    }
}

pub fn save_key<T: Serialize>(key: &str, data: &T) -> bool {
    if CLEARED.load(std::sync::atomic::Ordering::Relaxed) {
        return false;
    }
    let Some(s) = local() else { return false };
    match serde_json::to_string(data) {
        Ok(json) => match s.set_item(key, &json) {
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

/// Deletes everything BubbleIn keeps in localStorage (boards, backups, chats, API keys) and stops
/// further saves until the page reloads.
pub fn clear_all() {
    CLEARED.store(true, std::sync::atomic::Ordering::Relaxed);
    let Some(s) = local() else { return };
    let keys: Vec<String> = (0..s.length().unwrap_or(0)).filter_map(|i| s.key(i).ok().flatten()).filter(|k| k.starts_with("bubblein")).collect();
    for k in keys {
        let _ = s.remove_item(&k);
    }
}
