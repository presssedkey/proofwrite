use crate::files::atomic_write_bytes;
use crate::providers::ProviderId;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const MAX_RECENTS: usize = 12;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct SettingsData {
    #[serde(default)]
    interface: HashMap<String, Value>,
    #[serde(default)]
    welcomed: bool,
    #[serde(default)]
    ai_provider: Option<String>,
    #[serde(default)]
    ai_models: HashMap<String, String>,
    #[serde(default)]
    ai_address: Option<String>,
    #[serde(default)]
    ai_model: Option<String>,
    #[serde(default)]
    ai_format: Option<String>,
    #[serde(default)]
    recents: Vec<String>,
    #[serde(default)]
    open_files: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    window_size: Option<(f64, f64)>,
}

/// Persistent non-secret application settings stored locally as JSON.
pub struct AppSettings {
    path: Option<PathBuf>,
    data: Mutex<SettingsData>,
}

impl AppSettings {
    pub fn load(path: PathBuf) -> Self {
        let data = fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<SettingsData>(&bytes).ok())
            .unwrap_or_default();
        Self {
            path: Some(path),
            data: Mutex::new(data),
        }
    }

    pub fn default_settings() -> Self {
        let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
        Self::load(base.join("proofwrite").join("settings.json"))
    }

    /// In-memory store for isolated tests.
    pub fn in_memory() -> Self {
        Self {
            path: None,
            data: Mutex::new(SettingsData::default()),
        }
    }

    fn persist(&self, data: &SettingsData) {
        let Some(path) = &self.path else { return };
        if let Ok(bytes) = serde_json::to_vec_pretty(data) {
            if let Err(err) = atomic_write_bytes(path, &bytes, None) {
                eprintln!("[shell] could not save settings: {err}");
            }
        }
    }

    pub fn interface(&self) -> HashMap<String, Value> {
        self.data.lock().unwrap().interface.clone()
    }

    /// Merges `changes` into the interface settings, keeping only booleans, numbers, and strings.
    pub fn update_interface(&self, changes: HashMap<String, Value>) {
        let mut data = self.data.lock().unwrap();
        for (k, v) in changes {
            if v.is_boolean() || v.is_number() || v.is_string() {
                data.interface.insert(k, v);
            }
        }
        self.persist(&data);
    }

    pub fn sound_enabled(&self) -> bool {
        self.data
            .lock()
            .unwrap()
            .interface
            .get("sound")
            .and_then(|v| v.as_bool())
            .unwrap_or(true)
    }

    pub fn omarchy_theme_enabled(&self) -> bool {
        self.data
            .lock()
            .unwrap()
            .interface
            .get("omarchyTheme")
            .and_then(|v| v.as_bool())
            .unwrap_or(true)
    }

    pub fn text_size(&self) -> f64 {
        self.data
            .lock()
            .unwrap()
            .interface
            .get("textSize")
            .and_then(|v| v.as_f64())
            .filter(|v| v.is_finite())
            .map(|v| v.clamp(14.0, 32.0))
            .unwrap_or(20.0)
    }

    pub fn welcomed(&self) -> bool {
        self.data.lock().unwrap().welcomed
    }

    pub fn set_welcomed(&self, value: bool) {
        let mut data = self.data.lock().unwrap();
        data.welcomed = value;
        self.persist(&data);
    }

    pub fn ai_provider(&self) -> ProviderId {
        let data = self.data.lock().unwrap();
        if let Some(id) = ProviderId::from_str_opt(data.ai_provider.as_deref()) {
            return id;
        }
        // Preserve legacy behavior if a user previously configured a custom address.
        if data.ai_address.is_some() {
            return ProviderId::Custom;
        }
        ProviderId::Auto
    }

    pub fn set_ai_provider(&self, provider: ProviderId) {
        let mut data = self.data.lock().unwrap();
        data.ai_provider = Some(provider.as_str().to_string());
        self.persist(&data);
    }

    pub fn ai_model_for(&self, provider: ProviderId) -> Option<String> {
        let data = self.data.lock().unwrap();
        if let Some(m) = data.ai_models.get(provider.as_str()).and_then(|v| clean_text(Some(v))) {
            return Some(m);
        }
        if provider == ProviderId::Custom {
            return clean_text(data.ai_model.as_deref());
        }
        None
    }

    pub fn set_ai_model_for(&self, provider: ProviderId, value: Option<&str>) {
        let mut data = self.data.lock().unwrap();
        let cleaned = clean_text(value);
        match cleaned.clone() {
            Some(v) => {
                data.ai_models.insert(provider.as_str().to_string(), v);
            }
            None => {
                data.ai_models.remove(provider.as_str());
            }
        }
        if provider == ProviderId::Custom {
            data.ai_model = cleaned;
        }
        self.persist(&data);
    }

    pub fn ai_address(&self) -> Option<String> {
        self.data.lock().unwrap().ai_address.clone()
    }

    pub fn set_ai_address(&self, value: Option<&str>) {
        let mut data = self.data.lock().unwrap();
        data.ai_address = clean_text(value);
        self.persist(&data);
    }

    pub fn ai_model(&self) -> Option<String> {
        self.data.lock().unwrap().ai_model.clone()
    }

    pub fn set_ai_model(&self, value: Option<&str>) {
        let mut data = self.data.lock().unwrap();
        data.ai_model = clean_text(value);
        self.persist(&data);
    }

    pub fn ai_format(&self) -> Option<String> {
        self.data.lock().unwrap().ai_format.clone()
    }

    pub fn set_ai_format(&self, value: Option<&str>) {
        let mut data = self.data.lock().unwrap();
        data.ai_format = clean_text(value);
        self.persist(&data);
    }

    pub fn recents(&self) -> Vec<PathBuf> {
        self.data
            .lock()
            .unwrap()
            .recents
            .iter()
            .map(PathBuf::from)
            .collect()
    }

    pub fn note_recent(&self, path: &Path) {
        let text = path.to_string_lossy().to_string();
        if text.is_empty() {
            return;
        }
        let mut data = self.data.lock().unwrap();
        data.recents.retain(|item| item != &text);
        data.recents.insert(0, text);
        data.recents.truncate(MAX_RECENTS);
        self.persist(&data);
    }

    pub fn clear_recents(&self) {
        let mut data = self.data.lock().unwrap();
        data.recents.clear();
        self.persist(&data);
    }

    pub fn open_files(&self) -> Vec<PathBuf> {
        self.data
            .lock()
            .unwrap()
            .open_files
            .iter()
            .map(PathBuf::from)
            .collect()
    }

    pub fn set_open_files(&self, paths: &[PathBuf]) {
        let mut next = Vec::new();
        for path in paths {
            let text = path.to_string_lossy().to_string();
            if !text.is_empty() && !next.contains(&text) {
                next.push(text);
            }
        }
        let mut data = self.data.lock().unwrap();
        if data.open_files == next {
            return;
        }
        data.open_files = next;
        self.persist(&data);
    }

    pub fn window_size(&self) -> Option<(f64, f64)> {
        self.data
            .lock()
            .unwrap()
            .window_size
            .and_then(|(w, h)| clamp_window_size(w, h))
    }

    pub fn set_window_size(&self, width: f64, height: f64) {
        let Some(clamped) = clamp_window_size(width, height) else {
            return;
        };
        let mut data = self.data.lock().unwrap();
        if let Some((prev_w, prev_h)) = data.window_size {
            if (prev_w - clamped.0).abs() < 1.0 && (prev_h - clamped.1).abs() < 1.0 {
                return;
            }
        }
        data.window_size = Some(clamped);
        self.persist(&data);
    }
}

