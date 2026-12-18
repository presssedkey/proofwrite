use crate::ai_wire::{usable_models, AIWire, Asked, Heard, Part, WireFailed};
use crate::cli_runner::{
    probe_antigravity, probe_claude, probe_codex, probe_gemini, probe_grok, run_antigravity_cli,
    run_claude_cli, run_codex_cli, run_gemini_cli, run_grok_cli, CliProbe,
};
use crate::credentials::{Credentials, FoundKey, KeySource, KEY_NAMES};
use crate::local_runtime::{BuiltinStatusSnapshot, LocalRuntime};
use crate::providers::{annotate_models, ModelOption, ProviderId, ProviderStatus};
use crate::settings::AppSettings;
use futures_util::StreamExt;
use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, AUTHORIZATION, CONTENT_TYPE};
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};
use std::net::Ipv4Addr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::async_runtime::JoinHandle;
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

/// Full provider & settings snapshot shown in the Settings window.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsSnapshot {
    pub selected_provider: ProviderId,
    pub effective_provider: Option<ProviderId>,
    pub effective_label: String,
    pub effective_model: String,
    pub effective_ready: bool,
    pub providers: Vec<ProviderStatus>,
    pub custom_address: String,
    pub custom_format: String,
    pub custom_address_placeholder: String,
    pub custom_automatic_format_title: String,
    pub sound: bool,
    pub omarchy_available: bool,
    pub omarchy_theme: bool,
    pub shortcut_hint: String,
    pub builtin: BuiltinStatusSnapshot,
}

#[derive(Debug, Clone)]
struct LocalProbe {
    running: bool,
    models: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ProbeCache {
    claude: CliProbe,
    codex: CliProbe,
    agy: CliProbe,
    gemini: CliProbe,
    grok: CliProbe,
    ollama: LocalProbe,
    lmstudio: LocalProbe,
}

struct Access {
    provider: ProviderId,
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
    NoProvider,
    NoKey(ProviderId),
    NoModel(ProviderId),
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

/// Async AI client unifying CLI subscriptions (`claude`, `codex`), OpenRouter OAuth/API,
/// Anthropic/OpenAI presets, auto-detected Ollama/LM Studio, and custom gateways.
pub struct AIClient {
    credentials: Arc<Credentials>,
    settings: Arc<AppSettings>,
    local_runtime: Arc<LocalRuntime>,
    http: reqwest::Client,
    local_probe_http: reqwest::Client,
    ways: Ways,
    running: Mutex<HashMap<String, JoinHandle<()>>>,
    probe_cache: Mutex<Option<ProbeCache>>,
    probe_refresh_lock: tokio::sync::Mutex<()>,
}

impl AIClient {
    pub fn new(credentials: Arc<Credentials>, settings: Arc<AppSettings>) -> Self {
        Self::with_local_runtime(
            credentials,
            settings,
            Arc::new(LocalRuntime::default_runtime()),
            Duration::from_secs(DEFAULT_IDLE_SECS),
        )
    }

    pub fn with_idle_timeout(
        credentials: Arc<Credentials>,
        settings: Arc<AppSettings>,
        idle: Duration,
    ) -> Self {
        Self::with_local_runtime(
            credentials,
            settings,
            Arc::new(LocalRuntime::default_runtime()),
            idle,
        )
    }

    pub fn with_local_runtime(
        credentials: Arc<Credentials>,
        settings: Arc<AppSettings>,
        local_runtime: Arc<LocalRuntime>,
        idle: Duration,
    ) -> Self {
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .read_timeout(idle)
            .connect_timeout(Duration::from_secs(15))
            .build()
            .expect("failed to construct reqwest client");
        let local_probe_http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_millis(800))
            .build()
            .expect("failed to construct local probe client");
        Self {
            credentials,
            settings,
            local_runtime,
            http,
            local_probe_http,
            ways: Ways::default(),
            running: Mutex::new(HashMap::new()),
            probe_cache: Mutex::new(None),
            probe_refresh_lock: tokio::sync::Mutex::new(()),
        }
    }

