use crate::ai_wire::{usable_models, AIWire, Asked, Heard, Part, WireFailed};
use crate::credentials::{Credentials, FoundKey, KeySource, KEY_NAMES};
use crate::settings::AppSettings;
use futures_util::StreamExt;
use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, AUTHORIZATION, CONTENT_TYPE};
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};
use std::net::Ipv4Addr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::task::JoinHandle;
use url::Url;

pub const DEFAULT_ADDRESS: &str = "https://gw.lunaroute.com/v1";
pub const DEFAULT_MODEL: &str = "glm-5.3";
pub const MOST_ROOM: u32 = 32_000;
const DEFAULT_IDLE_SECS: u64 = 60;

#[cfg(target_os = "macos")]
const SETTINGS_SHORTCUT: &str = "⌘,";
#[cfg(not(target_os = "macos"))]
const SETTINGS_SHORTCUT: &str = "Ctrl+,";

/// Stream events sent over `tauri::ipc::Channel` to the frontend.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase", tag = "event", content = "data")]
pub enum AiStreamEvent {
    Delta {
        id: String,
        text: String,
    },
    Done {
        id: String,
    },
    Error {
        id: String,
        message: String,
        #[serde(rename = "cutShort")]
        cut_short: bool,
    },
}

/// Snapshot shown in the Settings window.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsSnapshot {
    pub ai_address: String,
    pub ai_model: String,
    pub ai_format: String,
    pub address_placeholder: String,
    pub model_placeholder: String,
    pub automatic_format_title: String,
    pub key_note: String,
    pub has_saved_key: bool,
    pub using_fallback_store: bool,
    pub sound: bool,
    pub shortcut_hint: String,
}

#[derive(Clone)]
struct Chosen {
    address: Option<String>,
    model: Option<String>,
    wire: Option<AIWire>,
}

struct Access {
    key: Option<FoundKey>,
    wire: AIWire,
    endpoint: Url,
    model: String,
    luna_routes: bool,
}

impl Access {
    fn service_key(&self) -> String {
        format!("{} {}", self.endpoint.as_str(), self.model)
    }
}

struct Refusal {
    status: u16,
    said: Option<String>,
    whole: String,
    keyed: bool,
}

enum Failure {
    NoKey,
    NotAnAddress,
    InTheClear,
    Refused(Refusal),
    Failed(String),
    CutShort,
    Network(reqwest::Error),
    IncompleteStream,
}

#[derive(Default)]
struct Ways {
    found: Mutex<HashMap<String, HashSet<Part>>>,
}

impl Ways {
    fn known(&self, service: &str) -> HashSet<Part> {
        self.found
            .lock()
            .unwrap()
            .get(service)
            .cloned()
            .unwrap_or_default()
    }

    fn learn(&self, service: &str, parts: HashSet<Part>) {
        let mut map = self.found.lock().unwrap();
        if parts.is_empty() {
            map.remove(service);
        } else {
            map.insert(service.to_string(), parts);
        }
    }
}

/// Async AI client handling OpenAI-compatible and Anthropic endpoints, streaming SSE,
/// parameter fallback learning, local LLMs (Ollama / LM Studio), and cancellation.
pub struct AIClient {
    credentials: Arc<Credentials>,
    settings: Arc<AppSettings>,
    http: reqwest::Client,
    ways: Ways,
    running: Mutex<HashMap<String, JoinHandle<()>>>,
}

impl AIClient {
    pub fn new(credentials: Arc<Credentials>, settings: Arc<AppSettings>) -> Self {
        Self::with_idle_timeout(credentials, settings, Duration::from_secs(DEFAULT_IDLE_SECS))
    }

    pub fn with_idle_timeout(
        credentials: Arc<Credentials>,
        settings: Arc<AppSettings>,
        idle: Duration,
    ) -> Self {
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .read_timeout(idle)
            .connect_timeout(Duration::from_secs(15))
            .build()
            .expect("failed to construct reqwest client");
        Self {
            credentials,
            settings,
            http,
            ways: Ways::default(),
            running: Mutex::new(HashMap::new()),
        }
    }

