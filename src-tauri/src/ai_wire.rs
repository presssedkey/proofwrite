use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::HashSet;
use std::sync::OnceLock;
use url::Url;

/// How the app speaks to an AI service: OpenAI chat completions or Anthropic messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AIWire {
    #[serde(rename = "openai")]
    OpenAI,
    #[serde(rename = "anthropic")]
    Anthropic,
}

impl AIWire {
    pub fn raw_value(self) -> &'static str {
        match self {
            AIWire::OpenAI => "openai",
            AIWire::Anthropic => "anthropic",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            AIWire::OpenAI => "OpenAI-style",
            AIWire::Anthropic => "Anthropic-style",
        }
    }

    pub fn from_name(word: Option<&str>) -> Option<Self> {
        match word?.trim().to_ascii_lowercase().as_str() {
            "openai" => Some(Self::OpenAI),
            "anthropic" => Some(Self::Anthropic),
            _ => None,
        }
    }

    /// Infers the wire format from an address when no explicit format is chosen.
    pub fn taken(address: &str) -> Self {
        let Some(url) = Self::web(address) else {
            return Self::OpenAI;
        };
        let path = url.path().to_ascii_lowercase();
        if path.ends_with("/chat/completions") {
            return Self::OpenAI;
        }
        if path.ends_with("/messages") {
            return Self::Anthropic;
        }
        let host = Self::host(&url);
        if host == "anthropic.com" || host.ends_with(".anthropic.com") {
            Self::Anthropic
        } else {
            Self::OpenAI
        }
    }

    /// Parses an http/https web URL with a valid host.
    pub fn web(address: &str) -> Option<Url> {
        let url = Url::parse(address.trim()).ok()?;
        let scheme = url.scheme().to_ascii_lowercase();
        if (scheme == "https" || scheme == "http") && url.host_str().is_some() {
            Some(url)
        } else {
            None
        }
    }

    /// Lowercase host without a trailing FQDN dot or IPv6 brackets.
    pub fn host(url: &Url) -> String {
        let raw = url.host_str().unwrap_or("").to_ascii_lowercase();
        let trimmed = raw.strip_suffix('.').unwrap_or(&raw);
        let unbracketed = trimmed
            .strip_prefix('[')
            .and_then(|s| s.strip_suffix(']'))
            .unwrap_or(trimmed);
        unbracketed.to_string()
    }

    /// Resolves the completion/messages endpoint URL for `address`.
    pub fn endpoint(self, address: &str) -> Option<Url> {
        let mut url = Self::web(address)?;
        let mine = match self {
            AIWire::OpenAI => "/chat/completions",
            AIWire::Anthropic => "/messages",
        };
        let others = match self {
            AIWire::OpenAI => "/messages",
            AIWire::Anthropic => "/chat/completions",
        };
        let mut path = url.path().to_string();
        while path.ends_with('/') {
            path.pop();
        }
        if !path.to_ascii_lowercase().ends_with(mine) {
            if path.to_ascii_lowercase().ends_with(others) {
                let new_len = path.len() - others.len();
                path.truncate(new_len);
                while path.ends_with('/') {
                    path.pop();
                }
            }
            if self == AIWire::Anthropic && !path.to_ascii_lowercase().ends_with("/v1") {
                path.push_str("/v1/messages");
            } else {
                path.push_str(mine);
            }
        }
        url.set_path(&path);
        Some(url)
    }

    /// Resolves the `/models` endpoint beside a completion/messages endpoint.
    pub fn models_url(self, endpoint: &Url) -> Url {
        let mut url = endpoint.clone();
        let mut path = url.path().to_string();
        let mine = match self {
            AIWire::OpenAI => "/chat/completions",
            AIWire::Anthropic => "/messages",
        };
        if path.to_ascii_lowercase().ends_with(mine) {
            path.truncate(path.len() - mine.len());
        }
        path.push_str("/models");
        url.set_path(&path);
        url
    }

    /// Builds the JSON request body for this wire format.
    pub fn body(self, asked: &Asked, model: &str, luna_routes: bool) -> Map<String, Value> {
        let mut body = Map::new();
        body.insert("model".into(), json!(model));
        body.insert("stream".into(), json!(true));

        match self {
            AIWire::OpenAI => {
                body.insert("messages".into(), Value::Array(asked.messages.clone()));
                if let Some(most) = asked.max_tokens {
                    body.insert("max_tokens".into(), json!(most));
                }
                if let Some(effort) = &asked.effort {
                    body.insert("reasoning_effort".into(), json!(effort));
                }
                if let Some(schema) = &asked.schema {
                    body.insert(
                        "response_format".into(),
                        json!({
                            "type": "json_schema",
                            "json_schema": {
                                "name": "answer",
                                "strict": true,
                                "schema": schema
                            }
                        }),
                    );
                }
            }
            AIWire::Anthropic => {
                let is_system = |m: &Value| {
                    m.get("role")
                        .and_then(|r| r.as_str())
                        .map(|r| r == "system")
                        .unwrap_or(false)
                };
                let mut system: Vec<String> = asked
                    .messages
                    .iter()
                    .filter(|m| is_system(m))
                    .filter_map(|m| m.get("content").and_then(|c| c.as_str()).map(String::from))
                    .collect();

                let mut config = Map::new();
                if let Some(effort) = &asked.effort {
                    config.insert("effort".into(), json!(effort));
                    if luna_routes {
                        body.insert("reasoning_effort".into(), json!(effort));
                    }
                }
                if let Some(schema) = &asked.schema {
                    config.insert(
                        "format".into(),
                        json!({ "type": "json_schema", "schema": schema }),
                    );
                    if let Ok(written) = serde_json::to_string(schema) {
                        system.push(format!(
                            "Answer with one JSON object and nothing else: no words before or after it, and no code fence. It must fit this JSON schema: {written}"
                        ));
                    }
                }
                let non_system: Vec<Value> = asked
                    .messages
                    .iter()
                    .filter(|m| !is_system(m))
                    .cloned()
                    .collect();
                body.insert("messages".into(), Value::Array(non_system));
                body.insert("max_tokens".into(), json!(asked.max_tokens.unwrap_or(4096)));
                if !system.is_empty() {
                    body.insert("system".into(), json!(system.join("\n\n")));
                }
                if !config.is_empty() {
                    body.insert("output_config".into(), Value::Object(config));
                }
            }
        }
        body
    }

    /// Parts of a request that a service may refuse, narrowest first.
    pub fn parts(self) -> &'static [Part] {
        match self {
            AIWire::OpenAI => &[Part::Room, Part::Effort],
            AIWire::Anthropic => &[
                Part::EffortForLunaRoute,
                Part::Effort,
                Part::Shape,
                Part::Config,
            ],
        }
    }

    /// Checks whether a 400/422 refusal body is rejecting `part` present in `body`.
    pub fn refuses(self, part: Part, body: &Map<String, Value>, refusal: &str) -> bool {
        let config = body.get("output_config").and_then(|v| v.as_object());
        match (self, part) {
            (AIWire::OpenAI, Part::Room) => {
                body.contains_key("max_tokens")
                    && re_max_tokens().is_match(refusal)
                    && re_unsupported_room().is_match(refusal)
            }
            (AIWire::OpenAI, Part::Effort) | (AIWire::Anthropic, Part::EffortForLunaRoute) => {
                body.contains_key("reasoning_effort") && re_reasoning_effort().is_match(refusal)
            }
            (AIWire::Anthropic, Part::Effort) => {
                config.is_some_and(|c| c.contains_key("effort")) && re_effort_word().is_match(refusal)
            }
            (AIWire::Anthropic, Part::Shape) => {
                config.is_some_and(|c| c.contains_key("format")) && re_shape_word().is_match(refusal)
            }
            (AIWire::Anthropic, Part::Config) => {
                config.is_some() && re_output_config().is_match(refusal)
            }
            _ => false,
        }
    }

    /// Adjusts `body` to work around a service refusing `part`.
    pub fn fit(self, part: Part, body: &mut Map<String, Value>) {
        let leave_out = |body: &mut Map<String, Value>, name: &str| {
            let empty = if let Some(config) = body.get_mut("output_config").and_then(|v| v.as_object_mut()) {
                config.remove(name);
                config.is_empty()
            } else {
                false
            };
            if empty {
                body.remove("output_config");
            }
        };

        match (self, part) {
            (AIWire::OpenAI, Part::Room) => {
                if let Some(most) = body.remove("max_tokens") {
                    body.insert("max_completion_tokens".into(), most);
                }
            }
            (AIWire::OpenAI, Part::Effort) | (AIWire::Anthropic, Part::EffortForLunaRoute) => {
                body.remove("reasoning_effort");
            }
            (AIWire::Anthropic, Part::Effort) => leave_out(body, "effort"),
            (AIWire::Anthropic, Part::Shape) => leave_out(body, "format"),
            (AIWire::Anthropic, Part::Config) => {
                body.remove("output_config");
            }
            _ => {}
        }
    }

    /// Parses one SSE line from a streaming response.
    pub fn hear(self, line: &str) -> Result<Heard, WireFailed> {
        let Some(rest) = line.strip_prefix("data:") else {
            return Ok(Heard::default());
        };
        let payload = rest.trim();
        if payload == "[DONE]" {
            return Ok(Heard {
                text: None,
                finished: true,
                cut_short: false,
                over: true,
            });
        }
        let Ok(Value::Object(event)) = serde_json::from_str::<Value>(payload) else {
            return Ok(Heard::default());
        };
        let mut heard = Heard::default();
        match self {
            AIWire::OpenAI => {
                if let Some(error) = event.get("error") {
                    return Err(WireFailed {
                        error: error.clone(),
                    });
                }
                let choice = event
                    .get("choices")
                    .and_then(|c| c.as_array())
                    .and_then(|a| a.first());
                if let Some(text) = choice
                    .and_then(|c| c.get("delta"))
                    .and_then(|d| d.get("content"))
                    .and_then(|t| t.as_str())
                {
                    if !text.is_empty() {
                        heard.text = Some(text.to_string());
                    }
                }
                if let Some(reason) = choice
                    .and_then(|c| c.get("finish_reason"))
                    .and_then(|r| r.as_str())
                {
                    if reason == "length" {
                        heard.cut_short = true;
                    } else {
                        heard.finished = true;
                    }
                }
            }
            AIWire::Anthropic => {
                let kind = event.get("type").and_then(|t| t.as_str());
                if let Some(error) = event.get("error") {
                    if kind.unwrap_or("error") == "error" {
                        return Err(WireFailed {
                            error: error.clone(),
                        });
                    }
                }
                match kind {
                    Some("content_block_delta") => {
                        let delta = event.get("delta");
                        if delta
                            .and_then(|d| d.get("type"))
                            .and_then(|t| t.as_str())
                            == Some("text_delta")
                        {
                            if let Some(text) = delta
                                .and_then(|d| d.get("text"))
                                .and_then(|t| t.as_str())
                            {
                                if !text.is_empty() {
                                    heard.text = Some(text.to_string());
                                }
                            }
                        }
                    }
                    Some("message_delta") => {
                        let stop_reason = event
                            .get("delta")
                            .and_then(|d| d.get("stop_reason"))
                            .and_then(|r| r.as_str());
                        apply_anthropic_stop(stop_reason, &mut heard)?;
                    }
                    Some("message_stop") => {
                        heard.finished = true;
                        heard.over = true;
                    }
                    _ => {}
                }
            }
        }
        Ok(heard)
    }

    /// Parses a non-streaming `application/json` response.
    pub fn whole(self, data: &[u8]) -> Result<Heard, WireFailed> {
        let answer = serde_json::from_slice::<Value>(data).ok();
        if let Some(error) = answer.as_ref().and_then(|a| a.get("error")) {
            return Err(WireFailed {
                error: error.clone(),
            });
        }
        let mut heard = Heard {
            text: None,
            finished: true,
            cut_short: false,
            over: true,
        };
        match self {
            AIWire::OpenAI => {
                let choice = answer
                    .as_ref()
                    .and_then(|a| a.get("choices"))
                    .and_then(|c| c.as_array())
                    .and_then(|a| a.first());
                heard.text = choice
                    .and_then(|c| c.get("message"))
                    .and_then(|m| m.get("content"))
                    .and_then(|t| t.as_str())
                    .map(String::from);
                heard.cut_short = choice
                    .and_then(|c| c.get("finish_reason"))
                    .and_then(|r| r.as_str())
                    == Some("length");
            }
            AIWire::Anthropic => {
                let text = answer
                    .as_ref()
                    .and_then(|a| a.get("content"))
                    .and_then(|c| c.as_array())
                    .map(|blocks| {
                        blocks
                            .iter()
                            .filter(|b| b.get("type").and_then(|t| t.as_str()) == Some("text"))
                            .filter_map(|b| b.get("text").and_then(|t| t.as_str()))
                            .collect::<String>()
                    })
                    .unwrap_or_default();
                if !text.is_empty() {
                    heard.text = Some(text);
                }
                let stop_reason = answer
                    .as_ref()
                    .and_then(|a| a.get("stop_reason"))
                    .and_then(|r| r.as_str());
                apply_anthropic_stop(stop_reason, &mut heard)?;
            }
        }
        Ok(heard)
    }
}

