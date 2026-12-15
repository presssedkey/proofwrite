use crate::files::atomic_write_bytes;
use crate::providers::ProviderId;
use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const KEY_NAMES: [&str; 2] = ["PROOFWRITE_API_KEY", "LUNAROUTE_API_KEY"];
pub const ADDRESS_NAMES: [&str; 2] = ["PROOFWRITE_BASE_URL", "LUNAROUTE_BASE_URL"];
pub const MODEL_NAMES: [&str; 1] = ["PROOFWRITE_MODEL"];
pub const FORMAT_NAMES: [&str; 1] = ["PROOFWRITE_API_FORMAT"];

const EXTRA_SHELL_VARS: [&str; 13] = [
    "OPENROUTER_API_KEY",
    "ANTHROPIC_API_KEY",
    "OPENAI_API_KEY",
    "GEMINI_API_KEY",
    "GOOGLE_API_KEY",
    "XAI_API_KEY",
    "GROK_API_KEY",
    "DEEPSEEK_API_KEY",
    "MOONSHOT_API_KEY",
    "KIMI_API_KEY",
    "ZAI_API_KEY",
    "ZHIPU_API_KEY",
    "PATH",
];

const KEYRING_SERVICE: &str = "app.proofwrite.desktop";
const DEFAULT_SLOT: &str = "default";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeySource {
    Settings,
    SettingsFallback,
    Environment,
    LoginShell,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundKey {
    pub value: String,
    pub source: KeySource,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecretBackend {
    Keyring,
    FileFallback,
    Memory,
}

pub trait SecretStore: Send + Sync {
    fn read_slot(&self, slot: &str) -> Option<(String, SecretBackend)>;
    fn write_slot(&self, slot: &str, secret: Option<&str>) -> Result<SecretBackend, String>;
}

/// OS keyring store (macOS Keychain / Linux Secret Service) with a graceful `0600` local
/// file fallback when no Secret Service daemon is available (e.g., minimal Linux setups).
pub struct OsSecretStore {
    service: String,
    fallback_dir: PathBuf,
}

impl OsSecretStore {
    pub fn new() -> Self {
        let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
        Self {
            service: KEYRING_SERVICE.to_string(),
            fallback_dir: base.join("proofwrite"),
        }
    }

    fn account_for(slot: &str) -> String {
        if slot == DEFAULT_SLOT || slot == "custom" {
            "ai-api-key".to_string()
        } else {
            format!("ai-api-key:{slot}")
        }
    }

    fn fallback_path(&self, slot: &str) -> PathBuf {
        if slot == DEFAULT_SLOT || slot == "custom" {
            self.fallback_dir.join("credentials.secret")
        } else {
            self.fallback_dir.join(format!("credentials-{slot}.secret"))
        }
    }

    fn read_fallback(&self, slot: &str) -> Option<String> {
        let raw = fs::read_to_string(self.fallback_path(slot)).ok()?;
        clean_present(Some(&raw))
    }

    fn write_fallback(&self, slot: &str, secret: Option<&str>) -> Result<(), String> {
        let path = self.fallback_path(slot);
        match secret {
            Some(value) => atomic_write_bytes(&path, value.as_bytes(), Some(0o600))
                .map_err(|e| format!("could not save fallback credential file: {e}")),
            None => {
                let _ = fs::remove_file(&path);
                Ok(())
            }
        }
    }
}

impl Default for OsSecretStore {
    fn default() -> Self {
        Self::new()
    }
}

impl SecretStore for OsSecretStore {
    fn read_slot(&self, slot: &str) -> Option<(String, SecretBackend)> {
        let account = Self::account_for(slot);
        if let Ok(entry) = keyring::Entry::new(&self.service, &account) {
            if let Ok(secret) = entry.get_password() {
                if let Some(clean) = clean_present(Some(&secret)) {
                    return Some((clean, SecretBackend::Keyring));
                }
            }
        }
        self.read_fallback(slot)
            .map(|secret| (secret, SecretBackend::FileFallback))
    }

    fn write_slot(&self, slot: &str, secret: Option<&str>) -> Result<SecretBackend, String> {
        let account = Self::account_for(slot);
        let cleaned = clean_present(secret);
        match cleaned {
            None => {
                if let Ok(entry) = keyring::Entry::new(&self.service, &account) {
                    let _ = entry.delete_credential();
                }
                self.write_fallback(slot, None)?;
                Ok(SecretBackend::Keyring)
            }
            Some(value) => {
                if let Ok(entry) = keyring::Entry::new(&self.service, &account) {
                    if entry.set_password(&value).is_ok() {
                        let _ = self.write_fallback(slot, None);
                        return Ok(SecretBackend::Keyring);
                    }
                }
                self.write_fallback(slot, Some(&value))?;
                Ok(SecretBackend::FileFallback)
            }
        }
    }
}

/// Pure file-backed secret store (`0600`) for testing fallback behavior deterministically.
#[cfg(test)]
pub struct FileFallbackSecretStore {
    dir: PathBuf,
}

#[cfg(test)]
impl FileFallbackSecretStore {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn path_for(&self, slot: &str) -> PathBuf {
        if slot == DEFAULT_SLOT || slot == "custom" {
            self.dir.join("credentials.secret")
        } else {
            self.dir.join(format!("credentials-{slot}.secret"))
        }
    }
}

#[cfg(test)]
impl SecretStore for FileFallbackSecretStore {
    fn read_slot(&self, slot: &str) -> Option<(String, SecretBackend)> {
        let raw = fs::read_to_string(self.path_for(slot)).ok()?;
        clean_present(Some(&raw)).map(|v| (v, SecretBackend::FileFallback))
    }

    fn write_slot(&self, slot: &str, secret: Option<&str>) -> Result<SecretBackend, String> {
        let path = self.path_for(slot);
        match clean_present(secret) {
            Some(value) => {
                atomic_write_bytes(&path, value.as_bytes(), Some(0o600))
                    .map_err(|e| e.to_string())?;
                Ok(SecretBackend::FileFallback)
            }
            None => {
                let _ = fs::remove_file(&path);
                Ok(SecretBackend::FileFallback)
            }
        }
    }
}

/// In-memory secret store for unit tests.
#[derive(Default)]
pub struct MemorySecretStore {
    secrets: Mutex<HashMap<String, String>>,
}

impl SecretStore for MemorySecretStore {
    fn read_slot(&self, slot: &str) -> Option<(String, SecretBackend)> {
        let key = if slot == "custom" { DEFAULT_SLOT } else { slot };
        self.secrets
            .lock()
            .unwrap()
            .get(key)
            .cloned()
            .map(|v| (v, SecretBackend::Memory))
    }

    fn write_slot(&self, slot: &str, secret: Option<&str>) -> Result<SecretBackend, String> {
        let key = if slot == "custom" { DEFAULT_SLOT } else { slot };
        let mut map = self.secrets.lock().unwrap();
        match clean_present(secret) {
            Some(v) => {
                map.insert(key.to_string(), v);
            }
            None => {
                map.remove(key);
            }
        }
        Ok(SecretBackend::Memory)
    }
}

type ShellReader = Box<dyn Fn() -> HashMap<String, String> + Send + Sync>;

/// Resolves AI API keys, provider configuration, and CLI binary paths from Settings
/// (OS keyring / fallback), process environment, and the user's login shell.
pub struct Credentials {
    saved: Arc<dyn SecretStore>,
    environment: Mutex<HashMap<String, String>>,
    read_shell: Option<ShellReader>,
    from_shell: Mutex<Option<HashMap<String, String>>>,
}

impl Credentials {
    pub fn new(saved: Arc<dyn SecretStore>) -> Self {
        Self {
            saved,
            environment: Mutex::new(std::env::vars().collect()),
            read_shell: Some(Box::new(read_login_shell)),
            from_shell: Mutex::new(None),
        }
    }

    pub fn with_sources(
        saved: Arc<dyn SecretStore>,
        environment: HashMap<String, String>,
        read_shell: Option<ShellReader>,
    ) -> Self {
        Self {
            saved,
            environment: Mutex::new(environment),
            read_shell,
            from_shell: Mutex::new(None),
        }
    }

    /// Resolves the custom/legacy key (with LunaRoute isolation).
    pub fn key(&self, luna_routes: bool) -> Option<FoundKey> {
        if let Some((value, backend)) = self.saved.read_slot(DEFAULT_SLOT) {
            return Some(FoundKey {
                value,
                source: source_from_backend(backend),
            });
        }

        let names: &[&str] = if luna_routes {
            &[KEY_NAMES[1], KEY_NAMES[0]]
        } else {
            &[KEY_NAMES[0]]
        };
        self.key_from_env_or_shell(names)
    }

    /// Resolves the API key for a specific provider (saved keyring slot -> env -> login shell).
    pub fn key_for_provider(&self, provider: ProviderId, luna_routes: bool) -> Option<FoundKey> {
        if provider == ProviderId::Custom {
            return self.key(luna_routes);
        }
        if let Some((value, backend)) = self.saved.read_slot(provider.as_str()) {
            return Some(FoundKey {
                value,
                source: source_from_backend(backend),
            });
        }
        let env_names = provider.key_env_vars();
        if env_names.is_empty() {
            return None;
        }
        self.key_from_env_or_shell(env_names)
    }

    /// Saves or clears a key for a specific provider slot.
    pub fn save_for_provider(
        &self,
        provider: ProviderId,
        key: Option<&str>,
    ) -> Result<SecretBackend, String> {
        let slot = if provider == ProviderId::Custom {
            DEFAULT_SLOT
        } else {
            provider.as_str()
        };
        self.saved.write_slot(slot, key)
    }

    /// Saves or clears the custom/legacy key.
    pub fn save(&self, key: Option<&str>) -> Result<SecretBackend, String> {
        self.saved.write_slot(DEFAULT_SLOT, key)
    }

    fn key_from_env_or_shell(&self, names: &[&str]) -> Option<FoundKey> {
        {
            let env = self.environment.lock().unwrap();
            if let Some(value) = first_present(names, &env) {
                return Some(FoundKey {
                    value,
                    source: KeySource::Environment,
                });
            }
        }
        let shell = self.shell_vars();
        if let Some(value) = first_present(names, &shell) {
            return Some(FoundKey {
                value,
                source: KeySource::LoginShell,
            });
        }
        None
    }

    pub fn address(&self) -> Option<String> {
        self.var_from_env_or_shell(&ADDRESS_NAMES)
    }

    pub fn lunaroute_address(&self) -> Option<String> {
        self.var_from_env_or_shell(&[ADDRESS_NAMES[1]])
    }

    pub fn model(&self) -> Option<String> {
        self.var_from_env_or_shell(&MODEL_NAMES)
    }

    pub fn format(&self) -> Option<String> {
        self.var_from_env_or_shell(&FORMAT_NAMES)
    }

    /// Returns a merged PATH suitable for spawning user-installed CLI tools from a GUI app
    /// bundle (process PATH + common shim/bin dirs + user's login shell PATH).
    pub fn effective_path(&self) -> String {
        fn push_path_str(dirs_list: &mut Vec<String>, raw: &str) {
            for part in std::env::split_paths(raw) {
                let s = part.to_string_lossy().to_string();
                if !s.is_empty() && !dirs_list.contains(&s) {
                    dirs_list.push(s);
                }
            }
        }

        let mut dirs_list: Vec<String> = Vec::new();

        if let Some(home) = dirs::home_dir() {
            for rel in [
                ".local/share/mise/shims",
                ".local/bin",
                ".npm-global/bin",
                ".volta/bin",
                ".asdf/shims",
                ".cargo/bin",
            ] {
                let p = home.join(rel);
                if p.is_dir() {
                    let s = p.to_string_lossy().to_string();
                    if !dirs_list.contains(&s) {
                        dirs_list.push(s);
                    }
                }
            }
        }
        for sys in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"] {
            if Path::new(sys).is_dir() && !dirs_list.iter().any(|d| d == sys) {
                dirs_list.push(sys.to_string());
            }
        }

        {
            let env = self.environment.lock().unwrap();
            if let Some(p) = env.get("PATH") {
                push_path_str(&mut dirs_list, p);
            }
        }
        let shell = self.shell_vars();
        if let Some(p) = shell.get("PATH") {
            push_path_str(&mut dirs_list, p);
        }

        std::env::join_paths(dirs_list.iter().map(PathBuf::from))
            .map(|os| os.to_string_lossy().to_string())
            .unwrap_or_default()
    }

    /// Resolves an executable binary (`claude`, `codex`, etc.) using the merged PATH.
    pub fn resolve_binary(&self, name: &str) -> Option<PathBuf> {
        let merged = self.effective_path();
        for dir in std::env::split_paths(&merged) {
            let candidate = dir.join(name);
            if is_executable_file(&candidate) {
                return Some(candidate);
            }
        }
        None
    }

    fn var_from_env_or_shell(&self, names: &[&str]) -> Option<String> {
        {
            let env = self.environment.lock().unwrap();
            if let Some(value) = first_present(names, &env) {
                return Some(value);
            }
        }
        let shell = self.shell_vars();
        first_present(names, &shell)
    }

    fn shell_vars(&self) -> HashMap<String, String> {
        let mut cache = self.from_shell.lock().unwrap();
        if let Some(existing) = cache.as_ref() {
            return existing.clone();
        }
        let loaded = self.read_shell.as_ref().map(|f| f()).unwrap_or_default();
        *cache = Some(loaded.clone());
        loaded
    }
}

fn source_from_backend(backend: SecretBackend) -> KeySource {
    match backend {
        SecretBackend::FileFallback => KeySource::SettingsFallback,
        SecretBackend::Keyring | SecretBackend::Memory => KeySource::Settings,
    }
}

#[cfg(unix)]
fn is_executable_file(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path)
        .map(|m| m.is_file() && (m.permissions().mode() & 0o111 != 0))
        .unwrap_or(false)
}