    fn chosen(&self) -> Chosen {
        Chosen {
            address: self.settings.ai_address(),
            model: self.settings.ai_model(),
            wire: AIWire::from_name(self.settings.ai_format().as_deref()),
        }
    }

    /// Starts a streaming AI request owned by `owner` (window label) and sends deltas through `emit`.
    pub fn start<F>(self: &Arc<Self>, owner: String, id: String, asked: Asked, emit: F)
    where
        F: Fn(AiStreamEvent) + Send + Sync + 'static,
    {
        let key = format!("{owner}/{id}");
        let chosen = self.chosen();
        let client = Arc::clone(self);
        let emit = Arc::new(emit);

        let task_key = key.clone();
        let task_id = id.clone();
        let handle = tokio::spawn(async move {
            let emit_delta = Arc::clone(&emit);
            let delta_id = task_id.clone();
            let result = client
                .ask(asked, chosen, move |text| {
                    emit_delta(AiStreamEvent::Delta {
                        id: delta_id.clone(),
                        text,
                    });
                })
                .await;

            client.running.lock().unwrap().remove(&task_key);

            match result {
                Ok(_) => emit(AiStreamEvent::Done { id: task_id }),
                Err(err) => {
                    let cut_short = matches!(err, Failure::CutShort);
                    emit(AiStreamEvent::Error {
                        id: task_id,
                        message: format_reason(&err),
                        cut_short,
                    });
                }
            }
        });

        let mut running = self.running.lock().unwrap();
        if let Some(prev) = running.insert(key, handle) {
            prev.abort();
        }
    }

    pub fn cancel(&self, owner: &str, id: &str) {
        let key = format!("{owner}/{id}");
        if let Some(handle) = self.running.lock().unwrap().remove(&key) {
            handle.abort();
        }
    }

    pub fn cancel_all(&self, owner: &str) {
        let prefix = format!("{owner}/");
        let mut running = self.running.lock().unwrap();
        let keys: Vec<String> = running
            .keys()
            .filter(|k| k.starts_with(&prefix))
            .cloned()
            .collect();
        for key in keys {
            if let Some(handle) = running.remove(&key) {
                handle.abort();
            }
        }
    }

    /// Returns the name of the active model (settings -> env/login shell -> default).
    pub async fn current_model(&self) -> String {
        let chosen = self.chosen();
        if let Some(model) = chosen.model {
            return model;
        }
        let creds = Arc::clone(&self.credentials);
        tokio::task::spawn_blocking(move || creds.model().unwrap_or_else(|| DEFAULT_MODEL.into()))
            .await
            .unwrap_or_else(|_| DEFAULT_MODEL.into())
    }

    /// Lists usable models from the active service's `/models` endpoint.
    pub async fn list_models(&self) -> Vec<String> {
        let chosen = self.chosen();
        let Ok(access) = self.resolve_access(chosen).await else {
            return Vec::new();
        };
        let url = access.wire.models_url(&access.endpoint);
        let headers = build_headers(access.wire, access.key.as_ref().map(|k| k.value.as_str()), false);
        let Ok(resp) = self
            .http
            .get(url)
            .headers(headers)
            .timeout(Duration::from_secs(15))
            .send()
            .await
        else {
            return Vec::new();
        };
        if resp.status().as_u16() != 200 {
            return Vec::new();
        }
        let Ok(bytes) = resp.bytes().await else {
            return Vec::new();
        };
        usable_models(&bytes, access.wire)
    }

