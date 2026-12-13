use crate::ai_wire::Asked;
use crate::credentials::Credentials;
use crate::providers::{ModelOption, ProviderId};
use base64::Engine;
use serde_json::Value;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

fn valid_email(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.contains('@') && trimmed.contains('.') && !trimmed.contains(char::is_whitespace) {
        Some(trimmed.to_string())
    } else {
        None
    }
}

fn jwt_email(token: &str) -> Option<String> {
    let payload = token.split('.').nth(1)?;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload.trim_end_matches('='))
        .ok()?;
    let json: Value = serde_json::from_slice(&bytes).ok()?;
    json.get("email").and_then(|v| v.as_str()).and_then(valid_email)
}

fn codex_cached_email() -> Option<String> {
    let path = dirs::home_dir()?.join(".codex").join("auth.json");
    let raw = std::fs::read_to_string(path).ok()?;
    let json: Value = serde_json::from_str(&raw).ok()?;
    let id_token = json.pointer("/tokens/id_token")?.as_str()?;
    jwt_email(id_token)
}

fn gemini_cached_email() -> Option<String> {
    let path = dirs::home_dir()?.join(".gemini").join("google_accounts.json");
    let raw = std::fs::read_to_string(path).ok()?;
    let json: Value = serde_json::from_str(&raw).ok()?;
    json.get("active").and_then(|v| v.as_str()).and_then(valid_email)
}

fn grok_cached_email() -> Option<String> {
    let path = dirs::home_dir()?.join(".grok").join("auth.json");
    let raw = std::fs::read_to_string(path).ok()?;
    let json: Value = serde_json::from_str(&raw).ok()?;
    let map = json.as_object()?;
    for value in map.values() {
        if let Some(email) = value.get("email").and_then(|v| v.as_str()).and_then(valid_email) {
            return Some(email);
        }
    }
    None
}

#[derive(Debug, Clone)]
pub struct CliProbe {
    pub installed: bool,
    pub ready: bool,
    pub status_text: String,
    pub detail: String,
    pub models: Vec<ModelOption>,
}

impl CliProbe {
    fn missing(name: &str) -> Self {
        Self {
            installed: false,
            ready: false,
            status_text: "not installed".into(),
            detail: format!("Install the {name} CLI to use your subscription here without copying keys."),
            models: Vec::new(),
        }
    }
}

/// Checks whether the `claude` CLI is installed and signed in.
pub async fn probe_claude(creds: &Credentials) -> CliProbe {
    let Some(bin) = creds.resolve_binary("claude") else {
        return CliProbe::missing("Claude Code");
    };
    let path_env = creds.effective_path();
    let output = tokio::time::timeout(
        Duration::from_secs(10),
        Command::new(&bin)
            .args(["auth", "status"])
            .env("PATH", &path_env)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .output(),
    )
    .await;

    let Ok(Ok(out)) = output else {
        return CliProbe {
            installed: true,
            ready: false,
            status_text: "couldn't check".into(),
            detail: "Found the claude CLI, but couldn't check its sign-in status.".into(),
            models: Vec::new(),
        };
    };

    let text = String::from_utf8_lossy(&out.stdout);
    if let Ok(json) = serde_json::from_str::<Value>(&text) {
        if json.get("loggedIn").and_then(|v| v.as_bool()) == Some(true) {
            let email = json.get("email").and_then(|v| v.as_str()).unwrap_or("").trim();
            let detail = if !email.is_empty() {
                format!("Signed in via Claude CLI ({email}).")
            } else {
                "Signed in via Claude CLI.".into()
            };
            return CliProbe {
                installed: true,
                ready: true,
                status_text: "signed in".into(),
                detail,
                models: Vec::new(),
            };
        }
    }

    CliProbe {
        installed: true,
        ready: false,
        status_text: "sign in needed".into(),
        detail: "Run claude auth login in Terminal, then check again.".into(),
        models: Vec::new(),
    }
}

/// Checks whether the `codex` CLI is installed and signed in.
pub async fn probe_codex(creds: &Credentials) -> CliProbe {
    let Some(bin) = creds.resolve_binary("codex") else {
        return CliProbe::missing("Codex");
    };
    let path_env = creds.effective_path();
    let output = tokio::time::timeout(
        Duration::from_secs(10),
        Command::new(&bin)
            .args(["login", "status"])
            .env("PATH", &path_env)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .output(),
    )
    .await;

    let Ok(Ok(out)) = output else {
        return CliProbe {
            installed: true,
            ready: false,
            status_text: "couldn't check".into(),
            detail: "Found the codex CLI, but couldn't check its sign-in status.".into(),
            models: Vec::new(),
        };
    };

    let combined = format!(
        "{} {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    if out.status.success() && combined.to_ascii_lowercase().contains("logged in") {
        let detail = match codex_cached_email() {
            Some(email) => format!("Signed in via Codex CLI ({email})."),
            None => "Signed in via Codex CLI.".into(),
        };
        return CliProbe {
            installed: true,
            ready: true,
            status_text: "signed in".into(),
            detail,
            models: Vec::new(),
        };
    }

    CliProbe {
        installed: true,
        ready: false,
        status_text: "sign in needed".into(),
        detail: "Run codex login in Terminal, then check again.".into(),
        models: Vec::new(),
    }
}