#[cfg(not(unix))]
fn is_executable_file(path: &Path) -> bool {
    path.is_file()
}

fn first_present(names: &[&str], values: &HashMap<String, String>) -> Option<String> {
    for name in names {
        if let Some(v) = values.get(*name).and_then(|s| clean_present(Some(s))) {
            return Some(v);
        }
    }
    None
}

fn clean_present(value: Option<&str>) -> Option<String> {
    let trimmed = value?.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Builds the shell snippet used to extract allowlisted environment variables cleanly.
pub fn build_shell_probe_script(shell_name: &str, names: &[&str]) -> String {
    let is_fish = shell_name == "fish";
    let guarded = matches!(shell_name, "zsh" | "bash" | "sh" | "dash" | "ksh");
    names
        .iter()
        .map(|name| {
            if is_fish {
                format!(
                    "if set -q {name}; set -l _pw (string join : -- ${name}); printf '\\036%s\\037%s\\036' {name} \"$_pw\"; end"
                )
            } else if guarded {
                format!("printf '\\036%s\\037%s\\036' {name} \"${{{name}-}}\"")
            } else {
                format!("printf '\\036%s\\037%s\\036' {name} \"${name}\"")
            }
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// Overlays non-empty entries from `overlay` onto `base` so a timed-out interactive shell
/// never discards values already loaded by the fast non-interactive login shell.
pub fn merge_shell_vars(base: &mut HashMap<String, String>, overlay: HashMap<String, String>) {
    for (k, v) in overlay {
        if !v.trim().is_empty() {
            base.insert(k, v);
        }
    }
}

fn run_shell_probe(
    shell: &str,
    args: &[&str],
    names: &[&str],
    timeout: Duration,
) -> HashMap<String, String> {
    let Ok(mut child) = Command::new(shell)
        .args(args)
        .env("TERM", "dumb")
        .env("ZSH_TMUX_AUTOSTART", "false")
        .env("DISABLE_AUTO_UPDATE", "true")
        .env("POWERLEVEL9K_INSTANT_PROMPT", "off")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
    else {
        return HashMap::new();
    };

    let Some(mut stdout) = child.stdout.take() else {
        let _ = child.kill();
        return HashMap::new();
    };

    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout.read_to_end(&mut buf);
        buf
    });

    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return HashMap::new();
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(_) => {
                let _ = child.kill();
                return HashMap::new();
            }
        }
    }

    let bytes = reader.join().unwrap_or_default();
    parse_shell_records(&String::from_utf8_lossy(&bytes), names)
}