    /// Sends a short test prompt and reports a one-line human-readable status.
    pub async fn test_connection(&self) -> String {
        let chosen = self.chosen();
        let began = Instant::now();
        let asked = Asked {
            messages: vec![serde_json::json!({
                "role": "user",
                "content": "Reply with the single word: ok"
            })],
            max_tokens: Some(1024),
            effort: Some("low".into()),
            schema: None,
        };
        let said = Arc::new(Mutex::new(String::new()));
        let said_cb = Arc::clone(&said);
        match self
            .ask(asked, chosen, move |text| {
                said_cb.lock().unwrap().push_str(&text);
            })
            .await
        {
            Ok(access) => {
                let reply = said.lock().unwrap().trim().to_string();
                if reply.is_empty() {
                    return format!(
                        "The service answered, but said nothing. Check the model in Settings ({SETTINGS_SHORTCUT})."
                    );
                }
                let took = began.elapsed().as_secs_f64();
                let key_desc = access
                    .key
                    .as_ref()
                    .map(|k| format!("the key {}", describe_source(k.source)))
                    .unwrap_or_else(|| "no key".to_string());
                format!(
                    "Connected: {} answered in {:.1} s, with {}.",
                    access.model, took, key_desc
                )
            }
            Err(err) => format_reason(&err),
        }
    }

    /// Builds a snapshot of effective AI & sound settings for the Settings window.
    pub async fn settings_snapshot(&self) -> SettingsSnapshot {
        let ai_address = self.settings.ai_address().unwrap_or_default();
        let ai_model = self.settings.ai_model().unwrap_or_default();
        let ai_format = self.settings.ai_format().unwrap_or_default();
        let sound = self.settings.sound_enabled();
        let chosen_address = self.settings.ai_address();
        let creds = Arc::clone(&self.credentials);

        let (address_placeholder, model_placeholder, automatic_wire, key_info) =
            tokio::task::spawn_blocking(move || {
                let env_address = creds.address().unwrap_or_else(|| DEFAULT_ADDRESS.into());
                let env_model = creds.model().unwrap_or_else(|| DEFAULT_MODEL.into());
                let effective_address = chosen_address.as_deref().unwrap_or(&env_address);
                let wire = resolve_wire(effective_address, None, &creds);
                let key_info = AIWire::web(effective_address).map(|url| {
                    let luna = is_lunaroute(&url, creds.lunaroute_address().as_deref());
                    let key = creds.key(luna);
                    let kept = key.is_none() && !luna && creds.key(true).is_some();
                    (key, kept)
                });
                (env_address, env_model, wire, key_info)
            })
            .await
            .unwrap_or_else(|_| {
                (
                    DEFAULT_ADDRESS.into(),
                    DEFAULT_MODEL.into(),
                    AIWire::OpenAI,
                    None,
                )
            });

        let (key_note, has_saved_key, using_fallback_store) = match key_info {
            Some((Some(found), _)) => {
                let saved = matches!(
                    found.source,
                    KeySource::Settings | KeySource::SettingsFallback
                );
                let fallback = found.source == KeySource::SettingsFallback;
                let note = format!("Using the key {}.", describe_source(found.source));
                (note, saved, fallback)
            }
            Some((None, true)) => (
                format!(
                    "The key in {} is LunaRoute's, and is not sent to this address. Paste one here, or set {}.",
                    KEY_NAMES[1], KEY_NAMES[0]
                ),
                false,
                false,
            ),
            _ => (
                format!("No key yet. Paste one here, or set {}.", KEY_NAMES[0]),
                false,
                false,
            ),
        };

        SettingsSnapshot {
            ai_address,
            ai_model,
            ai_format,
            address_placeholder,
            model_placeholder,
            automatic_format_title: format!("Automatic: {}", automatic_wire.title()),
            key_note,
            has_saved_key,
            using_fallback_store,
            sound,
            shortcut_hint: SETTINGS_SHORTCUT.to_string(),
        }
    }

    async fn resolve_access(&self, chosen: Chosen) -> Result<Access, Failure> {
        let creds = Arc::clone(&self.credentials);
        tokio::task::spawn_blocking(move || {
            let address = chosen
                .address
                .or_else(|| creds.address())
                .unwrap_or_else(|| DEFAULT_ADDRESS.to_string());
            let wire = resolve_wire(&address, chosen.wire, &creds);
            let endpoint = wire.endpoint(&address).ok_or(Failure::NotAnAddress)?;
            if endpoint.scheme().eq_ignore_ascii_case("http") && !is_nearby(&endpoint) {
                return Err(Failure::InTheClear);
            }
            let luna_routes = is_lunaroute(&endpoint, creds.lunaroute_address().as_deref());
            let key = creds.key(luna_routes);
            if key.is_none() && is_usual(&endpoint) {
                return Err(Failure::NoKey);
            }
            let model = chosen
                .model
                .or_else(|| creds.model())
                .unwrap_or_else(|| DEFAULT_MODEL.to_string());
            Ok(Access {
                key,
                wire,
                endpoint,
                model,
                luna_routes,
            })
        })
        .await
        .map_err(|_| Failure::Failed("internal task failed".into()))?
    }

