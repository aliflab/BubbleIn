//! Google Drive sync: each board can be linked to one CSV file in the user's Drive (see drive.js).
use crate::storage;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

const KEY: &str = "bubblein.drive.v1";

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DriveState {
    /// The user's own Google OAuth client ID (web application type).
    #[serde(default)]
    pub client_id: String,
    /// Drive file id each board saves to, by board id. Kept outside the boards so undo never unlinks.
    #[serde(default)]
    pub files: HashMap<String, String>,
}

impl DriveState {
    pub fn load() -> Self {
        let mut s: Self = storage::load_key(KEY).unwrap_or_default();
        if s.client_id.trim().is_empty() {
            // Lets whoever deploys BubbleIn set it once at build time.
            s.client_id = option_env!("BUBBLEIN_GOOGLE_CLIENT_ID").unwrap_or_default().to_string();
        }
        s
    }

    pub fn save(&self) {
        storage::save_key(KEY, self);
    }

    pub fn client(&self) -> String {
        self.client_id.trim().to_string()
    }
}

#[derive(Clone, PartialEq, Deserialize)]
pub struct DriveFile {
    pub id: String,
    pub name: String,
    #[serde(default, rename = "modifiedTime")]
    pub modified: String,
}

mod js {
    use wasm_bindgen::prelude::*;
    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_namespace = bubbleinDrive, js_name = save, catch)]
        pub fn save(client: &str, file: &str, name: &str, csv: &str) -> Result<js_sys::Promise, JsValue>;
        #[wasm_bindgen(js_namespace = bubbleinDrive, js_name = list, catch)]
        pub fn list(client: &str) -> Result<js_sys::Promise, JsValue>;
        #[wasm_bindgen(js_namespace = bubbleinDrive, js_name = open, catch)]
        pub fn open(client: &str, file: &str) -> Result<js_sys::Promise, JsValue>;
    }
}

async fn run(p: Result<js_sys::Promise, wasm_bindgen::JsValue>) -> Result<String, String> {
    let p = p.map_err(|_| "The Google Drive script (drive.js) is missing".to_string())?;
    let v = wasm_bindgen_futures::JsFuture::from(p)
        .await
        .map_err(|e| js_sys::Error::from(e).message().as_string().unwrap_or_else(|| "Google Drive request failed".into()))?;
    Ok(v.as_string().unwrap_or_default())
}

/// Writes `csv` to `file` (or a new file when None or deleted); returns the file id.
pub async fn save(client: &str, file: Option<&str>, name: &str, csv: &str) -> Result<String, String> {
    run(js::save(client, file.unwrap_or(""), name, csv)).await
}

pub async fn list(client: &str) -> Result<Vec<DriveFile>, String> {
    serde_json::from_str(&run(js::list(client)).await?).map_err(|e| e.to_string())
}

pub async fn open(client: &str, file: &str) -> Result<String, String> {
    run(js::open(client, file)).await
}
