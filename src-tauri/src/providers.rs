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
    Builtin,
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
            ProviderId::Builtin => "builtin",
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
            "builtin" | "built-in" | "offline" => Some(Self::Builtin),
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
            ProviderId::Builtin => "Built-in",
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
            ProviderId::Builtin => "private, works offline",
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
        matches!(
            self,
            ProviderId::Builtin | ProviderId::Ollama | ProviderId::Lmstudio
        )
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
            ProviderId::AntigravityCli => "gemini-4-neon-medium",
            ProviderId::GeminiCli => "auto",
            ProviderId::GrokCli => "default",
            ProviderId::Openrouter => "openai/gpt-6-luna",
            ProviderId::Anthropic => "claude-sonnet-5-5",
            ProviderId::Openai => "gpt-6-luna",
            ProviderId::Gemini => "gemini-4-neon",
            ProviderId::Grok => "grok-4.7",
            ProviderId::Deepseek => "deepseek-v4",
            ProviderId::Moonshot => "kimi-k3.1-pro",
            ProviderId::Zai => "glm-5.3",
            ProviderId::Builtin => "",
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
            ProviderId::Custom => &["PROOFWRITE_API_KEY", "LUNAROUTE_API_KEY"],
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
        let raw = match self {
            ProviderId::ClaudeCli => vec![
                ModelOption::new("haiku", "Claude Haiku (fastest)"),
                ModelOption::new("opus", "Claude Opus (deepest)"),
                ModelOption::new("sonnet", "Claude Sonnet"),
            ],
            ProviderId::CodexCli => vec![
                ModelOption::new("default", "Account default"),
                ModelOption::new("gpt-5.4-mini", "GPT-5.4 Mini (fast)"),
                ModelOption::new("gpt-5.4", "GPT-5.4"),
            ],
            ProviderId::AntigravityCli => vec![
                ModelOption::new("gemini-4-neon-medium", "Gemini 4 Neon (Medium)"),
                ModelOption::new("gemini-4-neon-low", "Gemini 4 Neon (Low)"),
                ModelOption::new("claude-opus-5-5-medium", "Claude Opus 5.5 (Medium)"),
                ModelOption::new("gemini-4-carbon-medium", "Gemini 4 Carbon (Medium)"),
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
                ModelOption::new("x-ai/grok-4.7", "Grok 4.7"),
                ModelOption::new("z-ai/glm-5.3", "GLM-5.3"),
                ModelOption::new("openai/gpt-6-luna", "GPT-6 Luna (fast)"),
                ModelOption::new("openai/gpt-6.2-sol", "GPT-6.2 Sol"),
                ModelOption::new("anthropic/claude-haiku-5.5", "Claude Haiku 5.5 (fast)"),
                ModelOption::new("anthropic/claude-fable-5.2", "Claude Fable 5.2"),
                ModelOption::new("moonshotai/kimi-k3.1-pro", "Kimi K3.1 Pro"),
                ModelOption::new("google/gemini-4-neon", "Gemini 4 Neon"),
            ],
            ProviderId::Anthropic => vec![
                ModelOption::new("claude-haiku-5-5", "Claude Haiku 5.5 (fast)"),
                ModelOption::new("claude-opus-5-5", "Claude Opus 5.5"),
                ModelOption::new("claude-fable-5-2", "Claude Fable 5.2"),
                ModelOption::new("claude-sonnet-4-6", "Claude Sonnet 4.6"),
                ModelOption::new("claude-sonnet-5-5", "Claude Sonnet 5.5"),
            ],
            ProviderId::Openai => vec![
                ModelOption::new("gpt-6-luna", "GPT-6 Luna (fast)"),
                ModelOption::new("gpt-6.2-sol", "GPT-6.2 Sol"),
                ModelOption::new("gpt-6.2-astra", "GPT-6.2 Astra"),
                ModelOption::new("gpt-5.4-mini", "GPT-5.4 Mini (fast)"),
            ],
            ProviderId::Gemini => vec![
                ModelOption::new("gemini-4-neon", "Gemini 4 Neon"),
                ModelOption::new("gemini-3.8-flash", "Gemini 3.8 Flash (fast)"),
                ModelOption::new("gemini-4-carbon", "Gemini 4 Carbon"),
            ],
            ProviderId::Grok => vec![
                ModelOption::new("grok-4.7", "Grok 4.7"),
                ModelOption::new("grok-4.6", "Grok 4.6"),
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
        };
        annotate_models(self, raw)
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
    #[serde(default)]
    pub recommended: bool,
}

