use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use url::Url;
use uuid::Uuid;

const OPENROUTER_AUTH_URL: &str = "https://openrouter.ai/auth";
const OPENROUTER_EXCHANGE_URL: &str = "https://openrouter.ai/api/v1/auth/keys";

#[derive(Debug, Clone)]
pub struct PkcePair {
    pub verifier: String,
    pub challenge: String,
}

/// Generates an RFC 7636 PKCE verifier and S256 challenge.
pub fn generate_pkce() -> PkcePair {
    let mut raw = Vec::with_capacity(32);
    raw.extend_from_slice(Uuid::new_v4().as_bytes());
    raw.extend_from_slice(Uuid::new_v4().as_bytes());
    let verifier = URL_SAFE_NO_PAD.encode(&raw);
    let challenge = s256_challenge(&verifier);
    PkcePair {
        verifier,
        challenge,
    }
}

pub fn s256_challenge(verifier: &str) -> String {
    let digest = Sha256::digest(verifier.as_bytes());
    URL_SAFE_NO_PAD.encode(digest)
}

pub fn build_openrouter_auth_url(callback_url: &str, challenge: &str) -> Result<String, String> {
    let mut url = Url::parse(OPENROUTER_AUTH_URL).map_err(|e| e.to_string())?;
    url.query_pairs_mut()
        .append_pair("callback_url", callback_url)
        .append_pair("code_challenge", challenge)
        .append_pair("code_challenge_method", "S256");
    Ok(url.to_string())
}

/// Extracts `?code=...` from an HTTP GET request line (`GET /callback?code=xyz HTTP/1.1`).
pub fn extract_code_from_request(request: &str) -> Option<String> {
    let first_line = request.lines().next()?;
    let target = first_line.split_whitespace().nth(1)?;
    let parsed = Url::parse(&format!("http://127.0.0.1{target}")).ok()?;
    if parsed.path() != "/callback" {
        return None;
    }
    parsed
        .query_pairs()
        .find(|(k, _)| k == "code")
        .map(|(_, v)| v.to_string())
        .filter(|v| !v.is_empty())
}

/// Runs the full OpenRouter desktop PKCE browser sign-in flow:
/// 1. Binds an ephemeral `127.0.0.1:0` loopback listener (closed immediately after callback).
/// 2. Calls `open_browser(auth_url)`.
/// 3. Waits up to 3 minutes for the redirect with `?code=...`.
/// 4. Exchanges the code + PKCE verifier for a scoped OpenRouter API key.
pub async fn connect_openrouter<F>(open_browser: F) -> Result<String, String>
where
    F: FnOnce(String) -> Result<(), String>,
{
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| format!("Could not start local sign-in callback: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| e.to_string())?
        .port();

    let pkce = generate_pkce();
    let callback_url = format!("http://127.0.0.1:{port}/callback");
    let auth_url = build_openrouter_auth_url(&callback_url, &pkce.challenge)?;

    open_browser(auth_url)?;

    let code = tokio::time::timeout(Duration::from_secs(180), wait_for_callback(listener))
        .await
        .map_err(|_| "Sign-in timed out after 3 minutes. Try again.".to_string())??;

    exchange_code(OPENROUTER_EXCHANGE_URL, &code, &pkce.verifier).await
}

async fn wait_for_callback(listener: TcpListener) -> Result<String, String> {
    loop {
        let (mut stream, _) = listener
            .accept()
            .await
            .map_err(|e| format!("Sign-in callback failed: {e}"))?;
        let mut buf = [0u8; 4096];
        let n = stream.read(&mut buf).await.unwrap_or(0);
        let req = String::from_utf8_lossy(&buf[..n]);

        if let Some(code) = extract_code_from_request(&req) {
            let html = concat!(
                "<!doctype html><html><head><meta charset='utf-8'><title>Proofwrite Connected</title>",
                "<style>body{margin:0;height:100vh;display:grid;place-items:center;background:#050a1c;color:#f5d1c0;",
                "font:400 16px/1.6 ui-monospace,Menlo,monospace;text-align:center}p{color:#857b82;font-size:13px}</style>",
                "</head><body><div><h2>Connected to Proofwrite</h2><p>You can close this tab and return to Proofwrite.</p></div></body></html>"
            );
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                html.len(),
                html
            );
            let _ = stream.write_all(resp.as_bytes()).await;
            let _ = stream.shutdown().await;
            return Ok(code);
        }

        // Ignore favicon or unrelated probes on the loopback port.
        let resp = "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
        let _ = stream.write_all(resp.as_bytes()).await;
        let _ = stream.shutdown().await;
    }
}

pub async fn exchange_code(
    exchange_url: &str,
    code: &str,
    verifier: &str,
) -> Result<String, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;

    let resp = client
        .post(exchange_url)
        .json(&serde_json::json!({
            "code": code,
            "code_verifier": verifier,
            "code_challenge_method": "S256"
        }))
        .send()
        .await
        .map_err(|e| format!("Could not reach OpenRouter to finish sign-in: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!(
            "OpenRouter rejected the sign-in exchange ({}).",
            resp.status().as_u16()
        ));
    }

    let body: Value = resp
        .json()
        .await
        .map_err(|_| "Unexpected response from OpenRouter sign-in.".to_string())?;
    body.get("key")
        .and_then(|k| k.as_str())
        .map(str::trim)
        .filter(|k| !k.is_empty())
        .map(String::from)
        .ok_or_else(|| "OpenRouter did not return an API key.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_valid_s256_challenge_and_parses_callback_code() {
        // RFC 7636 Appendix B test vector
        let challenge = s256_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk");
        assert_eq!(challenge, "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");

        let url = build_openrouter_auth_url("http://127.0.0.1:4242/callback", &challenge).unwrap();
        assert!(url.starts_with("https://openrouter.ai/auth?"));
        assert!(url.contains("code_challenge_method=S256"));

        assert_eq!(
            extract_code_from_request("GET /callback?code=abc123&foo=bar HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").as_deref(),
            Some("abc123")
        );
        assert!(extract_code_from_request("GET /favicon.ico HTTP/1.1\r\n").is_none());
    }

    #[tokio::test]
    async fn exchanges_code_for_key_against_mock_server() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 2048];
            let _ = sock.read(&mut buf).await;
            let body = r#"{"key":"sk-or-v1-test-key"}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = sock.write_all(resp.as_bytes()).await;
            let _ = sock.shutdown().await;
        });

        let key = exchange_code(
            &format!("http://127.0.0.1:{port}/api/v1/auth/keys"),
            "test-code",
            "test-verifier",
        )
        .await
        .unwrap();
        assert_eq!(key, "sk-or-v1-test-key");
    }
}