    async fn ask<F>(&self, asked: Asked, chosen: Chosen, on_text: F) -> Result<Access, Failure>
    where
        F: Fn(String) + Send + Sync,
    {
        let access = self.resolve_access(chosen).await?;
        let wire = access.wire;
        let service = access.service_key();
        let mut known = self.ways.known(&service);
        let mut parts = known.clone();
        let mut room: u32 = 1;

        let build_body = |parts: &HashSet<Part>, room: u32| -> Map<String, Value> {
            let mut req = asked.clone();
            if let Some(most) = req.max_tokens {
                let scaled = most.saturating_mul(room).min(MOST_ROOM);
                req.max_tokens = Some(most.max(scaled));
            }
            let mut body = wire.body(&req, &access.model, access.luna_routes);
            for &part in wire.parts() {
                if parts.contains(&part) {
                    wire.fit(part, &mut body);
                }
            }
            body
        };

        let mut body = build_body(&parts, room);
        let mut heard_any = false;

        loop {
            match self
                .send(&body, &access, |text| {
                    heard_any = true;
                    on_text(text);
                })
                .await
            {
                Ok(()) => {
                    if parts != known {
                        self.ways.learn(&service, parts);
                    }
                    return Ok(access);
                }
                Err(Failure::Refused(refusal)) => {
                    let of_request = matches!(refusal.status, 400 | 422);
                    if of_request {
                        if let Some(&part) = wire
                            .parts()
                            .iter()
                            .find(|&&p| wire.refuses(p, &body, &refusal.whole))
                        {
                            parts.insert(part);
                            body = build_body(&parts, room);
                            continue;
                        }
                        if room > 1 {
                            return Err(Failure::CutShort);
                        }
                        if !known.is_empty() {
                            known.clear();
                            parts.clear();
                            self.ways.learn(&service, HashSet::new());
                            body = build_body(&parts, room);
                            continue;
                        }
                    }
                    return Err(Failure::Refused(refusal));
                }
                Err(Failure::CutShort) => {
                    let can_double = !heard_any
                        && room < 4
                        && asked
                            .max_tokens
                            .is_some_and(|most| most.saturating_mul(room) < MOST_ROOM);
                    if !can_double {
                        return Err(Failure::CutShort);
                    }
                    room *= 2;
                    body = build_body(&parts, room);
                }
                Err(other) => return Err(other),
            }
        }
    }