    /// Starts a streaming AI request owned by `owner` (window label) and sends deltas through `emit`.
    pub fn start<F>(self: &Arc<Self>, owner: String, id: String, asked: Asked, emit: F)
    where
        F: Fn(AiStreamEvent) + Send + Sync + 'static,
    {
        let key = format!("{owner}/{id}");
        let client = Arc::clone(self);
        let emit = Arc::new(emit);

        let task_key = key.clone();
        let task_id = id.clone();
        let handle = tauri::async_runtime::spawn(async move {
            let emit_delta = Arc::clone(&emit);
            let delta_id = task_id.clone();
            let result = client
                .dispatch_ask(asked, move |text| {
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

    /// Returns a concise human-readable name for the active provider/model.
    pub async fn current_model(&self) -> String {
        let Some(provider) = self.resolve_effective_provider().await else {
            return "AI".into();
        };
        let model = self.effective_model_for(provider).await;
        match provider {
            ProviderId::ClaudeCli => format!("Claude ({model})"),
            ProviderId::CodexCli => {
                if model == "default" || model.is_empty() {
                    "Codex".into()
                } else {
                    format!("Codex ({model})")
                }
            }
            ProviderId::AntigravityCli => format!("Antigravity ({model})"),
            ProviderId::GeminiCli => {
                if model == "auto" || model.is_empty() {
                    "Gemini CLI".into()
                } else {
                    format!("Gemini ({model})")
                }
            }
            ProviderId::GrokCli => {
                if model == "default" || model.is_empty() {
                    "Grok CLI".into()
                } else {
                    format!("Grok ({model})")
                }
            }
            ProviderId::Builtin => {
                if let Some(spec) = self.local_runtime.spec(&model) {
                    format!("Built-in ({})", spec.name)
                } else {
                    "Built-in".into()
                }
            }
            _ => {
                if model.is_empty() {
                    provider.display_name().into()
                } else {
                    model
                }
            }
        }
    }

    /// Lists available models for the given (or currently selected) provider.
    pub async fn list_models_for(&self, provider: ProviderId) -> Vec<ModelOption> {
        let target = if provider == ProviderId::Auto {
            match self.resolve_effective_provider().await {
                Some(p) => p,
                None => return Vec::new(),
            }
        } else {
            provider
        };

        let options = match target {
            ProviderId::ClaudeCli | ProviderId::CodexCli => target.curated_models(),
            ProviderId::AntigravityCli => {
                let probe = probe_antigravity(&self.credentials).await;
                if probe.models.is_empty() {
                    target.curated_models()
                } else {
                    probe.models
                }
            }
            ProviderId::GeminiCli => {
                let probe = probe_gemini(&self.credentials).await;
                if probe.models.is_empty() {
                    target.curated_models()
                } else {
                    probe.models
                }
            }
            ProviderId::GrokCli => {
                let probe = probe_grok(&self.credentials).await;
                if probe.models.is_empty() {
                    target.curated_models()
                } else {
                    probe.models
                }
            }
            ProviderId::Builtin => self
                .local_runtime
                .status_snapshot()
                .tiers
                .into_iter()
                .filter(|t| t.installed)
                .map(|t| ModelOption {
                    id: t.id,
                    label: format!("{} · {}", t.name, t.model_name),
                    recommended: t.recommended,
                })
                .collect(),
            ProviderId::Ollama => self
                .probe_ollama()
                .await
                .models
                .into_iter()
                .map(|m| ModelOption::new(m.clone(), m))
                .collect(),
            ProviderId::Lmstudio => self
                .probe_lmstudio()
                .await
                .models
                .into_iter()
                .map(|m| ModelOption::new(m.clone(), m))
                .collect(),
            _ => {
                let mut options = target.curated_models();
                let mut seen: HashSet<String> = options.iter().map(|m| m.id.clone()).collect();
                if let Ok(access) = self.resolve_http_access(target).await {
                    let url = access.wire.models_url(&access.endpoint);
                    let headers = build_headers(
                        access.provider,
                        access.wire,
                        access.key.as_ref().map(|k| k.value.as_str()),
                        false,
                    );
                    if let Ok(resp) = self
                        .http
                        .get(url)
                        .headers(headers)
                        .timeout(Duration::from_secs(12))
                        .send()
                        .await
                    {
                        if resp.status().as_u16() == 200 {
                            if let Ok(bytes) = resp.bytes().await {
                                for id in usable_models(&bytes, access.wire) {
                                    if seen.insert(id.clone()) {
                                        options.push(ModelOption::new(id.clone(), id));
                                    }
                                }
                            }
                        }
                    }
                }
                options
            }
        };
        annotate_models(target, options)
    }

    /// Legacy flat list wrapper.
    pub async fn list_models(&self) -> Vec<String> {
        self.list_models_for(self.settings.ai_provider())
            .await
            .into_iter()
            .map(|m| m.id)
            .collect()
    }

    /// Sends a short test prompt and reports a one-line status message.
    pub async fn test_connection(&self) -> String {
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
            .dispatch_ask(asked, move |text| {
                said_cb.lock().unwrap().push_str(&text);
            })
            .await
        {
            Ok(summary) => {
                let reply = said.lock().unwrap().trim().to_string();
                if reply.is_empty() {
                    return format!(
                        "The service answered, but said nothing. Check the model in Settings ({SETTINGS_SHORTCUT})."
                    );
                }
                let took = began.elapsed().as_secs_f64();
                format!("Connected: {summary} answered in {took:.1} s.")
            }
            Err(err) => format_reason(&err),
        }
    }

    /// Runs all CLI and local server probes in parallel and stores the results in memory.
    pub async fn refresh_probes(&self) -> ProbeCache {
        let _guard = self.probe_refresh_lock.lock().await;
        let (claude, codex, agy, gemini, grok, ollama, lmstudio) = tokio::join!(
            probe_claude(&self.credentials),
            probe_codex(&self.credentials),
            probe_antigravity(&self.credentials),
            probe_gemini(&self.credentials),
            probe_grok(&self.credentials),
            self.probe_ollama(),
            self.probe_lmstudio()
        );
        let cache = ProbeCache {
            claude,
            codex,
            agy,
            gemini,
            grok,
            ollama,
            lmstudio,
        };
        *self.probe_cache.lock().unwrap() = Some(cache.clone());
        cache
    }

    async fn cached_or_fresh_probes(&self) -> ProbeCache {
        if let Some(cached) = self.probe_cache.lock().unwrap().clone() {
            return cached;
        }
        let _guard = self.probe_refresh_lock.lock().await;
        if let Some(cached) = self.probe_cache.lock().unwrap().clone() {
            return cached;
        }
        let (claude, codex, agy, gemini, grok, ollama, lmstudio) = tokio::join!(
            probe_claude(&self.credentials),
            probe_codex(&self.credentials),
            probe_antigravity(&self.credentials),
            probe_gemini(&self.credentials),
            probe_grok(&self.credentials),
            self.probe_ollama(),
            self.probe_lmstudio()
        );
        let cache = ProbeCache {
            claude,
            codex,
            agy,
            gemini,
            grok,
            ollama,
            lmstudio,
        };
        *self.probe_cache.lock().unwrap() = Some(cache.clone());
        cache
    }

    /// Builds the Settings window snapshot using preloaded/cached probes (instant when warm).
    pub async fn settings_snapshot(&self) -> SettingsSnapshot {
        let probes = self.cached_or_fresh_probes().await;
        self.build_settings_snapshot(probes).await
    }

    /// Re-probes all CLIs and local servers fresh and returns the updated Settings snapshot.
    pub async fn settings_snapshot_fresh(&self) -> SettingsSnapshot {
        let probes = self.refresh_probes().await;
        self.build_settings_snapshot(probes).await
    }

    async fn build_settings_snapshot(&self, probes: ProbeCache) -> SettingsSnapshot {
        let selected = self.settings.ai_provider();
        let sound = self.settings.sound_enabled();
        let custom_address = self.settings.ai_address().unwrap_or_default();
        let custom_format = self.settings.ai_format().unwrap_or_default();

        let ProbeCache {
            claude: claude_probe,
            codex: codex_probe,
            agy: agy_probe,
            gemini: gemini_cli_probe,
            grok: grok_cli_probe,
            ollama: ollama_probe,
            lmstudio: lmstudio_probe,
        } = probes;

        let creds = Arc::clone(&self.credentials);
        let chosen_custom_addr = self.settings.ai_address();
        let (
            env_custom_addr,
            env_custom_model,
            auto_wire,
            openrouter_key,
            anthropic_key,
            openai_key,
            gemini_key,
            grok_key,
            deepseek_key,
            moonshot_key,
            zai_key,
            custom_key,
            custom_kept,
        ) = tokio::task::spawn_blocking(move || {
            let env_addr = creds.address().unwrap_or_else(|| DEFAULT_ADDRESS.into());
            let env_model = creds.model().unwrap_or_else(|| DEFAULT_MODEL.into());
            let eff_addr = chosen_custom_addr.as_deref().unwrap_or(&env_addr);
            let wire = resolve_wire(eff_addr, None, &creds);
            let or_key = creds.key_for_provider(ProviderId::Openrouter, false);
            let ant_key = creds.key_for_provider(ProviderId::Anthropic, false);
            let oai_key = creds.key_for_provider(ProviderId::Openai, false);
            let gem_key = creds.key_for_provider(ProviderId::Gemini, false);
            let xai_key = creds.key_for_provider(ProviderId::Grok, false);
            let ds_key = creds.key_for_provider(ProviderId::Deepseek, false);
            let ms_key = creds.key_for_provider(ProviderId::Moonshot, false);
            let z_key = creds.key_for_provider(ProviderId::Zai, false);
            let (c_key, c_kept) = AIWire::web(eff_addr)
                .map(|url| {
                    let luna = is_lunaroute(&url, creds.lunaroute_address().as_deref());
                    let k = creds.key(luna);
                    let kept = k.is_none() && !luna && creds.key(true).is_some();
                    (k, kept)
                })
                .unwrap_or((None, false));
            (
                env_addr, env_model, wire, or_key, ant_key, oai_key, gem_key, xai_key, ds_key,
                ms_key, z_key, c_key, c_kept,
            )
        })
        .await
        .unwrap_or_else(|_| {
            (
                DEFAULT_ADDRESS.into(),
                DEFAULT_MODEL.into(),
                AIWire::OpenAI,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                false,
            )
        });

        let builtin_snapshot = self.local_runtime.status_snapshot();
        let providers = vec![
            // 1. CLI Subscription providers
            self.cli_provider_status(ProviderId::ClaudeCli, claude_probe),
            self.cli_provider_status(ProviderId::CodexCli, codex_probe),
            self.cli_provider_status(ProviderId::AntigravityCli, agy_probe),
            self.cli_provider_status(ProviderId::GeminiCli, gemini_cli_probe),
            self.cli_provider_status(ProviderId::GrokCli, grok_cli_probe),
            // 2. 1-click browser sign-in
            self.keyed_provider_status(
                ProviderId::Openrouter,
                "browser",
                openrouter_key,
                false,
                true,
                None,
            ),
            // 3. Direct API keys
            self.keyed_provider_status(
                ProviderId::Anthropic,
                "api",
                anthropic_key,
                false,
                false,
                None,
            ),
            self.keyed_provider_status(
                ProviderId::Openai,
                "api",
                openai_key,
                false,
                false,
                None,
            ),
            self.keyed_provider_status(
                ProviderId::Gemini,
                "api",
                gemini_key,
                false,
                false,
                None,
            ),
            self.keyed_provider_status(
                ProviderId::Grok,
                "api",
                grok_key,
                false,
                false,
                None,
            ),
            self.keyed_provider_status(
                ProviderId::Deepseek,
                "api",
                deepseek_key,
                false,
                false,
                None,
            ),
            self.keyed_provider_status(
                ProviderId::Moonshot,
                "api",
                moonshot_key,
                false,
                false,
                None,
            ),
            self.keyed_provider_status(
                ProviderId::Zai,
                "api",
                zai_key,
                false,
                false,
                None,
            ),
            self.keyed_provider_status(
                ProviderId::Custom,
                "api",
                custom_key,
                custom_kept,
                false,
                Some(env_custom_model),
            ),
            // 4. Local models
            self.builtin_provider_status(&builtin_snapshot),
            self.local_provider_status(ProviderId::Ollama, ollama_probe),
            self.local_provider_status(ProviderId::Lmstudio, lmstudio_probe),
        ];

        let effective = if selected == ProviderId::Auto {
            pick_auto_provider(&providers)
        } else {
            Some(selected)
        };

        let (effective_label, effective_model, effective_ready) = match effective {
            Some(id) => {
                if let Some(p) = providers.iter().find(|p| p.id == id) {
                    (p.name.clone(), p.selected_model.clone(), p.ready)
                } else {
                    (id.display_name().into(), String::new(), false)
                }
            }
            None => ("Not connected".into(), String::new(), false),
        };

        SettingsSnapshot {
            selected_provider: selected,
            effective_provider: effective,
            effective_label,
            effective_model,
            effective_ready,
            providers,
            custom_address,
            custom_format,
            custom_address_placeholder: env_custom_addr,
            custom_automatic_format_title: format!("Automatic: {}", auto_wire.title()),
            sound,
            omarchy_available: crate::omarchy::is_available(),
            omarchy_theme: self.settings.omarchy_theme_enabled(),
            shortcut_hint: SETTINGS_SHORTCUT.to_string(),
            builtin: builtin_snapshot,
        }
    }

    fn cli_provider_status(&self, id: ProviderId, probe: CliProbe) -> ProviderStatus {
        let models = annotate_models(
            id,
            if probe.models.is_empty() {
                id.curated_models()
            } else {
                probe.models
            },
        );
        let selected_model = self
            .settings
            .ai_model_for(id)
            .unwrap_or_else(|| default_cli_model(id, &models));
        ProviderStatus {
            id,
            name: id.display_name().into(),
            subtitle: id.subtitle().into(),
            group: "subscription".into(),
            ready: probe.ready,
            installed: probe.installed,
            status_text: probe.status_text,
            detail: probe.detail,
            has_saved_key: false,
            supports_oauth: false,
            key_help_url: None,
            models,
            selected_model,
        }
    }

    fn keyed_provider_status(
        &self,
        id: ProviderId,
        group: &str,
        key: Option<FoundKey>,
        lunaroute_kept: bool,
        supports_oauth: bool,
        custom_env_model: Option<String>,
    ) -> ProviderStatus {
        let has_saved_key = key
            .as_ref()
            .is_some_and(|k| matches!(k.source, KeySource::Settings | KeySource::SettingsFallback));
        let custom_addr = if id == ProviderId::Custom {
            self.settings.ai_address()
        } else {
            None
        };
        let custom_addr_local = custom_addr
            .as_deref()
            .and_then(AIWire::web)
            .is_some_and(|u| is_nearby(&u));

        let ready = key.is_some() || custom_addr_local;
        let status_text = if key.is_some() {
            if supports_oauth {
                "connected".into()
            } else {
                "ready".into()
            }
        } else if custom_addr_local {
            "local".into()
        } else {
            String::new()
        };

        let key_detail = |source: KeySource| -> String {
            match source {
                KeySource::Settings => "Saved in your keyring.".into(),
                KeySource::SettingsFallback => "Saved locally (no OS keyring daemon available).".into(),
                KeySource::Environment => "Using key from your environment.".into(),
                KeySource::LoginShell => "Using key from your login shell.".into(),
            }
        };

        let detail = if let Some(found) = &key {
            if id == ProviderId::Custom {
                if let Some(addr) = custom_addr.as_deref().filter(|a| !a.is_empty()) {
                    let host = AIWire::web(addr)
                        .map(|u| AIWire::host(&u))
                        .unwrap_or_else(|| addr.to_string());
                    format!("{host} · {}", key_detail(found.source).to_ascii_lowercase())
                } else {
                    key_detail(found.source)
                }
            } else {
                key_detail(found.source)
            }
        } else if lunaroute_kept {
            format!(
                "The key in {} belongs to LunaRoute and won't be sent here. Paste a key below or set {}.",
                KEY_NAMES[1], KEY_NAMES[0]
            )
        } else if custom_addr_local {
            if let Some(addr) = custom_addr.as_deref() {
                format!("{addr} — no key needed.")
            } else {
                "Local address — no key needed.".into()
            }
        } else if supports_oauth {
            "One click in your browser — no keys to copy.".into()
        } else if id == ProviderId::Custom {
            "Any OpenAI- or Anthropic-compatible address.".into()
        } else {
            "Saved in your keyring, never sent anywhere else.".into()
        };

        let selected_model = self
            .settings
            .ai_model_for(id)
            .or(custom_env_model)
            .unwrap_or_else(|| id.default_model().to_string());

        ProviderStatus {
            id,
            name: id.display_name().into(),
            subtitle: id.subtitle().into(),
            group: group.into(),
            ready,
            installed: true,
            status_text,
            detail,
            has_saved_key,
            supports_oauth,
            key_help_url: id.key_help_url().map(String::from),
            models: id.curated_models(),
            selected_model,
        }
    }

    fn builtin_provider_status(&self, snap: &BuiltinStatusSnapshot) -> ProviderStatus {
        let installed_tiers: Vec<ModelOption> = snap
            .tiers
            .iter()
            .filter(|t| t.installed)
            .map(|t| ModelOption {
                id: t.id.clone(),
                label: format!("{} · {}", t.name, t.model_name),
                recommended: t.recommended,
            })
            .collect();

        let ready = snap.runtime_available && !installed_tiers.is_empty();
        let saved = self.settings.ai_model_for(ProviderId::Builtin);
        let selected_model = saved
            .filter(|m| installed_tiers.iter().any(|opt| opt.id == *m))
            .or_else(|| {
                if installed_tiers.iter().any(|opt| opt.id == snap.recommended_tier_id) {
                    Some(snap.recommended_tier_id.clone())
                } else {
                    installed_tiers.first().map(|opt| opt.id.clone())
                }
            })
            .unwrap_or_else(|| snap.recommended_tier_id.clone());

        let (status_text, detail) = if ready {
            (
                "offline".into(),
                format!(
                    "Runs privately on {} — stops automatically when idle.",
                    snap.machine_noun
                ),
            )
        } else if !snap.runtime_available {
            (
                "not bundled".into(),
                "Offline engine is missing in this dev build. Run scripts/build-llama-server.sh or install llama.cpp."
                    .into(),
            )
        } else {
            (
                String::new(),
                format!(
                    "Runs privately on {} — no account or API key.",
                    snap.machine_noun
                ),
            )
        };

        ProviderStatus {
            id: ProviderId::Builtin,
            name: ProviderId::Builtin.display_name().into(),
            subtitle: ProviderId::Builtin.subtitle().into(),
            group: "local".into(),
            ready,
            installed: snap.runtime_available,
            status_text,
            detail,
            has_saved_key: false,
            supports_oauth: false,
            key_help_url: None,
            models: installed_tiers,
            selected_model,
        }
    }

    fn local_provider_status(&self, id: ProviderId, probe: LocalProbe) -> ProviderStatus {
        let models: Vec<ModelOption> = annotate_models(
            id,
            probe
                .models
                .iter()
                .map(|m| ModelOption::new(m.clone(), m.clone()))
                .collect(),
        );
        let selected_model = self
            .settings
            .ai_model_for(id)
            .filter(|m| !m.is_empty())
            .or_else(|| models.first().map(|m| m.id.clone()))
            .unwrap_or_default();

        let ready = probe.running && !probe.models.is_empty();
        let (status_text, detail) = if ready {
            let count = probe.models.len();
            (
                format!("{count} model{}", if count == 1 { "" } else { "s" }),
                "Running locally — private and offline.".into(),
            )
        } else if probe.running {
            let detail = match id {
                ProviderId::Ollama => {
                    "Running locally, but no models are installed yet.".into()
                }
                ProviderId::Lmstudio => {
                    "Running locally, but no models are loaded yet.".into()
                }
                _ => "Running locally, but no models are loaded yet.".into(),
            };
            ("no models".into(), detail)
        } else {
            (
                "offline".into(),
                format!("Start {} on this machine, then check again.", id.display_name()),
            )
        };

        let help_url = match (id, probe.running) {
            (ProviderId::Ollama, true) => Some("https://ollama.com/library".into()),
            (ProviderId::Ollama, false) => Some("https://ollama.com/download".into()),
            (ProviderId::Lmstudio, true) => Some("https://lmstudio.ai/models".into()),
            (ProviderId::Lmstudio, false) => Some("https://lmstudio.ai".into()),
            _ => None,
        };

        ProviderStatus {
            id,
            name: id.display_name().into(),
            subtitle: id.subtitle().into(),
            group: "local".into(),
            ready,
            installed: probe.running,
            status_text,
            detail,
            has_saved_key: false,
            supports_oauth: false,
            key_help_url: help_url,
            models,
            selected_model,
        }
    }

    async fn probe_ollama(&self) -> LocalProbe {
        let Ok(resp) = self
            .local_probe_http
            .get("http://127.0.0.1:11434/api/tags")
            .send()
            .await
        else {
            return LocalProbe {
                running: false,
                models: Vec::new(),
            };
        };
        if !resp.status().is_success() {
            return LocalProbe {
                running: false,
                models: Vec::new(),
            };
        }
        let models = resp
            .json::<Value>()
            .await
            .ok()
            .and_then(|v| {
                v.get("models")
                    .and_then(|m| m.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|item| item.get("name").and_then(|n| n.as_str()).map(String::from))
                            .collect::<Vec<_>>()
                    })
            })
            .unwrap_or_default();
        LocalProbe {
            running: true,
            models,
        }
    }

    async fn probe_lmstudio(&self) -> LocalProbe {
        let Ok(resp) = self
            .local_probe_http
            .get("http://127.0.0.1:1234/v1/models")
            .send()
            .await
        else {
            return LocalProbe {
                running: false,
                models: Vec::new(),
            };
        };
        if !resp.status().is_success() {
            return LocalProbe {
                running: false,
                models: Vec::new(),
            };
        }
        let models = resp
            .bytes()
            .await
            .ok()
            .map(|b| usable_models(&b, AIWire::OpenAI))
            .unwrap_or_default();
        LocalProbe {
            running: true,
            models,
        }
    }

    async fn resolve_effective_provider(&self) -> Option<ProviderId> {
        let selected = self.settings.ai_provider();
        if selected != ProviderId::Auto {
            return Some(selected);
        }

        // Fast priority probe for Auto mode.
        if probe_claude(&self.credentials).await.ready {
            return Some(ProviderId::ClaudeCli);
        }
        if probe_codex(&self.credentials).await.ready {
            return Some(ProviderId::CodexCli);
        }
        if probe_antigravity(&self.credentials).await.ready {
            return Some(ProviderId::AntigravityCli);
        }
        if probe_gemini(&self.credentials).await.ready {
            return Some(ProviderId::GeminiCli);
        }
        if probe_grok(&self.credentials).await.ready {
            return Some(ProviderId::GrokCli);
        }

        let creds = Arc::clone(&self.credentials);
        let has_custom_addr = self.settings.ai_address().is_some();
        let keyed = tokio::task::spawn_blocking(move || {
            if creds.key_for_provider(ProviderId::Openrouter, false).is_some() {
                return Some(ProviderId::Openrouter);
            }
            if creds.key_for_provider(ProviderId::Anthropic, false).is_some() {
                return Some(ProviderId::Anthropic);
            }
            if creds.key_for_provider(ProviderId::Openai, false).is_some() {
                return Some(ProviderId::Openai);
            }
            if creds.key_for_provider(ProviderId::Gemini, false).is_some() {
                return Some(ProviderId::Gemini);
            }
            if creds.key_for_provider(ProviderId::Grok, false).is_some() {
                return Some(ProviderId::Grok);
            }
            if creds.key_for_provider(ProviderId::Deepseek, false).is_some() {
                return Some(ProviderId::Deepseek);
            }
            if creds.key_for_provider(ProviderId::Moonshot, false).is_some() {
                return Some(ProviderId::Moonshot);
            }
            if creds.key_for_provider(ProviderId::Zai, false).is_some() {
                return Some(ProviderId::Zai);
            }
            if has_custom_addr
                || creds.address().is_some()
                || creds.key(true).is_some()
                || creds.key(false).is_some()
            {
                return Some(ProviderId::Custom);
            }
            None
        })
        .await
        .ok()
        .flatten();

        if keyed.is_some() {
            return keyed;
        }

        let (ollama, lmstudio) = tokio::join!(self.probe_ollama(), self.probe_lmstudio());
        if ollama.running && !ollama.models.is_empty() {
            return Some(ProviderId::Ollama);
        }
        if lmstudio.running && !lmstudio.models.is_empty() {
            return Some(ProviderId::Lmstudio);
        }
        if self.local_runtime.is_ready() {
            return Some(ProviderId::Builtin);
        }

        None
    }

    async fn effective_model_for(&self, provider: ProviderId) -> String {
        if provider == ProviderId::Builtin {
            if let Some(m) = self.settings.ai_model_for(ProviderId::Builtin) {
                if self.local_runtime.is_model_installed(&m) {
                    return m;
                }
            }
            return self
                .local_runtime
                .first_installed_tier_id()
                .unwrap_or_default();
        }
        if let Some(m) = self.settings.ai_model_for(provider) {
            return m;
        }
        match provider {
            ProviderId::Ollama => self
                .probe_ollama()
                .await
                .models
                .into_iter()
                .next()
                .unwrap_or_default(),
            ProviderId::Lmstudio => self
                .probe_lmstudio()
                .await
                .models
                .into_iter()
                .next()
                .unwrap_or_default(),
            ProviderId::GrokCli => {
                let probed = self.cached_or_fresh_probes().await.grok.models;
                let models = if probed.is_empty() {
                    provider.curated_models()
                } else {
                    annotate_models(provider, probed)
                };
                default_cli_model(provider, &models)
            }
            ProviderId::Custom => {
                let creds = Arc::clone(&self.credentials);
                tokio::task::spawn_blocking(move || {
                    creds.model().unwrap_or_else(|| DEFAULT_MODEL.to_string())
                })
                .await
                .unwrap_or_else(|_| DEFAULT_MODEL.to_string())
            }
            _ => provider.default_model().to_string(),
        }
    }

    async fn dispatch_ask<F>(&self, asked: Asked, on_text: F) -> Result<String, Failure>
    where
        F: Fn(String) + Send + Sync,
    {
        let provider = self
            .resolve_effective_provider()
            .await
            .ok_or(Failure::NoProvider)?;

        match provider {
            ProviderId::ClaudeCli => {
                let model = self.effective_model_for(ProviderId::ClaudeCli).await;
                run_claude_cli(&self.credentials, &asked, &model, on_text)
                    .await
                    .map_err(Failure::Failed)?;
                Ok(format!("Claude ({model}) via Claude CLI"))
            }
            ProviderId::CodexCli => {
                let model = self.effective_model_for(ProviderId::CodexCli).await;
                run_codex_cli(&self.credentials, &asked, &model, on_text)
                    .await
                    .map_err(Failure::Failed)?;
                if model.is_empty() || model == "default" {
                    Ok("Codex via ChatGPT subscription".into())
                } else {
                    Ok(format!("Codex ({model}) via ChatGPT subscription"))
                }
            }
            ProviderId::AntigravityCli => {
                let model = self.effective_model_for(ProviderId::AntigravityCli).await;
                run_antigravity_cli(&self.credentials, &asked, &model, on_text)
                    .await
                    .map_err(Failure::Failed)?;
                Ok(format!("Antigravity ({model}) via agy CLI"))
            }
            ProviderId::GeminiCli => {
                let model = self.effective_model_for(ProviderId::GeminiCli).await;
                run_gemini_cli(&self.credentials, &asked, &model, on_text)
                    .await
                    .map_err(Failure::Failed)?;
                if model.is_empty() || model == "auto" {
                    Ok("Gemini CLI".into())
                } else {
                    Ok(format!("Gemini ({model}) via Gemini CLI"))
                }
            }
            ProviderId::GrokCli => {
                let model = self.effective_model_for(ProviderId::GrokCli).await;
                run_grok_cli(&self.credentials, &asked, &model, on_text)
                    .await
                    .map_err(Failure::Failed)?;
                if model.is_empty() || model == "default" {
                    Ok("Grok CLI".into())
                } else {
                    Ok(format!("Grok ({model}) via Grok CLI"))
                }
            }
            ProviderId::Builtin => {
                let model = self.effective_model_for(ProviderId::Builtin).await;
                if model.is_empty() {
                    return Err(Failure::NoModel(ProviderId::Builtin));
                }
                let base_url = self
                    .local_runtime
                    .ensure_running(&model)
                    .await
                    .map_err(Failure::Failed)?;
                let endpoint = AIWire::OpenAI
                    .endpoint(&base_url)
                    .ok_or(Failure::NotAnAddress)?;
                let access = Access {
                    provider: ProviderId::Builtin,
                    key: None,
                    wire: AIWire::OpenAI,
                    endpoint,
                    model: model.clone(),
                    luna_routes: false,
                };
                // The built-in sidecar disables reasoning via --reasoning-budget 0; strip
                // reasoning_effort from the JSON body so llama-server stays fast and clean.
                let mut local_asked = asked;
                local_asked.effort = None;
                self.ask_http_with_access(access, local_asked, on_text)
                    .await?;
                self.local_runtime.mark_used();
                Ok(format!(
                    "{} (offline)",
                    self.local_runtime.display_label_for(&model)
                ))
            }
            _ => {
                let access = self.ask_http(provider, asked, on_text).await?;
                let key_desc = access
                    .key
                    .as_ref()
                    .map(|k| format!("with the key {}", describe_source(k.source)))
                    .unwrap_or_else(|| "with no key".to_string());
                Ok(format!("{}, {key_desc}", access.model))
            }
        }
    }

    async fn resolve_http_access(&self, provider: ProviderId) -> Result<Access, Failure> {
        let model = self.effective_model_for(provider).await;
        if model.is_empty() && provider.is_local() {
            return Err(Failure::NoModel(provider));
        }

        let creds = Arc::clone(&self.credentials);
        let custom_addr = self.settings.ai_address();
        let custom_fmt = AIWire::from_name(self.settings.ai_format().as_deref());

        tokio::task::spawn_blocking(move || {
            let (address, wire) = match provider {
                ProviderId::Openrouter => (
                    provider.default_base_url().unwrap().to_string(),
                    AIWire::OpenAI,
                ),
                ProviderId::Anthropic => (
                    provider.default_base_url().unwrap().to_string(),
                    AIWire::Anthropic,
                ),
                ProviderId::Openai => (
                    provider.default_base_url().unwrap().to_string(),
                    AIWire::OpenAI,
                ),
                ProviderId::Gemini => (
                    provider.default_base_url().unwrap().to_string(),
                    AIWire::OpenAI,
                ),
                ProviderId::Grok
                | ProviderId::Deepseek
                | ProviderId::Moonshot
                | ProviderId::Zai => (
                    provider.default_base_url().unwrap().to_string(),
                    AIWire::OpenAI,
                ),
                ProviderId::Ollama | ProviderId::Lmstudio => (
                    provider.default_base_url().unwrap().to_string(),
                    AIWire::OpenAI,
                ),
                ProviderId::Builtin => unreachable!(),
                ProviderId::Custom | ProviderId::Auto => {
                    let addr = custom_addr
                        .or_else(|| creds.address())
                        .unwrap_or_else(|| DEFAULT_ADDRESS.to_string());
                    let w = resolve_wire(&addr, custom_fmt, &creds);
                    (addr, w)
                }
                ProviderId::ClaudeCli
                | ProviderId::CodexCli
                | ProviderId::AntigravityCli
                | ProviderId::GeminiCli
                | ProviderId::GrokCli => unreachable!(),
            };

            let endpoint = wire.endpoint(&address).ok_or(Failure::NotAnAddress)?;
            if endpoint.scheme().eq_ignore_ascii_case("http") && !is_nearby(&endpoint) {
                return Err(Failure::InTheClear);
            }
            let luna_routes = provider == ProviderId::Custom
                && is_lunaroute(&endpoint, creds.lunaroute_address().as_deref());
            let key = creds.key_for_provider(provider, luna_routes);

            let requires_key = matches!(
                provider,
                ProviderId::Openrouter
                    | ProviderId::Anthropic
                    | ProviderId::Openai
                    | ProviderId::Gemini
                    | ProviderId::Grok
                    | ProviderId::Deepseek
                    | ProviderId::Moonshot
                    | ProviderId::Zai
            ) || (provider == ProviderId::Custom && is_usual(&endpoint));

            if key.is_none() && requires_key {
                return Err(Failure::NoKey(provider));
            }

            let final_model = if model.is_empty() {
                DEFAULT_MODEL.to_string()
            } else {
                model
            };

            Ok(Access {
                provider,
                key,
                wire,
                endpoint,
                model: final_model,
                luna_routes,
            })
        })
        .await
        .map_err(|_| Failure::Failed("internal task failed".into()))?
    }

    async fn ask_http<F>(
        &self,
        provider: ProviderId,
        asked: Asked,
        on_text: F,
    ) -> Result<Access, Failure>
    where
        F: Fn(String) + Send + Sync,
    {
        let access = self.resolve_http_access(provider).await?;
        self.ask_http_with_access(access, asked, on_text).await
    }

    async fn ask_http_with_access<F>(
        &self,
        access: Access,
        asked: Asked,
        on_text: F,
    ) -> Result<Access, Failure>
    where
        F: Fn(String) + Send + Sync,
    {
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
        let headers = build_headers(
            access.provider,
            access.wire,
            access.key.as_ref().map(|k| k.value.as_str()),
            true,
        );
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

fn pick_auto_provider(providers: &[ProviderStatus]) -> Option<ProviderId> {
    let order = [
        ProviderId::ClaudeCli,
        ProviderId::CodexCli,
        ProviderId::AntigravityCli,
        ProviderId::GeminiCli,
        ProviderId::GrokCli,
        ProviderId::Openrouter,
        ProviderId::Anthropic,
        ProviderId::Openai,
        ProviderId::Gemini,
        ProviderId::Grok,
        ProviderId::Deepseek,
        ProviderId::Moonshot,
        ProviderId::Zai,
        ProviderId::Ollama,
        ProviderId::Lmstudio,
        ProviderId::Builtin,
        ProviderId::Custom,
    ];
    order
        .into_iter()
        .find(|&id| providers.iter().any(|p| p.id == id && p.ready))
}

fn build_headers(
    provider: ProviderId,
    wire: AIWire,
    key: Option<&str>,
    streaming: bool,
) -> HeaderMap {
    let mut headers = HeaderMap::new();
    if streaming {
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        headers.insert(ACCEPT, HeaderValue::from_static("text/event-stream"));
    } else {
        headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
    }
    if provider == ProviderId::Openrouter {
        headers.insert("X-Title", HeaderValue::from_static("Proofwrite"));
        headers.insert(
            "HTTP-Referer",
            HeaderValue::from_static("https://proofwrite.app"),
        );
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
        Failure::NoProvider => format!(
            "No AI provider connected yet — open Settings ({SETTINGS_SHORTCUT}) to connect."
        ),
        Failure::NoKey(provider) => format!(
            "{} needs a key — connect it in Settings ({SETTINGS_SHORTCUT}).",
            provider.display_name()
        ),
        Failure::NoModel(ProviderId::Builtin) => format!(
            "No built-in offline model is downloaded yet — open Settings ({SETTINGS_SHORTCUT}) to download one."
        ),
        Failure::NoModel(provider) => format!(
            "No {} model is loaded yet — check {} or pick another provider in Settings ({SETTINGS_SHORTCUT}).",
            provider.display_name(),
            provider.display_name()
        ),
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
                    "Could not reach the AI service. Check the network, or pick another provider in Settings ({SETTINGS_SHORTCUT})."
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

/// Picks the default model for a CLI provider when the user has not explicitly saved one.
/// `models` is already sorted and tagged by `annotate_models` using `RECOMMENDED_WRITING_FAMILIES`.
/// For Grok CLI, Cursor-managed sessions expose top recommended non-Grok models alongside `grok-*`
/// (which are much slower via CLI and can time out on long trims), so prefer the highest-ranked
/// recommended non-Grok model when present and fall back to `default` for direct xAI sessions.
fn default_cli_model(id: ProviderId, models: &[ModelOption]) -> String {
    if id == ProviderId::GrokCli {
        if let Some(found) = models
            .iter()
            .find(|m| m.recommended && !m.id.to_ascii_lowercase().starts_with("grok-"))
        {
            return found.id.clone();
        }
    }
    let def = id.default_model();
    if !def.is_empty() && models.iter().any(|m| m.id == def) {
        def.to_string()
    } else {
        models
            .first()
            .map(|m| m.id.clone())
            .unwrap_or_else(|| def.to_string())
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
        settings.set_ai_provider(ProviderId::Custom);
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

        let client = make_client(&url, None, Some("openai"));
        let report = client.test_connection().await;
        assert!(report.starts_with("Connected: test-model, with no key answered in "), "got: {report}");

        assert_eq!(seen_bodies.lock().unwrap().len(), 3);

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

    #[test]
    fn auto_provider_prefers_cli_then_openrouter_then_api_then_local() {
        let make = |id: ProviderId, ready: bool| ProviderStatus {
            id,
            name: id.display_name().into(),
            subtitle: String::new(),
            group: String::new(),
            ready,
            installed: true,
            status_text: String::new(),
            detail: String::new(),
            has_saved_key: false,
            supports_oauth: false,
            key_help_url: None,
            models: Vec::new(),
            selected_model: String::new(),
        };

        let list = vec![
            make(ProviderId::ClaudeCli, false),
            make(ProviderId::CodexCli, true),
            make(ProviderId::Openrouter, true),
        ];
        assert_eq!(pick_auto_provider(&list), Some(ProviderId::CodexCli));

        let list2 = vec![
            make(ProviderId::ClaudeCli, false),
            make(ProviderId::CodexCli, false),
            make(ProviderId::Ollama, true),
            make(ProviderId::Openrouter, true),
        ];
        assert_eq!(pick_auto_provider(&list2), Some(ProviderId::Openrouter));

        let list3 = vec![
            make(ProviderId::Ollama, false),
            make(ProviderId::Lmstudio, false),
            make(ProviderId::Builtin, true),
        ];
        assert_eq!(pick_auto_provider(&list3), Some(ProviderId::Builtin));
    }

    #[test]
    fn grok_cli_default_follows_recommended_families_when_available() {
        let mut rec_first = ModelOption::new("alpha-writer", "Alpha Writer");
        rec_first.recommended = true;
        let mut rec_second = ModelOption::new("beta-writer", "Beta Writer");
        rec_second.recommended = true;
        let mut grok_rec = ModelOption::new("grok-4.7", "grok-4.7 (default)");
        grok_rec.recommended = true;

        // Skips recommended grok-* variants and picks the highest-ranked non-Grok recommended model.
        let synthetic = vec![
            ModelOption::new("default", "Account default"),
            grok_rec.clone(),
            rec_first.clone(),
            rec_second.clone(),
        ];
        assert_eq!(
            default_cli_model(ProviderId::GrokCli, &synthetic),
            "alpha-writer"
        );

        // Integrates dynamically with live annotate_models / RECOMMENDED_WRITING_FAMILIES ordering.
        let cursor_models = annotate_models(
            ProviderId::GrokCli,
            vec![
                ModelOption::new("default", "Account default"),
                ModelOption::new("grok-4.7", "grok-4.7 (default)"),
                ModelOption::new("gpt-6-luna", "gpt-6-luna"),
                ModelOption::new("gpt-6.1-terra", "gpt-6.1-terra"),
                ModelOption::new("gpt-6.2-astra", "gpt-6.2-astra"),
            ],
        );
        let expected = cursor_models
            .iter()
            .find(|m| m.recommended && !m.id.to_ascii_lowercase().starts_with("grok-"))
            .map(|m| m.id.as_str())
            .unwrap_or("default");
        assert_eq!(
            default_cli_model(ProviderId::GrokCli, &cursor_models),
            expected
        );

        // Direct xAI accounts with only Grok models stay on account default.
        let xai_only = annotate_models(
            ProviderId::GrokCli,
            vec![
                ModelOption::new("default", "Account default"),
                ModelOption::new("grok-4.7", "Grok 4.7"),
                ModelOption::new("grok-4.6", "Grok 4.6"),
            ],
        );
        assert_eq!(
            default_cli_model(ProviderId::GrokCli, &xai_only),
            "default"
        );
    }

    #[test]
    fn start_spawns_cleanly_outside_tokio_runtime() {
        // Regression guard: Tauri's main thread has no ambient Tokio runtime context, so
        // AIClient::start must use tauri::async_runtime::spawn rather than tokio::spawn.
        assert!(
            tokio::runtime::Handle::try_current().is_err(),
            "test must run outside a Tokio runtime"
        );
        let client = make_client("http://api.openai.com/v1", Some("sk-test"), Some("openai"));
        let (tx, rx) = std::sync::mpsc::channel();
        let asked = Asked {
            messages: vec![serde_json::json!({
                "role": "user",
                "content": "hello",
            })],
            max_tokens: Some(64),
            effort: None,
            schema: None,
        };
        client.start("main".into(), "req-sync-1".into(), asked, move |ev| {
            let _ = tx.send(ev);
        });
        let event = rx
            .recv_timeout(Duration::from_secs(5))
            .expect("expected stream event from tauri async runtime");
        match event {
            AiStreamEvent::Error { id, message, .. } => {
                assert_eq!(id, "req-sync-1");
                assert!(
                    message.to_ascii_lowercase().contains("https"),
                    "unexpected error: {message}"
                );
            }
            other => panic!("expected Error event for plain HTTP public host, got {other:?}"),
        }
    }
}