/// Queries the user's login shell once so GUI-launched desktop apps pick up exports
/// and `PATH` from `~/.zprofile`, `~/.zshrc`, `~/.bash_profile`, `~/.bashrc`, or
/// `~/.config/fish/config.fish`. Runs a fast non-interactive login probe first so slow
/// interactive shell configs never discard login-profile exports.
fn read_login_shell() -> HashMap<String, String> {
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".to_string());
    let mut names: Vec<&str> = vec![
        KEY_NAMES[1],
        ADDRESS_NAMES[1],
        KEY_NAMES[0],
        ADDRESS_NAMES[0],
        MODEL_NAMES[0],
        FORMAT_NAMES[0],
    ];
    names.extend_from_slice(&EXTRA_SHELL_VARS);

    let shell_name = PathBuf::from(&shell)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string();
    let script = build_shell_probe_script(&shell_name, &names);

    let mut merged = run_shell_probe(&shell, &["-l", "-c", &script], &names, Duration::from_secs(2));

    // zsh and bash users commonly export API keys and version-manager PATHs in ~/.zshrc
    // or ~/.bashrc, which only run in interactive shells. Overlay them on top of the fast
    // login-profile baseline without letting a slow interactive rc lose the baseline.
    if matches!(shell_name.as_str(), "zsh" | "bash") {
        let interactive = run_shell_probe(
            &shell,
            &["-l", "-i", "-c", &script],
            &names,
            Duration::from_secs(4),
        );
        merge_shell_vars(&mut merged, interactive);
    }

    merged
}