    async fn send<F>(
        &self,
        body: &Map<String, Value>,
        access: &Access,
        mut on_text: F,
    ) -> Result<(), Failure>
    where
        F: FnMut(String),
    {
        let headers = build_headers(access.wire, access.key.as_ref().map(|k| k.value.as_str()), true);
        let resp = self
            .http
            .post(access.endpoint.clone())
            .headers(headers)
            .json(body)
            .send()
            .await
            .map_err(Failure::Network)?;

        let status = resp.status().as_u16();
        let key_value = access.key.as_ref().map(|k| k.value.as_str());

        if !(200..300).contains(&status) {
            let mut said = Vec::new();
            let mut stream = resp.bytes_stream();
            while let Some(chunk) = stream.next().await {
                let bytes = chunk.map_err(Failure::Network)?;
                let remaining = 4096usize.saturating_sub(said.len());
                if remaining == 0 {
                    break;
                }
                said.extend_from_slice(&bytes[..bytes.len().min(remaining)]);
                if said.len() >= 4096 {
                    break;
                }
            }
            return Err(Failure::Refused(Refusal {
                status,
                said: words_in_body(&said, key_value),
                whole: String::from_utf8_lossy(&said).to_string(),
                keyed: access.key.is_some(),
            }));
        }

        let is_json = resp
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(|ct| {
                ct.split(';')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .eq_ignore_ascii_case("application/json")
            })
            .unwrap_or(false);

        let mut finished = false;
        let mut handle_heard =
            |result: Result<Heard, WireFailed>, finished: &mut bool| -> Result<bool, Failure> {
                let heard = match result {
                    Ok(h) => h,
                    Err(failed) => {
                        let msg = words_of_error(&failed.error, key_value)
                            .unwrap_or_else(|| "it gave no reason".into());
                        return Err(Failure::Failed(msg));
                    }
                };
                if let Some(text) = heard.text {
                    if !text.is_empty() {
                        on_text(text);
                    }
                }
                if heard.cut_short {
                    return Err(Failure::CutShort);
                }
                if heard.finished {
                    *finished = true;
                }
                Ok(heard.over)
            };

        if is_json {
            let whole = resp.bytes().await.map_err(Failure::Network)?;
            handle_heard(access.wire.whole(&whole), &mut finished)?;
            return Ok(());
        }

        // Split strictly on 0x0A so raw U+2028/U+2029/U+0085 inside JSON strings stay intact.
        let mut line: Vec<u8> = Vec::new();
        let mut stream = resp.bytes_stream();
        'read: while let Some(chunk) = stream.next().await {
            let bytes = chunk.map_err(Failure::Network)?;
            for &b in &bytes {
                if b == b'\n' {
                    if line.last() == Some(&b'\r') {
                        line.pop();
                    }
                    if let Ok(text_line) = std::str::from_utf8(&line) {
                        if handle_heard(access.wire.hear(text_line), &mut finished)? {
                            line.clear();
                            break 'read;
                        }
                    }
                    line.clear();
                } else {
                    line.push(b);
                }
            }
        }

        if !finished && !line.is_empty() {
            if let Ok(text_line) = std::str::from_utf8(&line) {
                handle_heard(access.wire.hear(text_line), &mut finished)?;
            }
        }
        if !finished {
            return Err(Failure::IncompleteStream);
        }
        Ok(())
    }
}

fn build_headers(wire: AIWire, key: Option<&str>, streaming: bool) -> HeaderMap {
    let mut headers = HeaderMap::new();
    if streaming {
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        headers.insert(ACCEPT, HeaderValue::from_static("text/event-stream"));
    } else {
        headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
    }
    match wire {
        AIWire::OpenAI => {
            if let Some(k) = key {
                if let Ok(val) = HeaderValue::from_str(&format!("Bearer {k}")) {
                    headers.insert(AUTHORIZATION, val);
                }
            }
        }
        AIWire::Anthropic => {
            headers.insert("anthropic-version", HeaderValue::from_static("2023-06-01"));
            if let Some(k) = key {
                if let Ok(val) = HeaderValue::from_str(k) {
                    headers.insert("x-api-key", val);
                }
            }
        }
    }
    headers
}

pub fn resolve_wire(address: &str, chosen: Option<AIWire>, creds: &Credentials) -> AIWire {
    chosen
        .or_else(|| AIWire::from_name(creds.format().as_deref()))
        .unwrap_or_else(|| AIWire::taken(address))
}

pub fn describe_source(source: KeySource) -> &'static str {
    match source {
        KeySource::Settings => "saved in your keyring",
        KeySource::SettingsFallback => "saved locally (no OS keyring daemon available)",
        KeySource::Environment => "from the app's environment",
        KeySource::LoginShell => "from your login shell",
    }
}

fn is_lunaroute(endpoint: &Url, said: Option<&str>) -> bool {
    let host = AIWire::host(endpoint);
    if host == "lunaroute.com" || host.ends_with(".lunaroute.com") {
        return true;
    }
    let Some(theirs) = said.and_then(AIWire::web) else {
        return false;
    };
    let place = |u: &Url| {
        let port = u
            .port()
            .unwrap_or(if u.scheme().eq_ignore_ascii_case("http") {
                80
            } else {
                443
            });
        format!("{}:{port}", AIWire::host(u))
    };
    place(&theirs) == place(endpoint)
}