/// Checks whether the Antigravity CLI (`agy`) is installed and signed in, and loads its live model list.
pub async fn probe_antigravity(creds: &Credentials) -> CliProbe {
    let Some(bin) = creds.resolve_binary("agy") else {
        return CliProbe::missing("Antigravity (agy)");
    };
    let path_env = creds.effective_path();
    let mut child = match Command::new(&bin)
        .arg("models")
        .env("PATH", &path_env)
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
    {
        Ok(c) => c,
        Err(_) => {
            return CliProbe {
                installed: true,
                ready: false,
                status_text: "couldn't check".into(),
                detail: "Found the agy CLI, but couldn't start it.".into(),
                models: Vec::new(),
            };
        }
    };

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let read_stderr = tokio::spawn(async move {
        let mut buf = String::new();
        if let Some(mut err) = stderr {
            use tokio::io::AsyncReadExt;
            let _ = err.read_to_string(&mut buf).await;
        }
        buf
    });

    // `agy models` streams all `<id>\t<label>` lines as soon as models arrive (~1-2s), then
    // can linger for several seconds during background shutdown. Wait up to 12s for the first
    // model line, and once models start arriving finish promptly after 600ms of silence or EOF.
    let mut models = Vec::new();
    let mut timed_out = false;
    if let Some(out) = stdout {
        let mut lines = BufReader::new(out).lines();
        loop {
            let limit = if models.is_empty() {
                Duration::from_secs(12)
            } else {
                Duration::from_millis(600)
            };
            match tokio::time::timeout(limit, lines.next_line()).await {
                Ok(Ok(Some(line))) => {
                    models.extend(parse_agy_models(&line));
                }
                Ok(Ok(None)) | Ok(Err(_)) => break,
                Err(_) => {
                    if models.is_empty() {
                        timed_out = true;
                    }
                    break;
                }
            }
        }
    }

    if !models.is_empty() {
        let _ = child.kill().await;
        return CliProbe {
            installed: true,
            ready: true,
            status_text: "signed in".into(),
            detail: "Signed in via Antigravity CLI.".into(),
            models,
        };
    }

    if timed_out {
        let _ = child.kill().await;
    } else {
        let _ = tokio::time::timeout(Duration::from_secs(2), child.wait()).await;
    }
    let err_out = tokio::time::timeout(Duration::from_millis(300), read_stderr)
        .await
        .ok()
        .and_then(|r| r.ok())
        .unwrap_or_default();

    if err_out.to_ascii_lowercase().contains("sign in") {
        return CliProbe {
            installed: true,
            ready: false,
            status_text: "sign in needed".into(),
            detail: "Run agy login in Terminal, then check again.".into(),
            models: Vec::new(),
        };
    }

    if timed_out {
        return CliProbe {
            installed: true,
            ready: false,
            status_text: "couldn't check".into(),
            detail: "Checking Antigravity CLI timed out. Try checking again.".into(),
            models: Vec::new(),
        };
    }

    CliProbe {
        installed: true,
        ready: false,
        status_text: "sign in needed".into(),
        detail: "Run agy login in Terminal, then check again.".into(),
        models: Vec::new(),
    }
}

/// Checks whether the `gemini` CLI is installed and has credentials or API key available.
pub async fn probe_gemini(creds: &Credentials) -> CliProbe {
    let Some(bin) = creds.resolve_binary("gemini") else {
        return CliProbe::missing("Gemini");
    };
    let has_env_key = creds.key_for_provider(ProviderId::Gemini, false).is_some();
    let has_oauth = dirs::home_dir()
        .map(|h| {
            let dir = h.join(".gemini");
            dir.join("oauth_creds.json").is_file() || dir.join("google_accounts.json").is_file()
        })
        .unwrap_or(false);

    let path_env = creds.effective_path();
    let models = match tokio::time::timeout(
        Duration::from_secs(6),
        Command::new(&bin)
            .arg("--list-models")
            .env("PATH", &path_env)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .output(),
    )
    .await
    {
        Ok(Ok(out)) if out.status.success() => {
            parse_gemini_models(&String::from_utf8_lossy(&out.stdout))
        }
        _ => Vec::new(),
    };

    if has_env_key || has_oauth {
        let detail = if has_oauth {
            match gemini_cached_email() {
                Some(email) => format!("Signed in via Gemini CLI ({email})."),
                None => "Signed in via Gemini CLI.".into(),
            }
        } else {
            "Signed in via Gemini CLI (API key).".into()
        };
        return CliProbe {
            installed: true,
            ready: true,
            status_text: "signed in".into(),
            detail,
            models,
        };
    }

    CliProbe {
        installed: true,
        ready: false,
        status_text: "sign in needed".into(),
        detail: "Run gemini in Terminal, then check again.".into(),
        models,
    }
}

/// Checks whether the `grok` CLI is installed and signed in, and loads its available models.
pub async fn probe_grok(creds: &Credentials) -> CliProbe {
    let Some(bin) = creds.resolve_binary("grok") else {
        return CliProbe::missing("Grok");
    };
    let path_env = creds.effective_path();
    let has_local_auth = dirs::home_dir()
        .map(|h| {
            let p = h.join(".grok").join("auth.json");
            std::fs::metadata(&p).map(|m| m.is_file() && m.len() > 2).unwrap_or(false)
        })
        .unwrap_or(false);

    let output = tokio::time::timeout(
        Duration::from_secs(12),
        Command::new(&bin)
            .arg("whoami")
            .env("PATH", &path_env)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .output(),
    )
    .await;

    let Ok(Ok(out)) = output else {
        // If `grok whoami` timed out on slow Wi-Fi but local auth credentials exist,
        // treat Grok as ready so it doesn't vanish from the dropdown.
        if has_local_auth {
            let detail = match grok_cached_email() {
                Some(email) => format!("Signed in via Grok CLI ({email})."),
                None => "Signed in via Grok CLI.".into(),
            };
            return CliProbe {
                installed: true,
                ready: true,
                status_text: "signed in".into(),
                detail,
                models: Vec::new(),
            };
        }
        return CliProbe {
            installed: true,
            ready: false,
            status_text: "couldn't check".into(),
            detail: "Checking Grok CLI timed out. Try checking again.".into(),
            models: Vec::new(),
        };
    };

    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let clean = strip_ansi(&combined);
    let email = clean
        .split_whitespace()
        .find(|tok| tok.contains('@') && tok.contains('.'))
        .map(|tok| tok.trim_matches(|c: char| !c.is_alphanumeric() && c != '@' && c != '.' && c != '_' && c != '-' && c != '+'))
        .unwrap_or("");

    if out.status.success() && clean.to_ascii_lowercase().contains("logged in") {
        let models = match tokio::time::timeout(
            Duration::from_secs(12),
            Command::new(&bin)
                .arg("models")
                .env("PATH", &path_env)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .kill_on_drop(true)
                .output(),
        )
        .await
        {
            Ok(Ok(m)) if m.status.success() => {
                parse_grok_models(&strip_ansi(&String::from_utf8_lossy(&m.stdout)))
            }
            _ => Vec::new(),
        };

        let detail = if !email.is_empty() {
            format!("Signed in via Grok CLI ({email}).")
        } else if let Some(cached) = grok_cached_email() {
            format!("Signed in via Grok CLI ({cached}).")
        } else {
            "Signed in via Grok CLI.".into()
        };

        return CliProbe {
            installed: true,
            ready: true,
            status_text: "signed in".into(),
            detail,
            models,
        };
    }

    CliProbe {
        installed: true,
        ready: false,
        status_text: "sign in needed".into(),
        detail: "Run grok login in Terminal, then check again.".into(),
        models: Vec::new(),
    }
}