pub fn parse_shell_records(output: &str, allowed: &[&str]) -> HashMap<String, String> {
    let mut found = HashMap::new();
    for record in output.split('\u{1e}') {
        if let Some((name, val)) = record.split_once('\u{1f}') {
            if allowed.contains(&name) {
                found.insert(name.to_string(), val.to_string());
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn resolves_key_precedence_and_lunaroute_isolation() {
        let mem = Arc::new(MemorySecretStore::default());
        let mut env = HashMap::new();
        env.insert("LUNAROUTE_API_KEY".into(), "lr-env-key".into());
        env.insert("PROOFWRITE_API_KEY".into(), "pw-env-key".into());

        let creds = Credentials::with_sources(mem.clone(), env, None);

        let lr = creds.key(true).unwrap();
        assert_eq!(lr.value, "lr-env-key");
        assert_eq!(lr.source, KeySource::Environment);

        let other = creds.key(false).unwrap();
        assert_eq!(other.value, "pw-env-key");
        assert_eq!(other.source, KeySource::Environment);

        creds.save(Some("  saved-key  ")).unwrap();
        let saved = creds.key(true).unwrap();
        assert_eq!(saved.value, "saved-key");
        assert_eq!(saved.source, KeySource::Settings);

        creds.save(None).unwrap();
        assert_eq!(creds.key(false).unwrap().value, "pw-env-key");
    }

    #[test]
    fn resolves_provider_specific_keys_and_env_vars() {
        let mem = Arc::new(MemorySecretStore::default());
        let mut env = HashMap::new();
        env.insert("ANTHROPIC_API_KEY".into(), "sk-ant-env".into());
        env.insert("OPENROUTER_API_KEY".into(), "sk-or-env".into());

        let creds = Credentials::with_sources(mem, env, None);
        assert_eq!(
            creds.key_for_provider(ProviderId::Anthropic, false).unwrap().value,
            "sk-ant-env"
        );
        assert_eq!(
            creds.key_for_provider(ProviderId::Openrouter, false).unwrap().value,
            "sk-or-env"
        );
        assert!(creds.key_for_provider(ProviderId::Openai, false).is_none());

        creds.save_for_provider(ProviderId::Openrouter, Some("sk-or-saved")).unwrap();
        assert_eq!(
            creds.key_for_provider(ProviderId::Openrouter, false).unwrap().value,
            "sk-or-saved"
        );
        // Other providers stay isolated.
        assert_eq!(
            creds.key_for_provider(ProviderId::Anthropic, false).unwrap().value,
            "sk-ant-env"
        );
    }

    #[test]
    fn lunaroute_only_key_is_never_sent_to_other_hosts() {
        let mem = Arc::new(MemorySecretStore::default());
        let mut env = HashMap::new();
        env.insert("LUNAROUTE_API_KEY".into(), "lr-only".into());

        let creds = Credentials::with_sources(mem, env, None);
        assert!(creds.key(false).is_none());
        assert_eq!(creds.key(true).unwrap().value, "lr-only");
    }

    #[test]
    fn falls_back_to_login_shell_and_caches() {
        let mem = Arc::new(MemorySecretStore::default());
        let calls = Arc::new(Mutex::new(0usize));
        let calls_clone = calls.clone();
        let creds = Credentials::with_sources(
            mem,
            HashMap::new(),
            Some(Box::new(move || {
                *calls_clone.lock().unwrap() += 1;
                let mut map = HashMap::new();
                map.insert("PROOFWRITE_API_KEY".into(), "shell-key".into());
                map.insert("PROOFWRITE_MODEL".into(), "claude-sonnet-4".into());
                map
            })),
        );

        let found = creds.key(false).unwrap();
        assert_eq!(found.value, "shell-key");
        assert_eq!(found.source, KeySource::LoginShell);
        assert_eq!(creds.model().as_deref(), Some("claude-sonnet-4"));
        assert_eq!(*calls.lock().unwrap(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn fallback_file_uses_0600_permissions() {
        use std::os::unix::fs::PermissionsExt;

        let dir = TempDir::new().unwrap();
        let store = Arc::new(FileFallbackSecretStore::new(dir.path().to_path_buf()));
        let creds = Credentials::with_sources(store, HashMap::new(), None);

        let backend = creds.save_for_provider(ProviderId::Openrouter, Some("secret-token")).unwrap();
        assert_eq!(backend, SecretBackend::FileFallback);

        let secret_file = dir.path().join("credentials-openrouter.secret");
        let mode = fs::metadata(&secret_file).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);

        let found = creds.key_for_provider(ProviderId::Openrouter, false).unwrap();
        assert_eq!(found.value, "secret-token");
        assert_eq!(found.source, KeySource::SettingsFallback);

        creds.save_for_provider(ProviderId::Openrouter, None).unwrap();
        assert!(!secret_file.exists());
    }

    #[test]
    fn parses_shell_output_ignoring_profile_noise() {
        let noisy = "Welcome to zsh!\n\u{1e}PROOFWRITE_API_KEY\u{1f}abc=123\u{1e}noise\u{1e}PROOFWRITE_MODEL\u{1f}gpt-5\u{1e}OTHER\u{1f}ignored\u{1e}";
        let parsed = parse_shell_records(noisy, &["PROOFWRITE_API_KEY", "PROOFWRITE_MODEL"]);
        assert_eq!(parsed.get("PROOFWRITE_API_KEY").map(String::as_str), Some("abc=123"));
        assert_eq!(parsed.get("PROOFWRITE_MODEL").map(String::as_str), Some("gpt-5"));
        assert!(!parsed.contains_key("OTHER"));
    }

    #[test]
    fn builds_fish_colon_joined_and_posix_guarded_probe_scripts() {
        let fish = build_shell_probe_script("fish", &["PATH", "OPENAI_API_KEY"]);
        assert!(fish.contains("string join : -- $PATH"));
        assert!(fish.contains("if set -q OPENAI_API_KEY"));
        assert!(!fish.contains("${PATH-}"));

        let zsh = build_shell_probe_script("zsh", &["PATH", "OPENAI_API_KEY"]);
        assert!(zsh.contains("\"${PATH-}\""));
        assert!(zsh.contains("\"${OPENAI_API_KEY-}\""));
    }

    #[test]
    fn merges_interactive_shell_vars_without_clobbering_baseline_with_empties() {
        let mut base = HashMap::new();
        base.insert("PATH".into(), "/opt/homebrew/bin:/usr/bin".into());
        base.insert("OPENAI_API_KEY".into(), "sk-login".into());

        let mut overlay = HashMap::new();
        overlay.insert("PATH".into(), "   ".into());
        overlay.insert("OPENAI_API_KEY".into(), "sk-interactive".into());
        overlay.insert("ANTHROPIC_API_KEY".into(), "sk-ant".into());

        merge_shell_vars(&mut base, overlay);
        assert_eq!(base.get("PATH").map(String::as_str), Some("/opt/homebrew/bin:/usr/bin"));
        assert_eq!(base.get("OPENAI_API_KEY").map(String::as_str), Some("sk-interactive"));
        assert_eq!(base.get("ANTHROPIC_API_KEY").map(String::as_str), Some("sk-ant"));
    }
}