fn is_usual(endpoint: &Url) -> bool {
    Url::parse(DEFAULT_ADDRESS)
        .ok()
        .map(|u| AIWire::host(endpoint) == AIWire::host(&u))
        .unwrap_or(false)
}

/// Checks whether a URL targets localhost or a private/local network where plain HTTP is allowed.
pub fn is_nearby(endpoint: &Url) -> bool {
    let host = AIWire::host(endpoint);
    if host.is_empty() {
        return false;
    }
    if host.contains(':') {
        return host == "::1"
            || host.starts_with("fe80:")
            || host.starts_with("fc")
            || host.starts_with("fd");
    }
    if host.starts_with("0x") || host.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        let Ok(ip) = host.parse::<Ipv4Addr>() else {
            return false;
        };
        let [a, b, _, _] = ip.octets();
        return matches!(
            (a, b),
            (127, _) | (10, _) | (192, 168) | (169, 254) | (172, 16..=31)
        );
    }
    !host.contains('.') || host.ends_with(".local")
}

fn format_reason(error: &Failure) -> String {
    match error {
        Failure::NoKey => format!("No API key — add one in Settings ({SETTINGS_SHORTCUT})"),
        Failure::NotAnAddress => {
            format!("The address in Settings ({SETTINGS_SHORTCUT}) is not a web address.")
        }
        Failure::InTheClear => {
            "Only an address on this machine or its own network may be plain http. Use https."
                .into()
        }
        Failure::Refused(r) => match r.status {
            401 | 403 => {
                if r.keyed {
                    format!(
                        "The key was not accepted ({}). Check it in Settings ({SETTINGS_SHORTCUT}).",
                        r.status
                    )
                } else {
                    format!(
                        "This service wants a key ({}). Add one in Settings ({SETTINGS_SHORTCUT}).",
                        r.status
                    )
                }
            }
            300..=399 => format!(
                "The address in Settings ({SETTINGS_SHORTCUT}) sends requests on elsewhere ({}), and they are not followed.",
                r.status
            ),
            429 => "Too many requests, or out of quota (429). Try again in a moment.".into(),
            500.. => format!("The AI service had a problem ({}). Try again in a moment.", r.status),
            status => match &r.said {
                Some(s) => format!("The request was refused ({status}): {s}"),
                None => format!("The request was refused ({status})."),
            },
        },
        Failure::Failed(said) => format!("The AI service had a problem: {said}"),
        Failure::CutShort => {
            "The AI ran out of room before it finished its answer. Try again.".into()
        }
        Failure::IncompleteStream => {
            "The connection was lost before the answer was complete.".into()
        }
        Failure::Network(err) => {
            if err.is_timeout() {
                "The AI took too long to answer.".into()
            } else if err.is_connect() {
                format!(
                    "Could not reach the AI service. Check the network, and the address in Settings ({SETTINGS_SHORTCUT})."
                )
            } else if err.is_body() || err.is_decode() {
                "The connection was lost before the answer was complete.".into()
            } else {
                "The request to the AI service failed.".into()
            }
        }
    }
}

fn words_in_body(body: &[u8], key: Option<&str>) -> Option<String> {
    let obj: Value = serde_json::from_slice(body).ok()?;
    let target = obj.get("error").or_else(|| obj.get("message"))?;
    words_of_error(target, key)
}