fn apply_anthropic_stop(reason: Option<&str>, heard: &mut Heard) -> Result<(), WireFailed> {
    match reason {
        None => Ok(()),
        Some("max_tokens") => {
            heard.cut_short = true;
            Ok(())
        }
        Some("refusal") => Err(WireFailed {
            error: json!("the model declined to answer"),
        }),
        Some("model_context_window_exceeded") => Err(WireFailed {
            error: json!("the piece and the answer together are more than the model can hold"),
        }),
        Some(_) => {
            heard.finished = true;
            Ok(())
        }
    }
}

/// Request parameters from the frontend.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Asked {
    pub messages: Vec<Value>,
    pub max_tokens: Option<u32>,
    pub effort: Option<String>,
    pub schema: Option<Value>,
}

/// Parts of a request that some services reject and we can adapt around.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Part {
    Room,
    Effort,
    EffortForLunaRoute,
    Shape,
    Config,
}

/// Result of parsing a single SSE line or complete JSON answer.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Heard {
    pub text: Option<String>,
    pub finished: bool,
    pub cut_short: bool,
    pub over: bool,
}

#[derive(Debug)]
pub struct WireFailed {
    pub error: Value,
}

/// Extracts usable model IDs from a `/models` JSON response, respecting LunaRoute
/// capability metadata when present.
pub fn usable_models(data: &[u8], wire: AIWire) -> Vec<String> {
    let Ok(Value::Object(listing)) = serde_json::from_slice::<Value>(data) else {
        return Vec::new();
    };
    let Some(models) = listing.get("data").and_then(|d| d.as_array()) else {
        return Vec::new();
    };
    let chats = match wire {
        AIWire::OpenAI => "openai_chat",
        AIWire::Anthropic => "anthropic_messages",
    };
    let tells = models
        .iter()
        .any(|m| m.get("capabilities").is_some_and(|c| c.is_object()));

    let mut seen = HashSet::new();
    for model in models {
        let Some(id) = model.get("id").and_then(|i| i.as_str()) else {
            continue;
        };
        if id.is_empty() {
            continue;
        }
        if !tells {
            seen.insert(id.to_string());
            continue;
        }
        let Some(can) = model.get("capabilities").and_then(|c| c.as_object()) else {
            continue;
        };
        if can.get(chats).and_then(|v| v.as_bool()) == Some(true)
            && can.get("json_schema").and_then(|v| v.as_bool()) == Some(true)
        {
            seen.insert(id.to_string());
            continue;
        }
        if wire == AIWire::Anthropic
            && can
                .get("messages")
                .and_then(|m| m.get("supported"))
                .and_then(|s| s.as_bool())
                == Some(true)
        {
            seen.insert(id.to_string());
        }
    }

    let mut names: Vec<String> = seen.into_iter().collect();
    names.sort_by(|a, b| a.to_ascii_lowercase().cmp(&b.to_ascii_lowercase()).then_with(|| a.cmp(b)));
    names
}

