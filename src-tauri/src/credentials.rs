use crate::files::atomic_write_bytes;
use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const KEY_NAMES: [&str; 2] = ["WRITEON_API_KEY", "LUNAROUTE_API_KEY"];
pub const ADDRESS_NAMES: [&str; 2] = ["WRITEON_BASE_URL", "LUNAROUTE_BASE_URL"];
pub const MODEL_NAMES: [&str; 1] = ["WRITEON_MODEL"];
pub const FORMAT_NAMES: [&str; 1] = ["WRITEON_API_FORMAT"];

const KEYRING_SERVICE: &str = "com.writeon.desktop";
const KEYRING_ACCOUNT: &str = "ai-api-key";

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
    fn read(&self) -> Option<(String, SecretBackend)>;
    fn write(&self, secret: Option<&str>) -> Result<SecretBackend, String>;
}

/// OS keyring store (macOS Keychain / Linux Secret Service) with a graceful `0600` local
/// file fallback when no Secret Service daemon is available (e.g., minimal Linux setups).
pub struct OsSecretStore {
    service: String,
    account: String,
    fallback_path: PathBuf,
}

impl OsSecretStore {
    pub fn new() -> Self {
        let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
        Self {
            service: KEYRING_SERVICE.to_string(),
            account: KEYRING_ACCOUNT.to_string(),
            fallback_path: base.join("write-on").join("credentials.secret"),
        }
    }

    fn read_fallback(&self) -> Option<String> {
        let raw = fs::read_to_string(&self.fallback_path).ok()?;
        clean_present(Some(&raw))
    }

    fn write_fallback(&self, secret: Option<&str>) -> Result<(), String> {
        match secret {
            Some(value) => atomic_write_bytes(&self.fallback_path, value.as_bytes(), Some(0o600))
                .map_err(|e| format!("could not save fallback credential file: {e}")),
            None => {
                let _ = fs::remove_file(&self.fallback_path);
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
    fn read(&self) -> Option<(String, SecretBackend)> {
        if let Ok(entry) = keyring::Entry::new(&self.service, &self.account) {
            match entry.get_password() {
                Ok(secret) => {
                    if let Some(clean) = clean_present(Some(&secret)) {
                        return Some((clean, SecretBackend::Keyring));
                    }
                }
                Err(keyring::Error::NoEntry) => {
                    // Check fallback file in case it was written while secret daemon was down.
                }
                Err(_) => {
                    // Secret service unavailable or locked; try fallback file below.
                }
            }
        }
        self.read_fallback()
            .map(|secret| (secret, SecretBackend::FileFallback))
    }

    fn write(&self, secret: Option<&str>) -> Result<SecretBackend, String> {
        let cleaned = clean_present(secret);
        match cleaned {
            None => {
                if let Ok(entry) = keyring::Entry::new(&self.service, &self.account) {
                    let _ = entry.delete_credential();
                }
                self.write_fallback(None)?;
                Ok(SecretBackend::Keyring)
            }
            Some(value) => {
                if let Ok(entry) = keyring::Entry::new(&self.service, &self.account) {
                    if entry.set_password(&value).is_ok() {
                        // Remove any stale fallback file now that the OS keyring holds the key.
                        let _ = self.write_fallback(None);
                        return Ok(SecretBackend::Keyring);
                    }
                }
                // Graceful fallback (primarily Linux without a running Secret Service daemon).
                self.write_fallback(Some(&value))?;
                Ok(SecretBackend::FileFallback)
            }
        }
    }
}

/// Pure file-backed secret store (`0600`) for testing fallback behavior deterministically.
#[cfg(test)]
pub struct FileFallbackSecretStore {
    path: PathBuf,
}

#[cfg(test)]
impl FileFallbackSecretStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }
}

#[cfg(test)]
impl SecretStore for FileFallbackSecretStore {
    fn read(&self) -> Option<(String, SecretBackend)> {
        let raw = fs::read_to_string(&self.path).ok()?;
        clean_present(Some(&raw)).map(|v| (v, SecretBackend::FileFallback))
    }

    fn write(&self, secret: Option<&str>) -> Result<SecretBackend, String> {
        match clean_present(secret) {
            Some(value) => {
                atomic_write_bytes(&self.path, value.as_bytes(), Some(0o600))
                    .map_err(|e| e.to_string())?;
                Ok(SecretBackend::FileFallback)
            }
            None => {
                let _ = fs::remove_file(&self.path);
                Ok(SecretBackend::FileFallback)
            }
        }
    }
}

/// In-memory secret store for unit tests.
#[derive(Default)]
pub struct MemorySecretStore {
    secret: Mutex<Option<String>>,
}

impl SecretStore for MemorySecretStore {
    fn read(&self) -> Option<(String, SecretBackend)> {
        self.secret
            .lock()
            .unwrap()
            .clone()
            .map(|v| (v, SecretBackend::Memory))
    }

    fn write(&self, secret: Option<&str>) -> Result<SecretBackend, String> {
        *self.secret.lock().unwrap() = clean_present(secret);
        Ok(SecretBackend::Memory)
    }
}

type ShellReader = Box<dyn Fn() -> HashMap<String, String> + Send + Sync>;

/// Resolves AI API keys and endpoint configuration from Settings (OS keyring / fallback),
/// process environment, and the user's login shell.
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