fn words_of_error(error: &Value, key: Option<&str>) -> Option<String> {
    let said = error
        .get("message")
        .and_then(|m| m.as_str())
        .or_else(|| error.as_str())?;
    let line = said.lines().next()?.trim();
    if line.is_empty() {
        return None;
    }
    let clean = match key {
        Some(secret) if !secret.is_empty() => line.replace(secret, "(the key)"),
        _ => line.to_string(),
    };
    let mut chars = clean.chars();
    let truncated: String = chars.by_ref().take(140).collect();
    if chars.next().is_some() {
        Some(format!("{truncated}…"))
    } else {
        Some(truncated)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::credentials::MemorySecretStore;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    async fn spawn_mock_server<F, Fut>(handler: F) -> String
    where
        F: Fn(String, String) -> Fut + Send + Sync + 'static,
        Fut: std::future::Future<Output = String> + Send + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handler = Arc::new(handler);
        tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                let handler = Arc::clone(&handler);
                tokio::spawn(async move {
                    let mut buf = Vec::new();
                    let mut tmp = [0u8; 4096];
                    let mut header_end = None;
                    let mut content_len = 0usize;
                    loop {
                        let Ok(n) = socket.read(&mut tmp).await else {
                            return;
                        };
                        if n == 0 {
                            break;
                        }
                        buf.extend_from_slice(&tmp[..n]);
                        if header_end.is_none() {
                            if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                                header_end = Some(pos + 4);
                                let headers = String::from_utf8_lossy(&buf[..pos]);
                                for line in headers.lines() {
                                    if let Some((k, v)) = line.split_once(':') {
                                        if k.eq_ignore_ascii_case("content-length") {
                                            content_len = v.trim().parse().unwrap_or(0);
                                        }
                                    }
                                }
                            }
                        }
                        if let Some(end) = header_end {
                            if buf.len() >= end + content_len {
                                break;
                            }
                        }
                    }
                    let split = header_end.unwrap_or(buf.len());
                    let head = String::from_utf8_lossy(&buf[..split]).to_string();
                    let body = String::from_utf8_lossy(&buf[split..]).to_string();
                    let response = handler(head, body).await;
                    let _ = socket.write_all(response.as_bytes()).await;
                    let _ = socket.shutdown().await;
                });
            }
        });
        format!("http://127.0.0.1:{}/v1", addr.port())
    }

    fn make_client(address: &str, key: Option<&str>, format: Option<&str>) -> Arc<AIClient> {
        let mem = Arc::new(MemorySecretStore::default());
        let creds = Arc::new(Credentials::with_sources(mem, HashMap::new(), None));
        if let Some(k) = key {
            creds.save(Some(k)).unwrap();
        }
        let settings = Arc::new(AppSettings::in_memory());
        settings.set_ai_address(Some(address));
        settings.set_ai_model(Some("test-model"));
        settings.set_ai_format(format);
        Arc::new(AIClient::new(creds, settings))
    }

    #[test]
    fn nearby_allows_private_and_rejects_public_http() {
        assert!(is_nearby(&Url::parse("http://localhost:11434/v1").unwrap()));
        assert!(is_nearby(&Url::parse("http://127.0.0.1:1234/v1").unwrap()));
        assert!(is_nearby(&Url::parse("http://[::1]:8080/v1").unwrap()));
        assert!(is_nearby(&Url::parse("http://192.168.1.50:8000/v1").unwrap()));
        assert!(is_nearby(&Url::parse("http://mac-studio.local:11434/v1").unwrap()));
        assert!(is_nearby(&Url::parse("http://ollama:11434/v1").unwrap()));
        assert!(!is_nearby(&Url::parse("http://api.openai.com/v1").unwrap()));
        assert!(!is_nearby(&Url::parse("http://8.8.8.8/v1").unwrap()));
    }

    #[tokio::test]
    async fn streams_openai_and_learns_parameter_fallback() {
        let seen_bodies = Arc::new(Mutex::new(Vec::<Value>::new()));
        let seen_clone = Arc::clone(&seen_bodies);

        let url = spawn_mock_server(move |_head, body| {
            let seen_clone = Arc::clone(&seen_clone);
            async move {
                let parsed: Value = serde_json::from_str(&body).unwrap();
                seen_clone.lock().unwrap().push(parsed.clone());

                if parsed.get("max_tokens").is_some() {
                    let err = r#"{"error":{"message":"Unsupported parameter: 'max_tokens'. Use 'max_completion_tokens'."}}"#;
                    return format!(
                        "HTTP/1.1 400 Bad Request\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                        err.len(),
                        err
                    );
                }
                if parsed.get("reasoning_effort").is_some() {
                    let err = r#"{"error":{"message":"Unknown parameter: 'reasoning_effort'"}}"#;
                    return format!(
                        "HTTP/1.1 400 Bad Request\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                        err.len(),
                        err
                    );
                }
                let sse = concat!(
                    "data: {\"choices\":[{\"delta\":{\"content\":\"Hello \"}}]}\n\n",
                    "data: {\"choices\":[{\"delta\":{\"content\":\"world\"},\"finish_reason\":\"stop\"}]}\n\n",
                    "data: [DONE]\n\n"
                );
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\n\r\n{}",
                    sse.len(),
                    sse
                )
            }
        })
        .await;

        // No key — exercises local LLM (Ollama / LM Studio) path too!
        let client = make_client(&url, None, Some("openai"));
        let report = client.test_connection().await;
        assert!(report.starts_with("Connected: test-model answered in "), "got: {report}");
        assert!(report.contains("with no key."), "got: {report}");

        // First call took 3 attempts (refuse max_tokens, refuse reasoning_effort, succeed).
        assert_eq!(seen_bodies.lock().unwrap().len(), 3);

        // Second call should remember learned parameters and succeed in 1 attempt.
        let report2 = client.test_connection().await;
        assert!(report2.starts_with("Connected: "), "got: {report2}");
        assert_eq!(seen_bodies.lock().unwrap().len(), 4);
    }

    #[tokio::test]
    async fn streams_anthropic_and_doubles_room_on_cut_short() {
        let attempts = Arc::new(Mutex::new(Vec::<u64>::new()));
        let attempts_clone = Arc::clone(&attempts);

        let url = spawn_mock_server(move |_head, body| {
            let attempts_clone = Arc::clone(&attempts_clone);
            async move {
                let parsed: Value = serde_json::from_str(&body).unwrap();
                let max_t = parsed["max_tokens"].as_u64().unwrap_or(0);
                attempts_clone.lock().unwrap().push(max_t);
                if max_t < 2000 {
                    // Cut short with no visible text (simulates thinking eating budget).
                    let sse = concat!(
                        "data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"max_tokens\"}}\n\n",
                        "data: {\"type\":\"message_stop\"}\n\n"
                    );
                    return format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\n\r\n{}",
                        sse.len(),
                        sse
                    );
                }
                let sse = concat!(
                    "data: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"text_delta\",\"text\":\"ok\"}}\n\n",
                    "data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"}}\n\n",
                    "data: {\"type\":\"message_stop\"}\n\n"
                );
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\n\r\n{}",
                    sse.len(),
                    sse
                )
            }
        })
        .await;

        let client = make_client(&url, Some("sk-ant-test"), Some("anthropic"));
        let report = client.test_connection().await;
        assert!(report.starts_with("Connected: test-model"), "got: {report}");
        assert_eq!(*attempts.lock().unwrap(), vec![1024, 2048]);
    }

    #[tokio::test]
    async fn lists_models_and_redacts_key_on_error() {
        let url = spawn_mock_server(move |head, _body| async move {
            if head.starts_with("GET ") {
                let json = r#"{"data":[{"id":"qwen2.5"},{"id":"llama3.2"}]}"#;
                return format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                    json.len(),
                    json
                );
            }
            let err = r#"{"error":{"message":"Bad token sk-super-secret-123 provided"}}"#;
            format!(
                "HTTP/1.1 400 Bad Request\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                err.len(),
                err
            )
        })
        .await;

        let client = make_client(&url, Some("sk-super-secret-123"), Some("openai"));
        assert_eq!(
            client.list_models().await,
            vec!["llama3.2".to_string(), "qwen2.5".to_string()]
        );

        let err = client.test_connection().await;
        assert!(!err.contains("sk-super-secret-123"), "key leaked: {err}");
        assert!(err.contains("(the key)"), "got: {err}");
    }

    #[tokio::test]
    async fn rejects_plain_http_to_public_host() {
        let client = make_client("http://api.openai.com/v1", Some("sk-test"), Some("openai"));
        let report = client.test_connection().await;
        assert!(report.contains("Use https."), "got: {report}");
    }
}