fn clamp_window_size(width: f64, height: f64) -> Option<(f64, f64)> {
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        return None;
    }
    Some((
        width.clamp(420.0, 3840.0).round(),
        height.clamp(480.0, 2160.0).round(),
    ))
}

fn clean_text(value: Option<&str>) -> Option<String> {
    let trimmed = value?.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tempfile::TempDir;

    #[test]
    fn persists_settings_and_filters_interface_values() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("settings.json");

        let s = AppSettings::load(file.clone());
        s.set_welcomed(true);
        s.set_ai_provider(ProviderId::Openrouter);
        s.set_ai_model_for(ProviderId::Openrouter, Some("anthropic/claude-sonnet-4.5"));
        s.set_ai_address(Some("  https://api.example.com/v1  "));
        s.set_ai_model(Some("   "));
        s.set_ai_format(Some("anthropic"));

        let mut patch = HashMap::new();
        patch.insert("read".into(), json!(true));
        patch.insert("sound".into(), json!(false));
        patch.insert("nested".into(), json!({"ignored": 1}));
        s.update_interface(patch);

        let reloaded = AppSettings::load(file);
        assert!(reloaded.welcomed());
        assert_eq!(reloaded.ai_provider(), ProviderId::Openrouter);
        assert_eq!(
            reloaded.ai_model_for(ProviderId::Openrouter).as_deref(),
            Some("anthropic/claude-sonnet-4.5")
        );
        assert_eq!(
            reloaded.ai_address().as_deref(),
            Some("https://api.example.com/v1")
        );
        assert_eq!(reloaded.ai_model(), None);
        assert_eq!(reloaded.ai_format().as_deref(), Some("anthropic"));
        assert!(!reloaded.sound_enabled());
        assert!(reloaded.omarchy_theme_enabled());
        assert_eq!(reloaded.interface().get("read"), Some(&json!(true)));
        assert!(!reloaded.interface().contains_key("nested"));

        let mut opt_out = HashMap::new();
        opt_out.insert("omarchyTheme".into(), json!(false));
        reloaded.update_interface(opt_out);
        assert!(!reloaded.omarchy_theme_enabled());
    }

    #[test]
    fn manages_recent_files_with_dedup_and_limit() {
        let s = AppSettings::in_memory();
        for i in 0..15 {
            s.note_recent(Path::new(&format!("/tmp/file-{i}.md")));
        }
        assert_eq!(s.recents().len(), MAX_RECENTS);
        assert_eq!(s.recents()[0], PathBuf::from("/tmp/file-14.md"));

        s.note_recent(Path::new("/tmp/file-10.md"));
        assert_eq!(s.recents()[0], PathBuf::from("/tmp/file-10.md"));
        assert_eq!(s.recents().len(), MAX_RECENTS);

        s.clear_recents();
        assert!(s.recents().is_empty());
    }

    #[test]
    fn persists_open_files_with_dedup_and_order() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("settings.json");

        let s = AppSettings::load(file.clone());
        s.set_open_files(&[
            PathBuf::from("/tmp/first.md"),
            PathBuf::from("/tmp/second.md"),
            PathBuf::from("/tmp/first.md"),
        ]);

        let reloaded = AppSettings::load(file);
        assert_eq!(
            reloaded.open_files(),
            vec![PathBuf::from("/tmp/first.md"), PathBuf::from("/tmp/second.md")]
        );
    }

    #[test]
    fn persists_and_clamps_window_size() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("settings.json");

        let s = AppSettings::load(file.clone());
        assert_eq!(s.window_size(), None);

        s.set_window_size(f64::NAN, 800.0);
        assert_eq!(s.window_size(), None);

        s.set_window_size(200.0, 9999.0);
        assert_eq!(s.window_size(), Some((420.0, 2160.0)));

        s.set_window_size(1440.4, 920.6);
        let reloaded = AppSettings::load(file);
        assert_eq!(reloaded.window_size(), Some((1440.0, 921.0)));
    }
}