pub fn parse_grok_models(output: &str) -> Vec<ModelOption> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for line in output.lines() {
        let trimmed = line.trim();
        let Some(rest) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        else {
            continue;
        };
        let rest = rest.trim();
        let (id, is_default) = if let Some(stripped) = rest.strip_suffix("(default)") {
            (stripped.trim(), true)
        } else {
            (rest, false)
        };
        if id.is_empty() || id.contains(' ') || !seen.insert(id.to_string()) {
            continue;
        }
        let label = if id == "default" {
            "Account default".to_string()
        } else if is_default {
            format!("{id} (default)")
        } else {
            id.to_string()
        };
        out.push(ModelOption::new(id, label));
    }
    out
}

pub fn parse_agy_models(output: &str) -> Vec<ModelOption> {
    output
        .lines()
        .filter_map(|line| {
            let (id, label) = line.split_once('\t')?;
            let id = id.trim();
            let label = label.trim();
            if id.is_empty() || id.contains(' ') {
                return None;
            }
            Some(ModelOption::new(id, if label.is_empty() { id } else { label }))
        })
        .collect()
}

pub fn parse_gemini_models(output: &str) -> Vec<ModelOption> {
    let mut out = Vec::new();
    for line in output.lines() {
        if line.starts_with(' ') || line.starts_with('\t') || line.trim().is_empty() {
            continue;
        }
        let trimmed = line.trim();
        if trimmed.ends_with(':') {
            continue;
        }
        if let Some((id_part, rest)) = trimmed.split_once('(') {
            let id = id_part.trim();
            let label = rest.trim_end_matches(')').trim();
            if !id.is_empty() && !id.contains(' ') {
                out.push(ModelOption::new(
                    id,
                    if label.is_empty() { id } else { label },
                ));
            }
        }
    }
    out
}

#[derive(Debug, PartialEq, Eq)]
pub enum ClaudeEvent {
    Delta(String),
    FallbackText(String),
    Error(String),
    Ignore,
}