fn re_max_tokens() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new("(?i)max_tokens").unwrap())
}

fn re_unsupported_room() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new("(?i)max_completion_tokens|unsupported|not supported|unknown|unrecogni[sz]ed|unexpected|not permitted|not allowed").unwrap()
    })
}

fn re_reasoning_effort() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new("(?i)reasoning_effort").unwrap())
}

fn re_effort_word() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new("(?i)(?:^|[^A-Za-z-])effort(?:[^A-Za-z]|$)").unwrap())
}

fn re_shape_word() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new("(?i)(?:^|[^A-Za-z])(?:format|schema|structured)(?:[^A-Za-z]|$)").unwrap())
}

fn re_output_config() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new("(?i)output_config").unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn infers_wire_and_resolves_endpoints() {
        assert_eq!(AIWire::taken("https://api.anthropic.com"), AIWire::Anthropic);
        assert_eq!(
            AIWire::taken("https://gw.lunaroute.com/v1/messages"),
            AIWire::Anthropic
        );
        assert_eq!(AIWire::taken("https://gw.lunaroute.com/v1"), AIWire::OpenAI);
        assert_eq!(
            AIWire::taken("http://localhost:11434/v1"),
            AIWire::OpenAI
        );

        assert_eq!(
            AIWire::OpenAI
                .endpoint("https://gw.lunaroute.com/v1/")
                .unwrap()
                .as_str(),
            "https://gw.lunaroute.com/v1/chat/completions"
        );
        assert_eq!(
            AIWire::Anthropic
                .endpoint("https://api.anthropic.com")
                .unwrap()
                .as_str(),
            "https://api.anthropic.com/v1/messages"
        );
        // Switching format on a full URL strips the other format's suffix first.
        assert_eq!(
            AIWire::Anthropic
                .endpoint("https://gw.lunaroute.com/v1/chat/completions")
                .unwrap()
                .as_str(),
            "https://gw.lunaroute.com/v1/messages"
        );
        assert_eq!(
            AIWire::OpenAI
                .models_url(&Url::parse("https://gw.lunaroute.com/v1/chat/completions").unwrap())
                .as_str(),
            "https://gw.lunaroute.com/v1/models"
        );
    }

    #[test]
    fn builds_and_fits_refused_parameters() {
        let asked = Asked {
            messages: vec![
                json!({"role": "system", "content": "Be brief."}),
                json!({"role": "user", "content": "Hi"}),
            ],
            max_tokens: Some(500),
            effort: Some("low".into()),
            schema: Some(json!({"type": "object"})),
        };

        let mut openai = AIWire::OpenAI.body(&asked, "gpt-5", false);
        assert_eq!(openai["max_tokens"], 500);
        assert_eq!(openai["reasoning_effort"], "low");
        assert!(AIWire::OpenAI.refuses(
            Part::Room,
            &openai,
            "Unsupported parameter: 'max_tokens' is not supported with this model. Use 'max_completion_tokens'."
        ));
        AIWire::OpenAI.fit(Part::Room, &mut openai);
        assert!(!openai.contains_key("max_tokens"));
        assert_eq!(openai["max_completion_tokens"], 500);

        // Refusing max_tokens due to limit (not unsupported name) should NOT trigger Part::Room.
        let openai_orig = AIWire::OpenAI.body(&asked, "gpt-5", false);
        assert!(!AIWire::OpenAI.refuses(
            Part::Room,
            &openai_orig,
            "max_tokens exceeds model limit of 4096"
        ));

        let mut anth = AIWire::Anthropic.body(&asked, "claude-sonnet", true);
        assert_eq!(anth["reasoning_effort"], "low");
        assert_eq!(anth["output_config"]["effort"], "low");
        assert!(anth["system"]
            .as_str()
            .unwrap()
            .contains("Answer with one JSON object"));
        // "best-effort" should NOT falsely match Part::Effort.
        assert!(!AIWire::Anthropic.refuses(Part::Effort, &anth, "best-effort delivery failed"));
        assert!(AIWire::Anthropic.refuses(Part::Effort, &anth, "unknown field 'effort'"));
        AIWire::Anthropic.fit(Part::Effort, &mut anth);
        assert!(anth["output_config"].get("effort").is_none());
        assert!(anth["output_config"].get("format").is_some());
        AIWire::Anthropic.fit(Part::Shape, &mut anth);
        assert!(!anth.contains_key("output_config"));
    }

    #[test]
    fn parses_openai_and_anthropic_sse_and_whole() {
        let h1 = AIWire::OpenAI
            .hear(r#"data: {"choices":[{"delta":{"content":"hello"}}]}"#)
            .unwrap();
        assert_eq!(h1.text.as_deref(), Some("hello"));
        assert!(!h1.finished);

        let h2 = AIWire::OpenAI
            .hear(r#"data: {"choices":[{"delta":{},"finish_reason":"length"}]}"#)
            .unwrap();
        assert!(h2.cut_short);

        let h3 = AIWire::OpenAI.hear("data: [DONE]").unwrap();
        assert!(h3.finished && h3.over);

        let a1 = AIWire::Anthropic
            .hear(r#"data: {"type":"content_block_delta","delta":{"type":"text_delta","text":"world"}}"#)
            .unwrap();
        assert_eq!(a1.text.as_deref(), Some("world"));

        let a2 = AIWire::Anthropic
            .hear(r#"data: {"type":"message_delta","delta":{"stop_reason":"max_tokens"}}"#)
            .unwrap();
        assert!(a2.cut_short);

        let a3 = AIWire::Anthropic
            .hear(r#"data: {"type":"message_stop"}"#)
            .unwrap();
        assert!(a3.finished && a3.over);

        let refusal = AIWire::Anthropic
            .hear(r#"data: {"type":"message_delta","delta":{"stop_reason":"refusal"}}"#);
        assert!(refusal.is_err());

        let whole = AIWire::OpenAI
            .whole(br#"{"choices":[{"message":{"content":"all at once"},"finish_reason":"stop"}]}"#)
            .unwrap();
        assert_eq!(whole.text.as_deref(), Some("all at once"));
        assert!(whole.finished && !whole.cut_short);
    }

    #[test]
    fn filters_usable_models_with_and_without_capabilities() {
        let with_caps = br#"{
          "data": [
            {"id": "gpt-chat", "capabilities": {"openai_chat": true, "json_schema": true}},
            {"id": "embed-only", "capabilities": {"openai_chat": false, "json_schema": false}},
            {"id": "claude-msg", "capabilities": {"messages": {"supported": true}}}
          ]
        }"#;
        assert_eq!(
            usable_models(with_caps, AIWire::OpenAI),
            vec!["gpt-chat".to_string()]
        );
        assert_eq!(
            usable_models(with_caps, AIWire::Anthropic),
            vec!["claude-msg".to_string()]
        );

        let plain = br#"{"data":[{"id":"llama3.2"},{"id":"qwen2.5"},{"id":"llama3.2"}]}"#;
        assert_eq!(
            usable_models(plain, AIWire::OpenAI),
            vec!["llama3.2".to_string(), "qwen2.5".to_string()]
        );
    }
}
