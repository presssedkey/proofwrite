use crate::ai_wire::Asked;
use crate::credentials::Credentials;
use serde_json::Value;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

#[derive(Debug, Clone)]
pub struct CliProbe {
    pub installed: bool,
    pub ready: bool,
    pub status_text: String,
    pub detail: String,
}

impl CliProbe {
    fn missing(name: &str) -> Self {
        Self {
            installed: false,
            ready: false,
            status_text: "Not installed".into(),
            detail: format!("Install the {name} CLI to use your subscription here."),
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
        Duration::from_secs(5),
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
            status_text: "Check failed".into(),
            detail: "Found claude CLI, but could not check sign-in status.".into(),
        };
    };

    let text = String::from_utf8_lossy(&out.stdout);
    if let Ok(json) = serde_json::from_str::<Value>(&text) {
        if json.get("loggedIn").and_then(|v| v.as_bool()) == Some(true) {
            let email = json.get("email").and_then(|v| v.as_str()).unwrap_or("");
            let method = json
                .get("authMethod")
                .and_then(|v| v.as_str())
                .unwrap_or("Claude");
            let detail = if !email.is_empty() {
                format!("Signed in via {method} ({email})")
            } else {
                format!("Signed in via {method}")
            };
            return CliProbe {
                installed: true,
                ready: true,
                status_text: "Connected".into(),
                detail,
            };
        }
    }

    CliProbe {
        installed: true,
        ready: false,
        status_text: "Sign in needed".into(),
        detail: "Run `claude auth login` in Terminal to connect your subscription.".into(),
    }
}

/// Checks whether the `codex` CLI is installed and signed in.
pub async fn probe_codex(creds: &Credentials) -> CliProbe {
    let Some(bin) = creds.resolve_binary("codex") else {
        return CliProbe::missing("Codex");
    };
    let path_env = creds.effective_path();
    let output = tokio::time::timeout(
        Duration::from_secs(5),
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
            status_text: "Check failed".into(),
            detail: "Found codex CLI, but could not check sign-in status.".into(),
        };
    };

    let combined = format!(
        "{} {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let line = combined
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("")
        .to_string();

    if out.status.success() && combined.to_ascii_lowercase().contains("logged in") {
        return CliProbe {
            installed: true,
            ready: true,
            status_text: "Connected".into(),
            detail: if line.is_empty() {
                "Signed in via Codex CLI".into()
            } else {
                line
            },
        };
    }

    CliProbe {
        installed: true,
        ready: false,
        status_text: "Sign in needed".into(),
        detail: "Run `codex login` in Terminal to connect your ChatGPT subscription.".into(),
    }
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
            .prefix("writeon-schema-")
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
}