pub fn parse_claude_line(line: &str) -> ClaudeEvent {
    let Ok(Value::Object(obj)) = serde_json::from_str::<Value>(line) else {
        return ClaudeEvent::Ignore;
    };
    match obj.get("type").and_then(|v| v.as_str()) {
        Some("stream_event") => {
            let Some(ev) = obj.get("event").and_then(|v| v.as_object()) else {
                return ClaudeEvent::Ignore;
            };
            if ev.get("type").and_then(|v| v.as_str()) == Some("content_block_delta") {
                if let Some(delta) = ev.get("delta").and_then(|v| v.as_object()) {
                    if delta.get("type").and_then(|v| v.as_str()) == Some("text_delta") {
                        if let Some(text) = delta.get("text").and_then(|v| v.as_str()) {
                            if !text.is_empty() {
                                return ClaudeEvent::Delta(text.to_string());
                            }
                        }
                    }
                }
            }
            ClaudeEvent::Ignore
        }
        Some("assistant") => {
            let text: String = obj
                .get("message")
                .and_then(|m| m.get("content"))
                .and_then(|c| c.as_array())
                .map(|blocks| {
                    blocks
                        .iter()
                        .filter(|b| b.get("type").and_then(|t| t.as_str()) == Some("text"))
                        .filter_map(|b| b.get("text").and_then(|t| t.as_str()))
                        .collect()
                })
                .unwrap_or_default();
            if text.is_empty() {
                ClaudeEvent::Ignore
            } else {
                ClaudeEvent::FallbackText(text)
            }
        }
        Some("result") => {
            let is_error = obj
                .get("is_error")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let result_text = obj
                .get("result")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if is_error {
                let msg = if result_text.is_empty() {
                    "Claude CLI returned an error.".into()
                } else {
                    result_text
                };
                ClaudeEvent::Error(msg)
            } else if !result_text.is_empty() {
                ClaudeEvent::FallbackText(result_text)
            } else {
                ClaudeEvent::Ignore
            }
        }
        _ => {
            if obj.get("is_error").and_then(|v| v.as_bool()) == Some(true) {
                let msg = obj
                    .get("result")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Claude CLI returned an error.")
                    .to_string();
                return ClaudeEvent::Error(msg);
            }
            ClaudeEvent::Ignore
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum CodexEvent {
    Text(String),
    Error(String),
    Ignore,
}

pub fn parse_codex_line(line: &str) -> CodexEvent {
    let Ok(Value::Object(obj)) = serde_json::from_str::<Value>(line) else {
        return CodexEvent::Ignore;
    };
    match obj.get("type").and_then(|v| v.as_str()) {
        Some("item.completed") => {
            let Some(item) = obj.get("item").and_then(|v| v.as_object()) else {
                return CodexEvent::Ignore;
            };
            if item.get("type").and_then(|v| v.as_str()) == Some("agent_message") {
                if let Some(text) = item.get("text").and_then(|v| v.as_str()) {
                    if !text.is_empty() {
                        return CodexEvent::Text(text.to_string());
                    }
                }
            }
            CodexEvent::Ignore
        }
        Some("turn.failed") => {
            let msg = obj
                .get("error")
                .and_then(|e| e.get("message").and_then(|m| m.as_str()).or_else(|| e.as_str()))
                .unwrap_or("Codex failed to complete the request.")
                .to_string();
            CodexEvent::Error(msg)
        }
        Some("error") => {
            let msg = obj
                .get("message")
                .and_then(|m| m.as_str())
                .unwrap_or("Codex returned an error.")
                .to_string();
            CodexEvent::Error(msg)
        }
        _ => CodexEvent::Ignore,
    }
}

fn build_prompts(asked: &Asked) -> (String, String) {
    let mut system_parts: Vec<String> = Vec::new();
    let mut user_parts: Vec<String> = Vec::new();

    for msg in &asked.messages {
        let role = msg.get("role").and_then(|r| r.as_str()).unwrap_or("user");
        let content = msg.get("content").and_then(|c| c.as_str()).unwrap_or("");
        if content.is_empty() {
            continue;
        }
        match role {
            "system" => system_parts.push(content.to_string()),
            "assistant" => user_parts.push(format!("Assistant:\n{content}")),
            _ => user_parts.push(content.to_string()),
        }
    }

    if let Some(schema) = &asked.schema {
        if let Ok(written) = serde_json::to_string(schema) {
            system_parts.push(format!(
                "Answer with one JSON object and nothing else: no words before or after it, and no code fence. It must fit this JSON schema: {written}"
            ));
        }
    }

    (system_parts.join("\n\n"), user_parts.join("\n\n"))
}

/// Streams a writing request through the user's installed `claude` CLI subscription.
pub async fn run_claude_cli<F>(
    creds: &Credentials,
    asked: &Asked,
    model: &str,
    mut on_text: F,
) -> Result<(), String>
where
    F: FnMut(String),
{
    let bin = creds
        .resolve_binary("claude")
        .ok_or_else(|| "Claude CLI was not found. Install Claude Code or switch provider in Settings.".to_string())?;

    let (system_prompt, user_prompt) = build_prompts(asked);
    let effective_model = if model.trim().is_empty() {
        "sonnet"
    } else {
        model.trim()
    };

    let mut cmd = Command::new(&bin);
    cmd.args([
        "-p",
        "--output-format",
        "stream-json",
        "--verbose",
        "--include-partial-messages",
        "--no-session-persistence",
        "--tools",
        "",
        "--disable-slash-commands",
        "--strict-mcp-config",
        "--setting-sources",
        "",
        "--model",
        effective_model,
    ]);

    // Haiku rejects --effort; apply effort for Sonnet/Opus models.
    if let Some(effort) = asked.effort.as_deref() {
        if !effective_model.to_ascii_lowercase().contains("haiku") {
            cmd.args(["--effort", effort]);
        }
    }
    if !system_prompt.is_empty() {
        cmd.args(["--system-prompt", &system_prompt]);
    }

    let mut child = cmd
        .env("PATH", creds.effective_path())
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("Could not start Claude CLI: {e}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(user_prompt.as_bytes()).await;
        let _ = stdin.shutdown().await;
    }

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "Claude CLI produced no output stream.".to_string())?;
    let stderr = child.stderr.take();

    let stderr_task = tokio::spawn(async move {
        let mut buf = String::new();
        if let Some(mut err) = stderr {
            use tokio::io::AsyncReadExt;
            let _ = err.read_to_string(&mut buf).await;
        }
        buf
    });

    let mut lines = BufReader::new(stdout).lines();
    let mut emitted_any = false;
    let mut fallback: Option<String> = None;
    let mut last_error: Option<String> = None;

    while let Ok(Some(line)) = lines.next_line().await {
        match parse_claude_line(&line) {
            ClaudeEvent::Delta(text) => {
                emitted_any = true;
                on_text(text);
            }
            ClaudeEvent::FallbackText(text) => {
                if !emitted_any {
                    fallback = Some(text);
                }
            }
            ClaudeEvent::Error(err) => {
                last_error = Some(err);
            }
            ClaudeEvent::Ignore => {}
        }
    }

    let status = child
        .wait()
        .await
        .map_err(|e| format!("Claude CLI wait failed: {e}"))?;
    let err_out = stderr_task.await.unwrap_or_default();

    if !emitted_any {
        if let Some(text) = fallback {
            emitted_any = true;
            on_text(text);
        }
    }

    if let Some(err) = last_error {
        return Err(first_clean_line(&err));
    }
    if !status.success() {
        let detail = first_clean_line(&err_out);
        if detail.is_empty() {
            return Err("Claude CLI failed. Check that you are signed in (`claude auth status`).".into());
        }
        return Err(format!("Claude CLI failed: {detail}"));
    }
    if !emitted_any {
        return Err("Claude CLI answered with no text. Try switching to Sonnet in Settings.".into());
    }
    Ok(())
}

/// Runs a writing request through the user's installed `codex` CLI (ChatGPT subscription).
pub async fn run_codex_cli<F>(
    creds: &Credentials,
    asked: &Asked,
    model: &str,
    mut on_text: F,
) -> Result<(), String>
where
    F: FnMut(String),
{
    let bin = creds
        .resolve_binary("codex")
        .ok_or_else(|| "Codex CLI was not found. Install Codex or switch provider in Settings.".to_string())?;

    let (system_prompt, user_prompt) = build_prompts(asked);
    let combined_prompt = if system_prompt.is_empty() {
        user_prompt
    } else {
        format!("{system_prompt}\n\n---\n\n{user_prompt}")
    };

    let mut schema_file = None;
    if let Some(schema) = &asked.schema {
        if let Ok(mut tmp) = tempfile::Builder::new()
            .prefix("proofwrite-schema-")
            .suffix(".json")
            .tempfile()
        {
            if serde_json::to_writer(&mut tmp, schema).is_ok() {
                schema_file = Some(tmp);
            }
        }
    }

    let mut cmd = Command::new(&bin);
    cmd.args([
        "exec",
        "--json",
        "--ephemeral",
        "--skip-git-repo-check",
        "--ignore-user-config",
        "--ignore-rules",
        "--sandbox",
        "read-only",
        "-C",
    ]);
    cmd.arg(std::env::temp_dir());

    let trimmed_model = model.trim();
    if !trimmed_model.is_empty() && !trimmed_model.eq_ignore_ascii_case("default") {
        cmd.args(["-m", trimmed_model]);
    }
    if let Some(ref tmp) = schema_file {
        cmd.arg("--output-schema").arg(tmp.path());
    }
    cmd.arg("-");

    let mut child = cmd
        .env("PATH", creds.effective_path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("Could not start Codex CLI: {e}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(combined_prompt.as_bytes()).await;
        let _ = stdin.shutdown().await;
    }

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "Codex CLI produced no output stream.".to_string())?;
    let stderr = child.stderr.take();

    let stderr_task = tokio::spawn(async move {
        let mut buf = String::new();
        if let Some(mut err) = stderr {
            use tokio::io::AsyncReadExt;
            let _ = err.read_to_string(&mut buf).await;
        }
        buf
    });

    let mut lines = BufReader::new(stdout).lines();
    let mut emitted_any = false;
    let mut last_error: Option<String> = None;

    while let Ok(Some(line)) = lines.next_line().await {
        match parse_codex_line(&line) {
            CodexEvent::Text(text) => {
                emitted_any = true;
                on_text(text);
            }
            CodexEvent::Error(err) => {
                last_error = Some(err);
            }
            CodexEvent::Ignore => {}
        }
    }

    let status = child
        .wait()
        .await
        .map_err(|e| format!("Codex CLI wait failed: {e}"))?;
    let err_out = stderr_task.await.unwrap_or_default();
    drop(schema_file);

    if let Some(err) = last_error {
        return Err(first_clean_line(&err));
    }
    if !status.success() {
        let detail = first_clean_line(&err_out);
        if detail.is_empty() {
            return Err("Codex CLI failed. Check that you are signed in (`codex login status`).".into());
        }
        return Err(format!("Codex CLI failed: {detail}"));
    }
    if !emitted_any {
        return Err("Codex CLI answered with no text.".into());
    }
    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
pub enum AgyEvent {
    Delta(String),
    FallbackText(String),
    Error(String),
    Ignore,
}

pub fn parse_agy_line(line: &str) -> AgyEvent {
    let Ok(Value::Object(obj)) = serde_json::from_str::<Value>(line) else {
        return AgyEvent::Ignore;
    };
    match obj.get("event").and_then(|v| v.as_str()) {
        Some("step_update") => {
            let Some(update) = obj.get("step_update").and_then(|v| v.as_object()) else {
                return AgyEvent::Ignore;
            };
            if update.get("step_type").and_then(|v| v.as_str()) == Some("agent_response") {
                if let Some(delta) = update.get("text_delta").and_then(|v| v.as_str()) {
                    if !delta.is_empty() {
                        return AgyEvent::Delta(delta.to_string());
                    }
                }
            }
            AgyEvent::Ignore
        }
        Some("result") => {
            let Some(res) = obj.get("result").and_then(|v| v.as_object()) else {
                return AgyEvent::Ignore;
            };
            let status = res.get("status").and_then(|v| v.as_str()).unwrap_or("");
            if status.eq_ignore_ascii_case("ERROR") {
                let err = res
                    .get("error")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Antigravity CLI returned an error.")
                    .to_string();
                return AgyEvent::Error(err);
            }
            if let Some(response) = res.get("response").and_then(|v| v.as_str()) {
                if !response.is_empty() {
                    return AgyEvent::FallbackText(response.to_string());
                }
            }
            AgyEvent::Ignore
        }
        _ => AgyEvent::Ignore,
    }
}

/// Streams a writing request through the user's installed Antigravity (`agy`) CLI.
pub async fn run_antigravity_cli<F>(
    creds: &Credentials,
    asked: &Asked,
    model: &str,
    mut on_text: F,
) -> Result<(), String>
where
    F: FnMut(String),
{
    let bin = creds
        .resolve_binary("agy")
        .ok_or_else(|| "Antigravity CLI (`agy`) was not found. Install it or switch provider in Settings.".to_string())?;

    let (system_prompt, user_prompt) = build_prompts(asked);
    let combined_prompt = if system_prompt.is_empty() {
        user_prompt
    } else {
        format!("{system_prompt}\n\n---\n\n{user_prompt}")
    };

    let mut schema_file = None;
    if let Some(schema) = &asked.schema {
        if let Ok(mut tmp) = tempfile::Builder::new()
            .prefix("proofwrite-agy-schema-")
            .suffix(".json")
            .tempfile()
        {
            if serde_json::to_writer(&mut tmp, schema).is_ok() {
                schema_file = Some(tmp);
            }
        }
    }

    let mut cmd = Command::new(&bin);
    cmd.args(["--output-format", "stream-json", "--disable-slash-commands"]);
    let trimmed_model = model.trim();
    if !trimmed_model.is_empty() {
        cmd.args(["--model", trimmed_model]);
    }
    if let Some(ref tmp) = schema_file {
        cmd.arg("--json-schema").arg(tmp.path());
    }
    cmd.arg("--print").arg(&combined_prompt);

    let mut child = cmd
        .env("PATH", creds.effective_path())
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("Could not start Antigravity CLI: {e}"))?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "Antigravity CLI produced no output stream.".to_string())?;
    let stderr = child.stderr.take();

    let stderr_task = tokio::spawn(async move {
        let mut buf = String::new();
        if let Some(mut err) = stderr {
            use tokio::io::AsyncReadExt;
            let _ = err.read_to_string(&mut buf).await;
        }
        buf
    });

    let mut lines = BufReader::new(stdout).lines();
    let mut emitted_any = false;
    let mut fallback: Option<String> = None;
    let mut last_error: Option<String> = None;

    while let Ok(Some(line)) = lines.next_line().await {
        match parse_agy_line(&line) {
            AgyEvent::Delta(text) => {
                emitted_any = true;
                on_text(text);
            }
            AgyEvent::FallbackText(text) => {
                if !emitted_any {
                    fallback = Some(text);
                }
            }
            AgyEvent::Error(err) => {
                last_error = Some(err);
            }
            AgyEvent::Ignore => {}
        }
    }

    let status = child
        .wait()
        .await
        .map_err(|e| format!("Antigravity CLI wait failed: {e}"))?;
    let err_out = stderr_task.await.unwrap_or_default();
    drop(schema_file);

    if !emitted_any {
        if let Some(text) = fallback {
            emitted_any = true;
            on_text(text);
        }
    }

    if let Some(err) = last_error {
        return Err(first_clean_line(&err));
    }
    if !status.success() {
        let detail = first_clean_line(&err_out);
        if detail.is_empty() {
            return Err("Antigravity CLI failed. Check that you are signed in (`agy login`).".into());
        }
        return Err(format!("Antigravity CLI failed: {detail}"));
    }
    if !emitted_any {
        return Err("Antigravity CLI answered with no text.".into());
    }
    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
pub enum GeminiCliEvent {
    Delta(String),
    FallbackText(String),
    Error(String),
    Ignore,
}

pub fn parse_gemini_line(line: &str) -> GeminiCliEvent {
    let Ok(Value::Object(obj)) = serde_json::from_str::<Value>(line) else {
        return GeminiCliEvent::Ignore;
    };
    match obj.get("type").and_then(|v| v.as_str()) {
        Some("message") => {
            if obj.get("role").and_then(|v| v.as_str()) != Some("assistant") {
                return GeminiCliEvent::Ignore;
            }
            let content = obj
                .get("content")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if content.is_empty() {
                return GeminiCliEvent::Ignore;
            }
            if obj.get("delta").and_then(|v| v.as_bool()) == Some(true) {
                GeminiCliEvent::Delta(content.to_string())
            } else {
                GeminiCliEvent::FallbackText(content.to_string())
            }
        }
        Some("error") => {
            let msg = obj
                .get("message")
                .and_then(|v| v.as_str())
                .or_else(|| obj.get("error").and_then(|e| e.get("message").and_then(|m| m.as_str())))
                .unwrap_or("Gemini CLI returned an error.")
                .to_string();
            GeminiCliEvent::Error(msg)
        }
        Some("result") => {
            if obj.get("status").and_then(|v| v.as_str()) == Some("error") {
                let msg = obj
                    .get("error")
                    .and_then(|e| e.get("message").and_then(|m| m.as_str()).or_else(|| e.as_str()))
                    .unwrap_or("Gemini CLI failed.")
                    .to_string();
                return GeminiCliEvent::Error(msg);
            }
            if let Some(resp) = obj.get("response").and_then(|v| v.as_str()) {
                if !resp.is_empty() {
                    return GeminiCliEvent::FallbackText(resp.to_string());
                }
            }
            GeminiCliEvent::Ignore
        }
        _ => GeminiCliEvent::Ignore,
    }
}

/// Streams a writing request through the user's installed `gemini` CLI.
pub async fn run_gemini_cli<F>(
    creds: &Credentials,
    asked: &Asked,
    model: &str,
    mut on_text: F,
) -> Result<(), String>
where
    F: FnMut(String),
{
    let bin = creds
        .resolve_binary("gemini")
        .ok_or_else(|| "Gemini CLI was not found. Install it or switch provider in Settings.".to_string())?;

    let (system_prompt, user_prompt) = build_prompts(asked);
    let combined_prompt = if system_prompt.is_empty() {
        user_prompt
    } else {
        format!("{system_prompt}\n\n---\n\n{user_prompt}")
    };

    let mut cmd = Command::new(&bin);
    cmd.args(["--output-format", "stream-json"]);
    let trimmed_model = model.trim();
    if !trimmed_model.is_empty() && !trimmed_model.eq_ignore_ascii_case("auto") {
        cmd.args(["-m", trimmed_model]);
    }
    cmd.args(["-p", ""]);

    let mut child = cmd
        .env("PATH", creds.effective_path())
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("Could not start Gemini CLI: {e}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(combined_prompt.as_bytes()).await;
        let _ = stdin.shutdown().await;
    }

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "Gemini CLI produced no output stream.".to_string())?;
    let stderr = child.stderr.take();

    let stderr_task = tokio::spawn(async move {
        let mut buf = String::new();
        if let Some(mut err) = stderr {
            use tokio::io::AsyncReadExt;
            let _ = err.read_to_string(&mut buf).await;
        }
        buf
    });

    let mut lines = BufReader::new(stdout).lines();
    let mut emitted_any = false;
    let mut fallback: Option<String> = None;
    let mut last_error: Option<String> = None;

    while let Ok(Some(line)) = lines.next_line().await {
        match parse_gemini_line(&line) {
            GeminiCliEvent::Delta(text) => {
                emitted_any = true;
                on_text(text);
            }
            GeminiCliEvent::FallbackText(text) => {
                if !emitted_any {
                    fallback = Some(text);
                }
            }
            GeminiCliEvent::Error(err) => {
                last_error = Some(err);
            }
            GeminiCliEvent::Ignore => {}
        }
    }

    let status = child
        .wait()
        .await
        .map_err(|e| format!("Gemini CLI wait failed: {e}"))?;
    let err_out = stderr_task.await.unwrap_or_default();

    if !emitted_any {
        if let Some(text) = fallback {
            emitted_any = true;
            on_text(text);
        }
    }

    if let Some(err) = last_error {
        return Err(first_clean_line(&err));
    }
    if !status.success() {
        let detail = strip_ansi(&first_clean_line(&err_out));
        if detail.is_empty() {
            return Err("Gemini CLI failed. Run `gemini` in Terminal once to sign in.".into());
        }
        return Err(format!("Gemini CLI failed: {detail}"));
    }
    if !emitted_any {
        return Err("Gemini CLI answered with no text.".into());
    }
    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
pub enum GrokCliEvent {
    Delta(String),
    FallbackText(String),
    Error(String),
    Ignore,
}

pub fn parse_grok_line(line: &str) -> GrokCliEvent {
    let Ok(Value::Object(obj)) = serde_json::from_str::<Value>(line) else {
        return GrokCliEvent::Ignore;
    };
    match obj.get("type").and_then(|v| v.as_str()) {
        Some("thinking") => GrokCliEvent::Ignore,
        Some("assistant") => {
            let text: String = obj
                .get("message")
                .and_then(|m| m.get("content"))
                .and_then(|c| c.as_array())
                .map(|blocks| {
                    blocks
                        .iter()
                        .filter(|b| b.get("type").and_then(|t| t.as_str()) == Some("text"))
                        .filter_map(|b| b.get("text").and_then(|t| t.as_str()))
                        .collect()
                })
                .unwrap_or_default();
            if text.is_empty() {
                return GrokCliEvent::Ignore;
            }
            if obj.contains_key("timestamp_ms") {
                GrokCliEvent::Delta(text)
            } else {
                GrokCliEvent::FallbackText(text)
            }
        }
        Some("result") => {
            let is_error = obj
                .get("is_error")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let result_text = obj
                .get("result")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if is_error {
                let msg = if result_text.is_empty() {
                    obj.get("error")
                        .and_then(|e| e.as_str())
                        .unwrap_or("Grok CLI returned an error.")
                        .to_string()
                } else {
                    result_text
                };
                GrokCliEvent::Error(msg)
            } else if !result_text.is_empty() {
                GrokCliEvent::FallbackText(result_text)
            } else {
                GrokCliEvent::Ignore
            }
        }
        Some("error") => {
            let msg = obj
                .get("message")
                .and_then(|v| v.as_str())
                .or_else(|| obj.get("error").and_then(|e| e.as_str()))
                .unwrap_or("Grok CLI returned an error.")
                .to_string();
            GrokCliEvent::Error(msg)
        }
        _ => GrokCliEvent::Ignore,
    }
}

/// Streams a writing request through the user's installed `grok` CLI.
pub async fn run_grok_cli<F>(
    creds: &Credentials,
    asked: &Asked,
    model: &str,
    mut on_text: F,
) -> Result<(), String>
where
    F: FnMut(String),
{
    let bin = creds
        .resolve_binary("grok")
        .ok_or_else(|| "Grok CLI was not found. Install it or switch provider in Settings.".to_string())?;

    let (system_prompt, user_prompt) = build_prompts(asked);
    let combined_prompt = if system_prompt.is_empty() {
        user_prompt
    } else {
        format!("{system_prompt}\n\n---\n\n{user_prompt}")
    };

    // Omit `--system-prompt-override` and `--json-schema`: Cursor-managed Grok CLI sessions
    // ignore system-prompt overrides and reject `--json-schema` outright. `build_prompts`
    // already embeds both the system instructions and the JSON schema inside `combined_prompt`.
    let mut cmd = Command::new(&bin);
    cmd.args([
        "--output-format",
        "stream-json",
        "--include-partial-messages",
        "--no-memory",
        "--no-plan",
        "--no-subagents",
        "--disable-web-search",
        "--tools",
        "",
    ]);

    let trimmed_model = model.trim();
    if !trimmed_model.is_empty() && !trimmed_model.eq_ignore_ascii_case("default") {
        cmd.args(["-m", trimmed_model]);
    }
    if let Some(effort) = asked.effort.as_deref() {
        cmd.args(["--reasoning-effort", effort]);
    }
    cmd.args(["-p", &combined_prompt]);

    let mut child = cmd
        .env("PATH", creds.effective_path())
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("Could not start Grok CLI: {e}"))?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "Grok CLI produced no output stream.".to_string())?;
    let stderr = child.stderr.take();

    let stderr_task = tokio::spawn(async move {
        let mut buf = String::new();
        if let Some(mut err) = stderr {
            use tokio::io::AsyncReadExt;
            let _ = err.read_to_string(&mut buf).await;
        }
        buf
    });

    let mut lines = BufReader::new(stdout).lines();
    let mut emitted_any = false;
    let mut fallback: Option<String> = None;
    let mut last_error: Option<String> = None;

    while let Ok(Some(line)) = lines.next_line().await {
        match parse_grok_line(&line) {
            GrokCliEvent::Delta(text) => {
                emitted_any = true;
                on_text(text);
            }
            GrokCliEvent::FallbackText(text) => {
                if !emitted_any {
                    fallback = Some(text);
                }
            }
            GrokCliEvent::Error(err) => {
                last_error = Some(err);
            }
            GrokCliEvent::Ignore => {}
        }
    }

    let status = child
        .wait()
        .await
        .map_err(|e| format!("Grok CLI wait failed: {e}"))?;
    let err_out = stderr_task.await.unwrap_or_default();

    if !emitted_any {
        if let Some(text) = fallback {
            emitted_any = true;
            on_text(text);
        }
    }

    if let Some(err) = last_error {
        return Err(first_clean_line(&err));
    }
    if !status.success() {
        let detail = strip_ansi(&first_clean_line(&err_out));
        if detail.is_empty() {
            return Err("Grok CLI failed. Check that you are signed in (`grok whoami`).".into());
        }
        return Err(format!("Grok CLI failed: {detail}"));
    }
    if !emitted_any {
        return Err("Grok CLI answered with no text.".into());
    }
    Ok(())
}

fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' {
            if chars.next() == Some('[') {
                for c in chars.by_ref() {
                    if c.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn first_clean_line(s: &str) -> String {
    let line = s
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with("Reading additional input"))
        .unwrap_or("");
    let mut chars = line.chars();
    let short: String = chars.by_ref().take(160).collect();
    if chars.next().is_some() {
        format!("{short}…")
    } else {
        short
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_claude_stream_json_lines() {
        assert_eq!(
            parse_claude_line(
                r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"hello"}}}"#
            ),
            ClaudeEvent::Delta("hello".into())
        );
        assert_eq!(
            parse_claude_line(
                r#"{"type":"assistant","message":{"content":[{"type":"text","text":"fallback text"}]}}"#
            ),
            ClaudeEvent::FallbackText("fallback text".into())
        );
        assert_eq!(
            parse_claude_line(r#"{"type":"result","is_error":true,"result":"Rate limited"}"#),
            ClaudeEvent::Error("Rate limited".into())
        );
        assert_eq!(
            parse_claude_line(r#"{"type":"system","subtype":"init"}"#),
            ClaudeEvent::Ignore
        );
    }

    #[test]
    fn parses_codex_jsonl_lines() {
        assert_eq!(
            parse_codex_line(
                r#"{"type":"item.completed","item":{"id":"item_1","type":"agent_message","text":"ok"}}"#
            ),
            CodexEvent::Text("ok".into())
        );
        // Benign config-warning item errors should be ignored.
        assert_eq!(
            parse_codex_line(
                r#"{"type":"item.completed","item":{"id":"item_0","type":"error","message":"deprecated flag"}}"#
            ),
            CodexEvent::Ignore
        );
        assert_eq!(
            parse_codex_line(r#"{"type":"turn.failed","error":{"message":"Auth expired"}}"#),
            CodexEvent::Error("Auth expired".into())
        );
    }

    #[test]
    fn parses_antigravity_models_and_stream_lines() {
        let models = parse_agy_models(
            "Fetching available models...\ngemini-4-neon-high\tGemini 4 Neon (High)\nclaude-sonnet-5-5-medium\tClaude Sonnet 5.5 (Medium)\n",
        );
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].id, "gemini-4-neon-high");
        assert_eq!(models[0].label, "Gemini 4 Neon (High)");

        assert_eq!(
            parse_agy_line(
                r#"{"event":"step_update","step_update":{"step_type":"agent_response","text_delta":"hello"}}"#
            ),
            AgyEvent::Delta("hello".into())
        );
        assert_eq!(
            parse_agy_line(r#"{"event":"result","result":{"status":"SUCCESS","response":"ok\n"}}"#),
            AgyEvent::FallbackText("ok\n".into())
        );
        assert_eq!(
            parse_agy_line(r#"{"event":"result","result":{"status":"ERROR","error":"Not logged in"}}"#),
            AgyEvent::Error("Not logged in".into())
        );
    }

    #[test]
    fn parses_gemini_cli_models_and_stream_lines() {
        let models = parse_gemini_models(
            "Available Gemini Models:\n\nauto (Auto)\n  Description: best\n\ngemini-2.5-pro (gemini-2.5-pro)\n",
        );
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].id, "auto");
        assert_eq!(models[1].id, "gemini-2.5-pro");

        assert_eq!(
            parse_gemini_line(r#"{"type":"message","role":"assistant","content":"hi ","delta":true}"#),
            GeminiCliEvent::Delta("hi ".into())
        );
        assert_eq!(
            parse_gemini_line(r#"{"type":"error","message":"Quota exceeded"}"#),
            GeminiCliEvent::Error("Quota exceeded".into())
        );
    }

    #[test]
    fn parses_grok_cli_models_and_stream_lines() {
        let models = parse_grok_models(
            "Default model: grok-4.7\n\nAvailable models:\n  - default\n  * grok-4.7 (default)\n  - grok-4.6\n",
        );
        assert_eq!(models.len(), 3);
        assert_eq!(models[0], ModelOption::new("default", "Account default"));
        assert_eq!(models[1], ModelOption::new("grok-4.7", "grok-4.7 (default)"));
        assert_eq!(models[2], ModelOption::new("grok-4.6", "grok-4.6"));

        assert_eq!(
            parse_grok_line(
                r#"{"type":"thinking","subtype":"delta","text":"secret","timestamp_ms":1}"#
            ),
            GrokCliEvent::Ignore
        );
        assert_eq!(
            parse_grok_line(
                r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"Hi"}]},"timestamp_ms":1796941225654}"#
            ),
            GrokCliEvent::Delta("Hi".into())
        );
        assert_eq!(
            parse_grok_line(
                r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"Hi there."}]}}"#
            ),
            GrokCliEvent::FallbackText("Hi there.".into())
        );
        assert_eq!(
            parse_grok_line(r#"{"type":"result","is_error":true,"result":"Unauthorized"}"#),
            GrokCliEvent::Error("Unauthorized".into())
        );
    }

    #[test]
    fn extracts_email_from_jwt_payload() {
        let header = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(r#"{"alg":"RS256"}"#);
        let payload = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .encode(r#"{"sub":"123","email":"writer@example.com"}"#);
        let token = format!("{header}.{payload}.sig");
        assert_eq!(jwt_email(&token).as_deref(), Some("writer@example.com"));
        assert_eq!(jwt_email("not-a-jwt"), None);
    }
}
