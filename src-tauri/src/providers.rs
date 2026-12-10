use serde::{Deserialize, Serialize};

/// Supported AI providers: subscription CLIs, 1-click OpenRouter OAuth, direct API presets,
/// auto-detected local servers, and custom OpenAI/Anthropic endpoints.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProviderId {
    Auto,
    ClaudeCli,
    CodexCli,
    Openrouter,
    Anthropic,
    Openai,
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
            ProviderId::Openrouter => "openrouter",
            ProviderId::Anthropic => "anthropic",
            ProviderId::Openai => "openai",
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
            "openrouter" => Some(Self::Openrouter),
            "anthropic" => Some(Self::Anthropic),
            "openai" => Some(Self::Openai),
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
            ProviderId::Openrouter => "OpenRouter",
            ProviderId::Anthropic => "Anthropic",
            ProviderId::Openai => "OpenAI",
            ProviderId::Ollama => "Ollama",
            ProviderId::Lmstudio => "LM Studio",
            ProviderId::Custom => "Custom",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            ProviderId::Auto => "Uses your first ready provider",
            ProviderId::ClaudeCli => "Subscription via Claude CLI",
            ProviderId::CodexCli => "Subscription via Codex CLI",
            ProviderId::Openrouter => "1-click sign-in · Claude, GPT & Gemini",
            ProviderId::Anthropic => "Direct API · Claude models",
            ProviderId::Openai => "Direct API · GPT models",
            ProviderId::Ollama => "Local models · free & private",
            ProviderId::Lmstudio => "Local models · free & private",
            ProviderId::Custom => "Any OpenAI or Anthropic endpoint",
        }
    }

    pub fn is_cli(self) -> bool {
        matches!(self, ProviderId::ClaudeCli | ProviderId::CodexCli)
    }

    pub fn is_local(self) -> bool {
        matches!(self, ProviderId::Ollama | ProviderId::Lmstudio)
    }

    pub fn default_base_url(self) -> Option<&'static str> {
        match self {
            ProviderId::Openrouter => Some("https://openrouter.ai/api/v1"),
            ProviderId::Anthropic => Some("https://api.anthropic.com"),
            ProviderId::Openai => Some("https://api.openai.com/v1"),
            ProviderId::Ollama => Some("http://localhost:11434/v1"),
            ProviderId::Lmstudio => Some("http://localhost:1234/v1"),
            _ => None,
        }
    }

    pub fn default_model(self) -> &'static str {
        match self {
            ProviderId::ClaudeCli => "sonnet",
            ProviderId::CodexCli => "default",
            ProviderId::Openrouter => "anthropic/claude-sonnet-4.5",
            ProviderId::Anthropic => "claude-sonnet-4-5",
            ProviderId::Openai => "gpt-5-mini",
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
            ProviderId::Custom => &["WRITEON_API_KEY", "LUNAROUTE_API_KEY"],
            _ => &[],
        }
    }

    pub fn key_help_url(self) -> Option<&'static str> {
        match self {
            ProviderId::Openrouter => Some("https://openrouter.ai/keys"),
            ProviderId::Anthropic => Some("https://console.anthropic.com/settings/keys"),
            ProviderId::Openai => Some("https://platform.openai.com/api-keys"),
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
            ProviderId::Openrouter => vec![
                ModelOption::new("anthropic/claude-sonnet-4.5", "Claude Sonnet 4.5"),
                ModelOption::new("anthropic/claude-haiku-4.5", "Claude Haiku 4.5 (fast)"),
                ModelOption::new("openai/gpt-5-mini", "GPT-5 Mini"),
                ModelOption::new("google/gemini-2.5-flash", "Gemini 2.5 Flash"),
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
            _ => Vec::new(),
        }
    }

    pub fn selectable() -> &'static [ProviderId] {
        &[
            ProviderId::ClaudeCli,
            ProviderId::CodexCli,
            ProviderId::Openrouter,
            ProviderId::Anthropic,
            ProviderId::Openai,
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
            | "https://ollama.com/download"
            | "https://lmstudio.ai"
    )
}
