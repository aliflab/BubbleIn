//! AI chat with the user's own key (BYOK): builds provider requests, turns replies into board ops,
//! and keeps chat sessions in localStorage. Requests go straight from the browser to the provider.
use crate::model::{new_id, Board, Op};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    #[default]
    Claude,
    OpenAI,
    Gemini,
    DeepSeek,
}

impl Provider {
    pub const ALL: [Provider; 4] = [Provider::Claude, Provider::OpenAI, Provider::Gemini, Provider::DeepSeek];

    pub fn label(self) -> &'static str {
        match self {
            Provider::Claude => "Claude (Anthropic)",
            Provider::OpenAI => "ChatGPT (OpenAI)",
            Provider::Gemini => "Gemini (Google)",
            Provider::DeepSeek => "DeepSeek",
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Provider::Claude => "claude",
            Provider::OpenAI => "openai",
            Provider::Gemini => "gemini",
            Provider::DeepSeek => "deepseek",
        }
    }

    pub fn from_id(s: &str) -> Provider {
        Provider::ALL.into_iter().find(|p| p.id() == s).unwrap_or_default()
    }

    pub fn default_model(self) -> &'static str {
        match self {
            Provider::Claude => "claude-sonnet-5-5",
            Provider::OpenAI => "gpt-5-mini",
            Provider::Gemini => "gemini-2.5-flash",
            Provider::DeepSeek => "deepseek-chat",
        }
    }

    pub fn key_url(self) -> &'static str {
        match self {
            Provider::Claude => "https://console.anthropic.com/settings/keys",
            Provider::OpenAI => "https://platform.openai.com/api-keys",
            Provider::Gemini => "https://aistudio.google.com/apikey",
            Provider::DeepSeek => "https://platform.deepseek.com/api_keys",
        }
    }

    /// Base of the OpenAI-compatible chat API (all but Claude).
    fn openai_base(self) -> &'static str {
        match self {
            Provider::Gemini => "https://generativelanguage.googleapis.com/v1beta/openai",
            Provider::DeepSeek => "https://api.deepseek.com",
            _ => "https://api.openai.com/v1",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct Settings {
    pub provider: Provider,
    #[serde(default)]
    pub keys: HashMap<Provider, String>,
    #[serde(default)]
    pub models: HashMap<Provider, String>,
}

impl Settings {
    pub fn key(&self) -> &str {
        self.keys.get(&self.provider).map_or("", |k| k.trim())
    }
    pub fn model(&self) -> String {
        self.models.get(&self.provider).map(|m| m.trim()).filter(|m| !m.is_empty()).unwrap_or(self.provider.default_model()).to_string()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    User,
    Assistant,
    Error,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Msg {
    pub role: Role,
    pub text: String,
    /// What the reply changed on the board ("3 bubbles added …"), if anything.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// The reply changed the board and hasn't been undone from the chat yet.
    #[serde(default)]
    pub undoable: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Session {
    pub id: String,
    pub title: String,
    pub messages: Vec<Msg>,
}

impl Session {
    pub fn new() -> Self {
        Session { id: new_id("s_"), title: "New chat".into(), messages: vec![] }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChatState {
    #[serde(default)]
    pub settings: Settings,
    pub sessions: Vec<Session>,
    pub active: String,
}

const STORE_KEY: &str = "bubblein.chat.v1";
/// Messages sent as context per request (older ones are kept in the session, just not sent).
const HISTORY_SENT: usize = 20;

impl ChatState {
    pub fn load() -> Self {
        let mut s: ChatState = crate::storage::load_key(STORE_KEY).unwrap_or_else(|| {
            let first = Session::new();
            ChatState { settings: Settings::default(), active: first.id.clone(), sessions: vec![first] }
        });
        s.ensure_active();
        s
    }

    pub fn save(&self) {
        crate::storage::save_key(STORE_KEY, self);
    }

    fn ensure_active(&mut self) {
        if !self.sessions.iter().any(|x| x.id == self.active) {
            if self.sessions.is_empty() {
                self.sessions.push(Session::new());
            }
            self.active = self.sessions[0].id.clone();
        }
    }

    pub fn session_mut(&mut self, id: &str) -> Option<&mut Session> {
        self.sessions.iter_mut().find(|x| x.id == id)
    }

    /// Opens a new chat, reusing the active one if it is still empty. Newest first.
    pub fn new_session(&mut self) {
        if self.sessions.iter().any(|x| x.id == self.active && x.messages.is_empty()) {
            return;
        }
        let s = Session::new();
        self.active = s.id.clone();
        self.sessions.insert(0, s);
    }

    pub fn delete_session(&mut self, id: &str) {
        self.sessions.retain(|x| x.id != id);
        self.ensure_active();
    }
}

/// Session title from the first message: its first line, cut to 40 chars.
pub fn title_from(text: &str) -> String {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("New chat");
    if line.chars().count() > 40 { format!("{}…", line.chars().take(40).collect::<String>()) } else { line.to_string() }
}

/// The instructions plus the current board, as the system prompt.
pub fn system_prompt(board: &Board) -> String {
    let nodes: Vec<Value> = board
        .nodes
        .iter()
        .map(|n| {
            let mut v = json!({ "id": n.id, "text": n.text, "kind": n.kind });
            for (k, val) in [("group", &n.group), ("color", &n.color), ("text_color", &n.text_color), ("url", &n.url)] {
                if let Some(x) = val {
                    v[k] = json!(x);
                }
            }
            v
        })
        .collect();
    let edges: Vec<Value> = board
        .edges
        .iter()
        .map(|e| if e.label.is_empty() { json!({ "a": e.a, "b": e.b }) } else { json!({ "a": e.a, "b": e.b, "label": e.label }) })
        .collect();
    let board_json = json!({ "name": board.name, "nodes": nodes, "edges": edges });
    format!(
        r##"You are the assistant inside BubbleIn, a bubble-diagram (mind map) editor. You change the board by returning operations.

Always answer with ONE JSON object and nothing else:
{{"reply": "<short, friendly message to the user>", "ops": [<operations>]}}

When the user pastes or describes information, work out its structure: the main topic(s) become "central" bubbles, and the key ideas become "connected" bubbles linked to the bubble they belong to (sub-ideas can hang off other connected bubbles). Keep bubble text short: a few words or one short phrase. Prefer about 5-25 bubbles unless the user asks for more or less. Reuse bubbles already on the board (by id) instead of creating duplicates.
When the user asks for changes, refer to existing bubbles by their "id" from the board below. If the user only asks a question, answer it in "reply" with "ops": [].

Operations:
{{"op":"add","ref":"<your temporary name>","text":"...","kind":"central"|"connected","parent":"<id or ref, optional>"}}  (a bubble with a parent is linked to it)
{{"op":"edit","id":"<id or ref>","text":"..."}}
{{"op":"delete","id":"<id or ref>"}}
{{"op":"connect","a":"<id or ref>","b":"<id or ref>","label":"<optional relationship>"}}
{{"op":"disconnect","a":"<id or ref>","b":"<id or ref>"}}
{{"op":"kind","id":"<id or ref>","kind":"central"|"connected"}}
{{"op":"color","id":"<id or ref>","color":"#rrggbb","text_color":"#rrggbb"}}  (either field optional; "" resets to default)
{{"op":"link","id":"<id or ref>","url":"https://..."}}  (double-clicking the bubble opens it; "" removes the link)
{{"op":"group","ids":["<id or ref>", ...]}}  (bubbles in a group move together; at least 2)
{{"op":"ungroup","ids":["<id or ref>", ...]}}
{{"op":"rename_board","name":"..."}}
A "ref" can be used by later operations in the same answer. Colors must be 6-digit hex.

Current board (JSON):
{board_json}"##
    )
}

/// (url, headers as JSON, body) for one chat request. The key only ever goes in a header.
pub fn build_request(settings: &Settings, system: &str, history: &[Msg]) -> (String, String, String) {
    // Last few user/assistant turns; consecutive same-role turns are merged (providers want alternation).
    let mut turns: Vec<(&str, String)> = vec![];
    let start = history.len().saturating_sub(HISTORY_SENT);
    for m in history[start..].iter().filter(|m| m.role != Role::Error) {
        let role = if m.role == Role::User { "user" } else { "assistant" };
        match turns.last_mut() {
            Some((r, t)) if *r == role => {
                t.push_str("\n\n");
                t.push_str(&m.text);
            }
            _ => turns.push((role, m.text.clone())),
        }
    }
    if turns.first().is_some_and(|t| t.0 == "assistant") {
        turns.remove(0);
    }
    let key = settings.key();
    let model = settings.model();
    match settings.provider {
        Provider::Claude => {
            let messages: Vec<Value> = turns.iter().map(|(r, t)| json!({ "role": r, "content": t })).collect();
            let body = json!({ "model": model, "max_tokens": 8000, "system": system, "messages": messages });
            let headers = json!({
                "content-type": "application/json",
                "x-api-key": key,
                "anthropic-version": "2023-06-01",
                "anthropic-dangerous-direct-browser-access": "true",
            });
            ("https://api.anthropic.com/v1/messages".into(), headers.to_string(), body.to_string())
        }
        p => {
            let mut messages = vec![json!({ "role": "system", "content": system })];
            messages.extend(turns.iter().map(|(r, t)| json!({ "role": r, "content": t })));
            let body = json!({ "model": model, "messages": messages, "response_format": { "type": "json_object" } });
            let headers = json!({ "content-type": "application/json", "authorization": format!("Bearer {key}") });
            (format!("{}/chat/completions", p.openai_base()), headers.to_string(), body.to_string())
        }
    }
}

#[derive(Debug, PartialEq)]
pub struct Reply {
    pub text: String,
    pub ops: Vec<Op>,
    /// Ops the app could not read at all (wrong shape).
    pub unreadable: usize,
}

/// Readable message from a provider error response.
pub fn error_message(status: u16, body: &str) -> String {
    let v: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let v = if v.is_array() { v[0].clone() } else { v };
    let detail = v["error"]["message"].as_str().or_else(|| v["error"].as_str()).or_else(|| v["message"].as_str()).unwrap_or("").to_string();
    let hint = match status {
        401 | 403 => "The API key was rejected — check it in chat settings.",
        404 => "Model not found — check the model name in chat settings.",
        429 => "Rate limit or quota reached — wait a moment or check your plan.",
        s if s >= 500 => "The provider had a problem — try again.",
        _ => "The request failed.",
    };
    if detail.is_empty() { format!("{hint} (HTTP {status})") } else { format!("{hint} (HTTP {status}: {detail})") }
}

/// Pulls the model's JSON answer out of a Claude or OpenAI-style response body.
pub fn parse_reply(body: &str) -> Result<Reply, String> {
    let v: Value = serde_json::from_str(body).map_err(|_| "The provider sent something that isn't JSON.".to_string())?;
    let text = if let Some(parts) = v["content"].as_array() {
        parts.iter().filter_map(|p| p["text"].as_str()).collect::<String>()
    } else if let Some(t) = v["choices"][0]["message"]["content"].as_str() {
        t.to_string()
    } else {
        return Err("The provider's answer had no text.".into());
    };
    // Tolerate ```json fences or chatter around the object.
    let json_part = match (text.find('{'), text.rfind('}')) {
        (Some(a), Some(b)) if a < b => &text[a..=b],
        _ => return Ok(Reply { text: text.trim().to_string(), ops: vec![], unreadable: 0 }),
    };
    let Ok(obj) = serde_json::from_str::<Value>(json_part) else {
        return Ok(Reply { text: text.trim().to_string(), ops: vec![], unreadable: 0 });
    };
    let raw_ops = obj["ops"].as_array().cloned().unwrap_or_default();
    let ops: Vec<Op> = raw_ops.iter().filter_map(|o| serde_json::from_value(o.clone()).ok()).collect();
    Ok(Reply {
        text: obj["reply"].as_str().unwrap_or("").trim().to_string(),
        unreadable: raw_ops.len() - ops.len(),
        ops,
    })
}

mod js {
    use wasm_bindgen::prelude::*;
    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_name = bubbleinFetch, catch)]
        pub fn fetch(url: &str, headers: &str, body: &str) -> Result<js_sys::Promise, JsValue>;
    }
}

/// Sends one request; Ok is the response body of a successful call.
pub async fn send(url: &str, headers: &str, body: &str) -> Result<String, String> {
    let err = |e: wasm_bindgen::JsValue| js_sys::Error::from(e).message().as_string().unwrap_or_else(|| "Request failed".into());
    let promise = js::fetch(url, headers, body).map_err(|_| "The AI script (ai.js) is missing".to_string())?;
    let out = wasm_bindgen_futures::JsFuture::from(promise).await.map_err(err)?;
    let out: Value = serde_json::from_str(&out.as_string().unwrap_or_default()).map_err(|e| e.to_string())?;
    let status = out["status"].as_u64().unwrap_or(0) as u16;
    let text = out["text"].as_str().unwrap_or("").to_string();
    if (200..300).contains(&status) { Ok(text) } else { Err(error_message(status, &text)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Kind;

    fn msg(role: Role, t: &str) -> Msg {
        Msg { role, text: t.into(), summary: None, undoable: false }
    }

    #[test]
    fn claude_request_keeps_key_in_headers_and_merges_turns() {
        let mut s = Settings::default();
        s.keys.insert(Provider::Claude, " sk-secret ".into());
        let h = [msg(Role::Assistant, "hi"), msg(Role::User, "a"), msg(Role::Error, "boom"), msg(Role::User, "b")];
        let (url, headers, body) = build_request(&s, "SYS", &h);
        assert!(!url.contains("sk-secret") && !body.contains("sk-secret"));
        let headers: Value = serde_json::from_str(&headers).unwrap();
        assert_eq!(headers["x-api-key"], "sk-secret");
        assert_eq!(headers["anthropic-dangerous-direct-browser-access"], "true");
        let body: Value = serde_json::from_str(&body).unwrap();
        assert_eq!((body["model"].as_str(), body["system"].as_str()), (Some("claude-sonnet-5-5"), Some("SYS")));
        assert_eq!(body["messages"], json!([{ "role": "user", "content": "a\n\nb" }]));
    }

    #[test]
    fn openai_style_request_for_other_providers() {
        let mut s = Settings { provider: Provider::DeepSeek, ..Default::default() };
        s.keys.insert(Provider::DeepSeek, "k".into());
        s.models.insert(Provider::DeepSeek, "deepseek-reasoner".into());
        let (url, headers, body) = build_request(&s, "SYS", &[msg(Role::User, "q")]);
        assert_eq!(url, "https://api.deepseek.com/chat/completions");
        assert!(headers.contains("Bearer k"));
        let body: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(body["model"], "deepseek-reasoner");
        assert_eq!(body["messages"][0]["role"], "system");
        assert_eq!(body["messages"][1]["content"], "q");
    }

    #[test]
    fn parses_both_response_shapes_fences_and_bad_ops() {
        let inner = r#"```json
{"reply":"Done","ops":[{"op":"add","ref":"a","text":"AWS","kind":"central"},{"op":"explode"}]}
```"#;
        let claude = json!({ "content": [{ "type": "text", "text": inner }] }).to_string();
        let openai = json!({ "choices": [{ "message": { "content": inner } }] }).to_string();
        for body in [claude, openai] {
            let r = parse_reply(&body).unwrap();
            assert_eq!(r.text, "Done");
            assert_eq!(r.unreadable, 1);
            assert_eq!(r.ops, vec![Op::Add { key: Some("a".into()), text: "AWS".into(), kind: Some(Kind::Central), parent: None }]);
        }
        let plain = json!({ "content": [{ "type": "text", "text": "Just words" }] }).to_string();
        assert_eq!(parse_reply(&plain).unwrap().text, "Just words");
    }

    #[test]
    fn error_messages_are_readable() {
        let m = error_message(401, r#"{"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"}}"#);
        assert!(m.contains("API key") && m.contains("invalid x-api-key"), "{m}");
        assert!(error_message(404, r#"[{"error":{"message":"no such model"}}]"#).contains("no such model"));
    }

    #[test]
    fn titles_and_sessions() {
        assert_eq!(title_from("\n  Hello world\nmore"), "Hello world");
        assert_eq!(title_from(&"x".repeat(50)).chars().count(), 41);
        let first = Session::new();
        let mut st = ChatState { settings: Settings::default(), active: first.id.clone(), sessions: vec![first] };
        st.new_session(); // active is empty: reused
        assert_eq!(st.sessions.len(), 1);
        st.sessions[0].messages.push(msg(Role::User, "a"));
        st.new_session();
        assert_eq!(st.sessions.len(), 2);
        let newest = st.active.clone();
        st.delete_session(&newest);
        assert_eq!(st.sessions.len(), 1);
        assert_eq!(st.active, st.sessions[0].id);
    }
}