impl ModelOption {
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            recommended: false,
        }
    }
}

/// Prioritized writing model names / families recommended for Proofwrite based on
/// EQ-Bench Creative Writing v3 & Longform (`eqbench.com`) and The Slop Index
/// (`theslopindex.com`).
///
/// Updated via `npm run update-models -- --write`.
/// Matched against normalized model IDs (vendor prefix stripped, `.` and `_`
/// converted to `-`, lowercased) in priority order so recommended models appear
/// at the top of Settings dropdowns with `(recommended)` whenever available.
// BEGIN RECOMMENDED_WRITING_FAMILIES
pub const RECOMMENDED_WRITING_FAMILIES: &[&str] = &[
    "gpt-6-luna",       // Slop Index 23.7 essay slop, 1.4 conciseness, 1572 human Elo · $0.30/1M
    "grok-4-7",         // EQ-Bench #10 (2017 Elo, 8.47 slop) · Longform #5 (83.0) · Slop Index 27.1 essay slop, 2.7 conciseness, 1529 human Elo · $4.00/1M
    "gpt-6-2-astra",    // Slop Index 22.1 essay slop, 2.2 conciseness, 1556 human Elo · $24.00/1M
    "gpt-6-1-terra",    // Slop Index 27.9 essay slop, 0.5 conciseness, 1591 human Elo · $3.00/1M
    "claude-fable-5-2", // Slop Index 21.4 essay slop, 9.3 conciseness, 1530 human Elo · $24.00/1M
    "gemini-4-neon",    // Slop Index 23.6 essay slop, 16.1 conciseness, 1531 human Elo · $9.00/1M
];
// END RECOMMENDED_WRITING_FAMILIES

/// Variants that should never be flagged as recommended interactive writing models.
const EXCLUDED_TAG_SUFFIXES: &[&str] = &["batch", "tee", "exacto"];
const EXCLUDED_TOKENS: &[&str] = &[
    "vision",
    "orchestrator",
    "legal",
    "flashx",
    "audio",
    "image",
    "embed",
    "embedding",
    "realtime",
    "transcribe",
    "tts",
    "moderation",
    "xhigh",
    "high",
];
fn normalize_model_id(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let after_slash = trimmed.rsplit('/').next().unwrap_or(trimmed);
    let (base, tag) = match after_slash.split_once(':') {
        Some((b, t)) => (b, Some(t.to_ascii_lowercase())),
        None => (after_slash, None),
    };
    if let Some(t) = tag.as_deref() {
        if EXCLUDED_TAG_SUFFIXES.iter().any(|bad| bad == &t) {
            return None;
        }
    }
    let normalized: String = base
        .chars()
        .map(|c| match c {
            '.' | '_' | ' ' => '-',
            other => other.to_ascii_lowercase(),
        })
        .collect();
    Some(normalized)
}

/// Returns the priority rank in `RECOMMENDED_WRITING_FAMILIES` if `model_id` matches
/// a recommended writing model or family for `provider`.
pub fn recommended_writing_rank(provider: ProviderId, model_id: &str) -> Option<usize> {
    let normalized = normalize_model_id(model_id)?;

    // Claude CLI exposes short family aliases (`haiku`, `opus`, `sonnet`) that resolve
    // to Anthropic's current generation. Match dynamically so future model generations
    // keep working without updating hardcoded version numbers here.
    if provider == ProviderId::ClaudeCli {
        let prefix = match normalized.as_str() {
            "haiku" => "claude-haiku-",
            "opus" => "claude-opus-",
            "sonnet" => "claude-sonnet-",
            _ => return None,
        };
        return RECOMMENDED_WRITING_FAMILIES
            .iter()
            .position(|family| family.starts_with(prefix));
    }

    let tokens: Vec<&str> = normalized.split('-').filter(|t| !t.is_empty()).collect();
    if tokens.iter().any(|t| EXCLUDED_TOKENS.contains(t)) {
        return None;
    }

    for (idx, &family) in RECOMMENDED_WRITING_FAMILIES.iter().enumerate() {
        let exact = normalized == family;
        let prefixed = normalized.len() > family.len()
            && normalized.starts_with(family)
            && normalized.as_bytes()[family.len()] == b'-';
        if exact || prefixed {
            if !family.contains("flash") && tokens.contains(&"flash") {
                return None;
            }
            return Some(idx);
        }
    }
    None
}