    /// Resolves the key to use for this request.
    ///
    /// A key under `LUNAROUTE_API_KEY` is only offered when `luna_routes` is true, and takes
    /// priority over `WRITEON_API_KEY` in the environment/shell for LunaRoute endpoints.
    pub fn key(&self, luna_routes: bool) -> Option<FoundKey> {
        if let Some((value, backend)) = self.saved.read() {
            let source = match backend {
                SecretBackend::FileFallback => KeySource::SettingsFallback,
                SecretBackend::Keyring | SecretBackend::Memory => KeySource::Settings,
            };
            return Some(FoundKey { value, source });
        }

        let names: &[&str] = if luna_routes {
            &[KEY_NAMES[1], KEY_NAMES[0]]
        } else {
            &[KEY_NAMES[0]]
        };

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
        {
            let env = self.environment.lock().unwrap();
            if let Some(value) = first_present(&ADDRESS_NAMES, &env) {
                return Some(value);
            }
        }
        let shell = self.shell_vars();
        first_present(&ADDRESS_NAMES, &shell)
    }

    pub fn lunaroute_address(&self) -> Option<String> {
        let names = [ADDRESS_NAMES[1]];
        {
            let env = self.environment.lock().unwrap();
            if let Some(value) = first_present(&names, &env) {
                return Some(value);
            }
        }
        let shell = self.shell_vars();
        first_present(&names, &shell)
    }

    pub fn model(&self) -> Option<String> {
        {
            let env = self.environment.lock().unwrap();
            if let Some(value) = first_present(&MODEL_NAMES, &env) {
                return Some(value);
            }
        }
        let shell = self.shell_vars();
        first_present(&MODEL_NAMES, &shell)
    }

    pub fn format(&self) -> Option<String> {
        {
            let env = self.environment.lock().unwrap();
            if let Some(value) = first_present(&FORMAT_NAMES, &env) {
                return Some(value);
            }
        }
        let shell = self.shell_vars();
        first_present(&FORMAT_NAMES, &shell)
    }

    /// Saves a key typed into Settings, or forgets it when `None`.
    pub fn save(&self, key: Option<&str>) -> Result<SecretBackend, String> {
        self.saved.write(key)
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

/// Queries the user's login shell once so GUI-launched desktop apps still pick up exports
/// from `~/.zshrc`, `~/.bash_profile`, `~/.bashrc`, etc. Gives up after 5 seconds.
fn read_login_shell() -> HashMap<String, String> {
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".to_string());
    let names = [
        KEY_NAMES[1],
        ADDRESS_NAMES[1],
        KEY_NAMES[0],
        ADDRESS_NAMES[0],
        MODEL_NAMES[0],
        FORMAT_NAMES[0],
    ];
    let shell_name = PathBuf::from(&shell)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string();
    let guarded = matches!(shell_name.as_str(), "zsh" | "bash" | "sh" | "dash" | "ksh");
    let script = names
        .iter()
        .map(|name| {
            if guarded {
                format!("printf '\\036%s\\037%s\\036' {name} \"${{{name}-}}\"")
            } else {
                format!("printf '\\036%s\\037%s\\036' {name} \"${name}\"")
            }
        })
        .collect::<Vec<_>>()
        .join("; ");

    let Ok(mut child) = Command::new(&shell)
        .args(["-l", "-i", "-c", &script])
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

    let deadline = Instant::now() + Duration::from_secs(5);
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
    parse_shell_records(&String::from_utf8_lossy(&bytes), &names)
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
        env.insert("WRITEON_API_KEY".into(), "wo-env-key".into());

        let creds = Credentials::with_sources(mem.clone(), env, None);

        // LunaRoute prefers LUNAROUTE_API_KEY.
        let lr = creds.key(true).unwrap();
        assert_eq!(lr.value, "lr-env-key");
        assert_eq!(lr.source, KeySource::Environment);

        // Non-LunaRoute uses WRITEON_API_KEY, never LUNAROUTE_API_KEY.
        let other = creds.key(false).unwrap();
        assert_eq!(other.value, "wo-env-key");
        assert_eq!(other.source, KeySource::Environment);

        // Settings saved key overrides environment for both.
        creds.save(Some("  saved-key  ")).unwrap();
        let saved = creds.key(true).unwrap();
        assert_eq!(saved.value, "saved-key");
        assert_eq!(saved.source, KeySource::Settings);

        creds.save(None).unwrap();
        assert_eq!(creds.key(false).unwrap().value, "wo-env-key");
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
                map.insert("WRITEON_API_KEY".into(), "shell-key".into());
                map.insert("WRITEON_MODEL".into(), "claude-sonnet-4".into());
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
        let secret_file = dir.path().join("credentials.secret");
        let store = Arc::new(FileFallbackSecretStore::new(secret_file.clone()));
        let creds = Credentials::with_sources(store, HashMap::new(), None);

        let backend = creds.save(Some("secret-token")).unwrap();
        assert_eq!(backend, SecretBackend::FileFallback);

        let mode = fs::metadata(&secret_file).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);

        let found = creds.key(false).unwrap();
        assert_eq!(found.value, "secret-token");
        assert_eq!(found.source, KeySource::SettingsFallback);

        creds.save(None).unwrap();
        assert!(!secret_file.exists());
    }

    #[test]
    fn parses_shell_output_ignoring_profile_noise() {
        let noisy = "Welcome to zsh!\n\u{1e}WRITEON_API_KEY\u{1f}abc=123\u{1e}noise\u{1e}WRITEON_MODEL\u{1f}gpt-5\u{1e}OTHER\u{1f}ignored\u{1e}";
        let parsed = parse_shell_records(noisy, &["WRITEON_API_KEY", "WRITEON_MODEL"]);
        assert_eq!(parsed.get("WRITEON_API_KEY").map(String::as_str), Some("abc=123"));
        assert_eq!(parsed.get("WRITEON_MODEL").map(String::as_str), Some("gpt-5"));
        assert!(!parsed.contains_key("OTHER"));
    }
}
