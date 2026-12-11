use serde::{Deserialize, Serialize};

/// Supported AI providers: subscription CLIs, 1-click OpenRouter OAuth, direct API presets,
/// auto-detected local servers, and custom OpenAI/Anthropic endpoints.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProviderId {
    Auto,
    ClaudeCli,
    CodexCli,
    AntigravityCli,
    GeminiCli,
    GrokCli,
    Openrouter,
    Anthropic,
    Openai,
    Gemini,
    Grok,
    Deepseek,
    Moonshot,
    Zai,
    Ollama,
    Lmstudio,
    Custom,
}

impl ProviderId {
    pub fn as_str(self) -> &'static str {
        match self {
            ProviderId::Auto => "auto",
            ProviderId::ClaudeCli => "claude-cli",
            ProviderId::CodexCli => "codex-cli",
            ProviderId::AntigravityCli => "antigravity-cli",
            ProviderId::GeminiCli => "gemini-cli",
            ProviderId::GrokCli => "grok-cli",
            ProviderId::Openrouter => "openrouter",
            ProviderId::Anthropic => "anthropic",
            ProviderId::Openai => "openai",
            ProviderId::Gemini => "gemini",
            ProviderId::Grok => "grok",
            ProviderId::Deepseek => "deepseek",
            ProviderId::Moonshot => "moonshot",
            ProviderId::Zai => "zai",
            ProviderId::Ollama => "ollama",
            ProviderId::Lmstudio => "lmstudio",
            ProviderId::Custom => "custom",
        }
    }

    pub fn from_str_opt(value: Option<&str>) -> Option<Self> {
        match value?.trim().to_ascii_lowercase().as_str() {
            "auto" => Some(Self::Auto),
            "claude-cli" | "claude" => Some(Self::ClaudeCli),
            "codex-cli" | "codex" => Some(Self::CodexCli),
            "antigravity-cli" | "antigravity" | "agy" => Some(Self::AntigravityCli),
            "gemini-cli" => Some(Self::GeminiCli),
            "grok-cli" => Some(Self::GrokCli),
            "openrouter" => Some(Self::Openrouter),
            "anthropic" => Some(Self::Anthropic),
            "openai" => Some(Self::Openai),
            "gemini" | "google" => Some(Self::Gemini),
            "grok" | "xai" => Some(Self::Grok),
            "deepseek" => Some(Self::Deepseek),
            "moonshot" | "kimi" => Some(Self::Moonshot),
            "zai" | "z-ai" | "zhipu" | "glm" => Some(Self::Zai),
            "ollama" => Some(Self::Ollama),
            "lmstudio" | "lm-studio" => Some(Self::Lmstudio),
            "custom" => Some(Self::Custom),
            _ => None,
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            ProviderId::Auto => "Automatic",
            ProviderId::ClaudeCli => "Claude",
            ProviderId::CodexCli => "ChatGPT / Codex",
            ProviderId::AntigravityCli => "Antigravity",
            ProviderId::GeminiCli => "Gemini",
            ProviderId::GrokCli => "Grok",
            ProviderId::Openrouter => "OpenRouter",
            ProviderId::Anthropic => "Anthropic",
            ProviderId::Openai => "OpenAI",
            ProviderId::Gemini => "Google Gemini",
            ProviderId::Grok => "xAI / Grok",
            ProviderId::Deepseek => "DeepSeek",
            ProviderId::Moonshot => "Moonshot / Kimi",
            ProviderId::Zai => "Z.ai / GLM",
            ProviderId::Ollama => "Ollama",
            ProviderId::Lmstudio => "LM Studio",
            ProviderId::Custom => "Custom endpoint",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            ProviderId::Auto => "picks the first one that’s ready",
            ProviderId::ClaudeCli => "claude CLI",
            ProviderId::CodexCli => "codex CLI",
            ProviderId::AntigravityCli => "agy CLI",
            ProviderId::GeminiCli => "gemini CLI",
            ProviderId::GrokCli => "grok CLI",
            ProviderId::Openrouter => "Claude, GPT, Gemini & Grok",
            ProviderId::Anthropic => "Claude",
            ProviderId::Openai => "GPT",
            ProviderId::Gemini => "Gemini",
            ProviderId::Grok => "Grok",
            ProviderId::Deepseek => "DeepSeek",
            ProviderId::Moonshot => "Kimi",
            ProviderId::Zai => "GLM",
            ProviderId::Ollama => "localhost:11434",
            ProviderId::Lmstudio => "localhost:1234",
            ProviderId::Custom => "OpenAI or Anthropic",
        }
    }

    pub fn is_cli(self) -> bool {
        matches!(
            self,
            ProviderId::ClaudeCli
                | ProviderId::CodexCli
                | ProviderId::AntigravityCli
                | ProviderId::GeminiCli
                | ProviderId::GrokCli
        )
    }

    pub fn is_local(self) -> bool {
        matches!(self, ProviderId::Ollama | ProviderId::Lmstudio)
    }

    pub fn default_base_url(self) -> Option<&'static str> {
        match self {
            ProviderId::Openrouter => Some("https://openrouter.ai/api/v1"),
            ProviderId::Anthropic => Some("https://api.anthropic.com"),
            ProviderId::Openai => Some("https://api.openai.com/v1"),
            ProviderId::Gemini => Some("https://generativelanguage.googleapis.com/v1beta/openai"),
            ProviderId::Grok => Some("https://api.x.ai/v1"),
            ProviderId::Deepseek => Some("https://api.deepseek.com/v1"),
            ProviderId::Moonshot => Some("https://api.moonshot.ai/v1"),
            ProviderId::Zai => Some("https://api.z.ai/api/paas/v4"),
            ProviderId::Ollama => Some("http://localhost:11434/v1"),
            ProviderId::Lmstudio => Some("http://localhost:1234/v1"),
            _ => None,
        }
    }

    pub fn default_model(self) -> &'static str {
        match self {
            ProviderId::ClaudeCli => "sonnet",
            ProviderId::CodexCli => "default",
            ProviderId::AntigravityCli => "gemini-4-carbon-medium",
            ProviderId::GeminiCli => "auto",
            ProviderId::GrokCli => "default",
            ProviderId::Openrouter => "anthropic/claude-sonnet-4.5",
            ProviderId::Anthropic => "claude-sonnet-4-5",
            ProviderId::Openai => "gpt-5-mini",
            ProviderId::Gemini => "gemini-2.5-flash",
            ProviderId::Grok => "grok-3-mini",
            ProviderId::Deepseek => "deepseek-v4",
            ProviderId::Moonshot => "kimi-k3.1-pro",
            ProviderId::Zai => "glm-5.3",
            ProviderId::Ollama => "",
            ProviderId::Lmstudio => "",
            ProviderId::Custom => "glm-5.3",
            ProviderId::Auto => "",
        }
    }

    pub fn key_env_vars(self) -> &'static [&'static str] {
        match self {
            ProviderId::Openrouter => &["OPENROUTER_API_KEY"],
            ProviderId::Anthropic => &["ANTHROPIC_API_KEY"],
            ProviderId::Openai => &["OPENAI_API_KEY"],
            ProviderId::Gemini => &["GEMINI_API_KEY", "GOOGLE_API_KEY"],
            ProviderId::Grok => &["XAI_API_KEY", "GROK_API_KEY"],
            ProviderId::Deepseek => &["DEEPSEEK_API_KEY"],
            ProviderId::Moonshot => &["MOONSHOT_API_KEY", "KIMI_API_KEY"],
            ProviderId::Zai => &["ZAI_API_KEY", "ZHIPU_API_KEY"],
            ProviderId::Custom => &["WRITEON_API_KEY", "LUNAROUTE_API_KEY"],
            _ => &[],
        }
    }

    pub fn key_help_url(self) -> Option<&'static str> {
        match self {
            ProviderId::Openrouter => Some("https://openrouter.ai/keys"),
            ProviderId::Anthropic => Some("https://console.anthropic.com/settings/keys"),
            ProviderId::Openai => Some("https://platform.openai.com/api-keys"),
            ProviderId::Gemini => Some("https://aistudio.google.com/apikey"),
            ProviderId::Grok => Some("https://console.x.ai"),
            ProviderId::Deepseek => Some("https://platform.deepseek.com/api_keys"),
            ProviderId::Moonshot => Some("https://platform.moonshot.ai/console/api-keys"),
            ProviderId::Zai => Some("https://z.ai/manage-apikey/apikey-list"),
            _ => None,
        }
    }

    pub fn curated_models(self) -> Vec<ModelOption> {
        match self {
            ProviderId::ClaudeCli => vec![
                ModelOption::new("sonnet", "Claude Sonnet (recommended)"),
                ModelOption::new("haiku", "Claude Haiku (fastest)"),
                ModelOption::new("opus", "Claude Opus (deepest)"),
            ],
            ProviderId::CodexCli => vec![
                ModelOption::new("default", "Account default"),
                ModelOption::new("gpt-5.4-mini", "GPT-5.4 Mini (fast)"),
                ModelOption::new("gpt-5.4", "GPT-5.4"),
            ],
            ProviderId::AntigravityCli => vec![
                ModelOption::new("gemini-4-carbon-medium", "Gemini 4 Carbon (Medium)"),
                ModelOption::new("gemini-4-neon-medium", "Gemini 4 Neon (Medium)"),
                ModelOption::new("gemini-4-neon-high", "Gemini 4 Neon (High)"),
                ModelOption::new("claude-sonnet-5-5-medium", "Claude Sonnet 5.5 (Medium)"),
            ],
            ProviderId::GeminiCli => vec![
                ModelOption::new("auto", "Auto (Gemini CLI default)"),
                ModelOption::new("gemini-2.5-pro", "Gemini 2.5 Pro"),
                ModelOption::new("gemini-3.5-flash", "Gemini 3.5 Flash"),
                ModelOption::new("gemini-3.1-flash-lite", "Gemini 3.1 Flash Lite"),
            ],
            ProviderId::GrokCli => vec![
                ModelOption::new("default", "Account default"),
                ModelOption::new("grok-4.7", "Grok 4.7"),
                ModelOption::new("grok-4.6", "Grok 4.6"),
            ],
            ProviderId::Openrouter => vec![
                ModelOption::new("anthropic/claude-sonnet-4.5", "Claude Sonnet 4.5"),
                ModelOption::new("anthropic/claude-haiku-4.5", "Claude Haiku 4.5 (fast)"),
                ModelOption::new("openai/gpt-5-mini", "GPT-5 Mini"),
                ModelOption::new("google/gemini-2.5-flash", "Gemini 2.5 Flash"),
                ModelOption::new("x-ai/grok-3-mini", "Grok 3 Mini"),
            ],
            ProviderId::Anthropic => vec![
                ModelOption::new("claude-sonnet-4-5", "Claude Sonnet 4.5"),
                ModelOption::new("claude-haiku-4-5", "Claude Haiku 4.5 (fast)"),
                ModelOption::new("claude-opus-4-5", "Claude Opus 4.5"),
            ],
            ProviderId::Openai => vec![
                ModelOption::new("gpt-5-mini", "GPT-5 Mini (fast)"),
                ModelOption::new("gpt-5", "GPT-5"),
                ModelOption::new("gpt-4.1-mini", "GPT-4.1 Mini"),
            ],
            ProviderId::Gemini => vec![
                ModelOption::new("gemini-2.5-flash", "Gemini 2.5 Flash (fast)"),
                ModelOption::new("gemini-2.5-pro", "Gemini 2.5 Pro"),
                ModelOption::new("gemini-2.5-flash-lite", "Gemini 2.5 Flash Lite"),
            ],
            ProviderId::Grok => vec![
                ModelOption::new("grok-3-mini", "Grok 3 Mini (fast)"),
                ModelOption::new("grok-3", "Grok 3"),
            ],
            ProviderId::Deepseek => vec![
                ModelOption::new("deepseek-v4", "DeepSeek V4"),
                ModelOption::new("deepseek-chat", "DeepSeek Chat"),
                ModelOption::new("deepseek-reasoner", "DeepSeek Reasoner"),
            ],
            ProviderId::Moonshot => vec![
                ModelOption::new("kimi-k3.1-pro", "Kimi K3.1 Pro"),
                ModelOption::new("kimi-k3", "Kimi K3"),
            ],
            ProviderId::Zai => vec![
                ModelOption::new("glm-5.3", "GLM-5.3"),
                ModelOption::new("glm-5.4", "GLM-5.4"),
            ],
            _ => Vec::new(),
        }
    }

    pub fn selectable() -> &'static [ProviderId] {
        &[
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
            ProviderId::Custom,
        ]
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ModelOption {
    pub id: String,
    pub label: String,
}

impl ModelOption {
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
        }
    }
}

/// Live status for one provider shown in the Settings window.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderStatus {
    pub id: ProviderId,
    pub name: String,
    pub subtitle: String,
    pub group: String,
    pub ready: bool,
    pub installed: bool,
    pub status_text: String,
    pub detail: String,
    pub has_saved_key: bool,
    pub supports_oauth: bool,
    pub key_help_url: Option<String>,
    pub models: Vec<ModelOption>,
    pub selected_model: String,
}

/// Allowed external URLs that Settings may open in the user's browser.
pub fn is_allowed_settings_url(url: &str) -> bool {
    matches!(
        url,
        "https://openrouter.ai/keys"
            | "https://console.anthropic.com/settings/keys"
            | "https://platform.openai.com/api-keys"
            | "https://aistudio.google.com/apikey"
            | "https://console.x.ai"
            | "https://platform.deepseek.com/api_keys"
            | "https://platform.moonshot.ai/console/api-keys"
            | "https://z.ai/manage-apikey/apikey-list"
            | "https://ollama.com/download"
            | "https://ollama.com/library"
            | "https://lmstudio.ai"
            | "https://lmstudio.ai/models"
    )
}