pub fn is_recommended_model(provider: ProviderId, model_id: &str) -> bool {
    recommended_writing_rank(provider, model_id).is_some()
}

/// Tags matching models with `recommended = true` and floats recommended entries
/// to the top (right after `default` / `auto` sentinels) in benchmark priority order.
pub fn annotate_models(provider: ProviderId, models: Vec<ModelOption>) -> Vec<ModelOption> {
    let mut indexed: Vec<(usize, Option<usize>, ModelOption)> = models
        .into_iter()
        .enumerate()
        .map(|(orig_idx, mut opt)| {
            let rank = recommended_writing_rank(provider, &opt.id);
            opt.recommended = rank.is_some();
            (orig_idx, rank, opt)
        })
        .collect();

    indexed.sort_by_key(|(orig_idx, rank, opt)| {
        let is_sentinel = matches!(opt.id.as_str(), "default" | "auto");
        if is_sentinel {
            (0u8, 0usize, *orig_idx)
        } else if let Some(r) = rank {
            (1u8, *r, *orig_idx)
        } else {
            (2u8, usize::MAX, *orig_idx)
        }
    });

    indexed.into_iter().map(|(_, _, opt)| opt).collect()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_recommended_families_across_providers() {
        assert!(is_recommended_model(
            ProviderId::Openrouter,
            "openai/gpt-6.2-astra"
        ));
        assert!(is_recommended_model(
            ProviderId::Openai,
            "gpt-6.2-astra-pro"
        ));
        assert!(is_recommended_model(
            ProviderId::Openrouter,
            "openai/gpt-6-luna"
        ));
        assert!(is_recommended_model(
            ProviderId::Openai,
            "gpt-6.1-terra"
        ));
        assert!(is_recommended_model(ProviderId::Openrouter, "x-ai/grok-4.7"));
        assert!(is_recommended_model(ProviderId::Grok, "grok-4.7"));
        assert!(is_recommended_model(
            ProviderId::AntigravityCli,
            "gemini-4-neon-medium"
        ));
        assert!(is_recommended_model(
            ProviderId::AntigravityCli,
            "gemini-4-neon-low"
        ));
        assert!(is_recommended_model(ProviderId::Gemini, "gemini-4-neon"));
    }

    #[test]
    fn excludes_non_writing_superseded_and_sloppy_variants() {
        assert!(!is_recommended_model(
            ProviderId::Openrouter,
            "x-ai/grok-4.7:batch"
        ));
        assert!(!is_recommended_model(
            ProviderId::AntigravityCli,
            "gemini-4-neon-high"
        ));
        assert!(!is_recommended_model(
            ProviderId::AntigravityCli,
            "gemini-4-neon-xhigh"
        ));
        assert!(!is_recommended_model(
            ProviderId::AntigravityCli,
            "gemini-pro-orchestrator-neon"
        ));
        assert!(!is_recommended_model(
            ProviderId::Gemini,
            "gemini-2.5-flash"
        ));
        assert!(!is_recommended_model(ProviderId::Grok, "grok-3-mini"));
        assert!(!is_recommended_model(ProviderId::CodexCli, "default"));
        assert!(!is_recommended_model(ProviderId::ClaudeCli, "sonnet"));
        assert!(!is_recommended_model(ProviderId::ClaudeCli, "opus"));
    }

    #[test]
    fn annotate_models_preserves_sentinels_and_floats_recommended() {
        let input = vec![
            ModelOption::new("default", "Account default"),
            ModelOption::new("grok-4.6", "Grok 4.6"),
            ModelOption::new("grok-4.7", "Grok 4.7"),
        ];
        let out = annotate_models(ProviderId::GrokCli, input);
        assert_eq!(out[0].id, "default");
        assert!(!out[0].recommended);
        assert_eq!(out[1].id, "grok-4.7");
        assert!(out[1].recommended);
        assert_eq!(out[2].id, "grok-4.6");
        assert!(!out[2].recommended);
    }
}
