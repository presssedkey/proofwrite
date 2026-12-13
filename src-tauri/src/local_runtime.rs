use futures_util::StreamExt;
use reqwest::header::RANGE;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::{Duration, Instant};
use tokio::process::{Child, Command};
use tokio::sync::Mutex as AsyncMutex;
use tokio::task::JoinHandle;

const IDLE_SHUTDOWN_SECS: u64 = 10 * 60;
const IDLE_CHECK_SECS: u64 = 30;
const HEALTH_POLL_INTERVAL_MS: u64 = 150;
const HEALTH_TIMEOUT_SECS: u64 = 60;
const PROGRESS_EMIT_INTERVAL_MS: u64 = 120;
const CONTEXT_TOKENS: &str = "8192";

pub const TIER_STANDARD: &str = "standard";
pub const TIER_THOROUGH: &str = "thorough";

/// Specification for one built-in offline model tier.
#[derive(Debug, Clone)]
pub struct BuiltinModelSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub model_name: &'static str,
    pub tagline: &'static str,
    pub filename: &'static str,
    pub url: &'static str,
    pub size_bytes: u64,
    pub ram_estimate_gb: u32,
    pub sha256: &'static str,
}

pub fn default_catalog() -> Vec<BuiltinModelSpec> {
    vec![
        BuiltinModelSpec {
            id: TIER_STANDARD,
            name: "Standard",
            model_name: "Qwen3.5 4B",
            tagline: "Fast, works on most machines",
            filename: "Qwen3.5-4B-Q4_K_M.gguf",
            url: "https://huggingface.co/unsloth/Qwen3.5-4B-GGUF/resolve/main/Qwen3.5-4B-Q4_K_M.gguf",
            size_bytes: 2_740_937_888,
            ram_estimate_gb: 4,
            sha256: "00fe7986ff5f6b463e62455821146049db6f9313603938a70800d1fb69ef11a4",
        },
        BuiltinModelSpec {
            id: TIER_THOROUGH,
            name: "Thorough",
            model_name: "Qwen3.5 9B",
            tagline: "Stronger edits and trims",
            filename: "Qwen3.5-9B-Q4_K_M.gguf",
            url: "https://huggingface.co/unsloth/Qwen3.5-9B-GGUF/resolve/main/Qwen3.5-9B-Q4_K_M.gguf",
            size_bytes: 5_680_522_464,
            ram_estimate_gb: 8,
            sha256: "03b74727a860a56338e042c4420bb3f04b2fec5734175f4cb9fa853daf52b7e8",
        },
    ]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HardwareProfile {
    pub total_ram_bytes: u64,
    pub total_ram_gb: u32,
    pub is_macos: bool,
    pub is_apple_silicon: bool,
}

impl HardwareProfile {
    pub fn detect() -> Self {
        let total_ram_bytes = detect_total_ram_bytes();
        let is_macos = cfg!(target_os = "macos");
        let is_apple_silicon = cfg!(all(target_os = "macos", target_arch = "aarch64"));
        Self::from_raw(total_ram_bytes, is_macos, is_apple_silicon)
    }

    pub fn from_raw(total_ram_bytes: u64, is_macos: bool, is_apple_silicon: bool) -> Self {
        let total_ram_gb = bytes_to_gb_rounded(total_ram_bytes);
        Self {
            total_ram_bytes,
            total_ram_gb,
            is_macos,
            is_apple_silicon,
        }
    }

    pub fn machine_noun(self) -> &'static str {
        if self.is_macos {
            "this Mac"
        } else {
            "this computer"
        }
    }

    pub fn is_intel_mac(self) -> bool {
        self.is_macos && !self.is_apple_silicon
    }

    /// Picks the default built-in model tier based on available RAM and architecture.
    ///
    /// Recommends Thorough (9B, ~7.5 GB RAM with 8K context) only when the machine has
    /// at least 24 GB of RAM and is not an Intel Mac, keeping 8–16 GB laptops snappy
    /// without swap pressure.
    pub fn recommended_tier_id(self) -> &'static str {
        if self.total_ram_gb >= 24 && !self.is_intel_mac() {
            TIER_THOROUGH
        } else {
            TIER_STANDARD
        }
    }

    pub fn fit_note_for(self, tier_id: &str) -> Option<String> {
        if tier_id == self.recommended_tier_id() {
            return Some(format!("Recommended for {}", self.machine_noun()));
        }
        match tier_id {
            TIER_THOROUGH => {
                if self.is_intel_mac() {
                    Some("May be slow on Intel Macs".into())
                } else if self.total_ram_gb > 0 && self.total_ram_gb < 16 {
                    Some("Needs 16 GB+ RAM".into())
                } else if self.total_ram_gb > 0 && self.total_ram_gb < 24 {
                    Some("Uses ~7.5 GB RAM".into())
                } else {
                    None
                }
            }
            TIER_STANDARD => Some("Faster, lighter on memory".into()),
            _ => None,
        }
    }
}

fn bytes_to_gb_rounded(bytes: u64) -> u32 {
    if bytes == 0 {
        return 0;
    }
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    (bytes as f64 / GIB).round() as u32
}

#[cfg(target_os = "macos")]
fn detect_total_ram_bytes() -> u64 {
    std::process::Command::new("sysctl")
        .args(["-n", "hw.memsize"])
        .output()
        .ok()
        .filter(|out| out.status.success())
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .and_then(|s| s.trim().parse::<u64>().ok())
        .unwrap_or(0)
}

#[cfg(target_os = "linux")]
fn detect_total_ram_bytes() -> u64 {
    fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|text| parse_proc_meminfo_bytes(&text))
        .unwrap_or(0)
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn detect_total_ram_bytes() -> u64 {
    0
}

pub fn parse_proc_meminfo_bytes(meminfo: &str) -> Option<u64> {
    for line in meminfo.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            let kb: u64 = rest.split_whitespace().next()?.parse().ok()?;
            return Some(kb.saturating_mul(1024));
        }
    }
    None
}

/// Snapshot of one built-in tier sent to the Settings UI.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalModelTierStatus {
    pub id: String,
    pub name: String,
    pub model_name: String,
    pub tagline: String,
    pub size_bytes: u64,
    pub size_label: String,
    pub installed: bool,
    pub partial_bytes: u64,
    pub recommended: bool,
    pub fit_note: Option<String>,
    pub downloading: bool,
    pub running: bool,
}

/// Snapshot of the entire built-in local AI subsystem sent to Settings.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuiltinStatusSnapshot {
    pub runtime_available: bool,
    pub machine_noun: String,
    pub total_ram_gb: u32,
    pub recommended_tier_id: String,
    pub active_download_id: Option<String>,
    pub tiers: Vec<LocalModelTierStatus>,
}

/// Progress event emitted to the Settings window while downloading or verifying a model.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalDownloadProgress {
    pub model_id: String,
    pub stage: String,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub message: Option<String>,
}

struct ActiveDownload {
    model_id: String,
    cancel: Arc<AtomicBool>,
}

struct RunningServer {
    model_id: String,
    port: u16,
    child: Child,
    last_used: Arc<StdMutex<Instant>>,
    idle_task: JoinHandle<()>,
}

/// Manages local GGUF model downloads and the on-demand `proofwrite-llama-server` sidecar.
pub struct LocalRuntime {
    models_dir: PathBuf,
    catalog: Vec<BuiltinModelSpec>,
    hardware: HardwareProfile,
    server_binary_override: Option<PathBuf>,
    idle_timeout: Duration,
    http: reqwest::Client,
    health_http: reqwest::Client,
    active_download: StdMutex<Option<ActiveDownload>>,
    server: Arc<AsyncMutex<Option<RunningServer>>>,
}

impl LocalRuntime {
    pub fn default_runtime() -> Self {
        let base = dirs::data_local_dir()
            .or_else(dirs::config_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        Self::new(base.join("proofwrite").join("models"))
    }

    pub fn new(models_dir: PathBuf) -> Self {
        Self::with_config(
            models_dir,
            default_catalog(),
            HardwareProfile::detect(),
            None,
            Duration::from_secs(IDLE_SHUTDOWN_SECS),
        )
    }

    pub fn with_config(
        models_dir: PathBuf,
        catalog: Vec<BuiltinModelSpec>,
        hardware: HardwareProfile,
        server_binary_override: Option<PathBuf>,
        idle_timeout: Duration,
    ) -> Self {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(20))
            .user_agent(concat!("Proofwrite/", env!("CARGO_PKG_VERSION")))
            .build()
            .expect("reqwest download client");
        let health_http = reqwest::Client::builder()
            .connect_timeout(Duration::from_millis(500))
            .timeout(Duration::from_secs(2))
            .build()
            .expect("reqwest health client");
        Self {
            models_dir,
            catalog,
            hardware,
            server_binary_override,
            idle_timeout,
            http,
            health_http,
            active_download: StdMutex::new(None),
            server: Arc::new(AsyncMutex::new(None)),
        }
    }

    pub fn hardware(&self) -> HardwareProfile {
        self.hardware
    }

    pub fn recommended_tier_id(&self) -> &'static str {
        self.hardware.recommended_tier_id()
    }

    pub fn spec(&self, id: &str) -> Option<&BuiltinModelSpec> {
        self.catalog.iter().find(|spec| spec.id == id)
    }

    pub fn model_path(&self, spec: &BuiltinModelSpec) -> PathBuf {
        self.models_dir.join(spec.filename)
    }

    pub fn part_path(&self, spec: &BuiltinModelSpec) -> PathBuf {
        self.models_dir.join(format!("{}.part", spec.filename))
    }

    pub fn is_model_installed(&self, id: &str) -> bool {
        let Some(spec) = self.spec(id) else {
            return false;
        };
        let path = self.model_path(spec);
        fs::metadata(&path).map(|m| m.is_file() && m.len() > 0).unwrap_or(false)
    }

    pub fn installed_tier_ids(&self) -> Vec<String> {
        self.catalog
            .iter()
            .filter(|spec| self.is_model_installed(spec.id))
            .map(|spec| spec.id.to_string())
            .collect()
    }

    pub fn first_installed_tier_id(&self) -> Option<String> {
        let rec = self.recommended_tier_id();
        if self.is_model_installed(rec) {
            return Some(rec.to_string());
        }
        self.installed_tier_ids().into_iter().next()
    }

    pub fn find_server_binary(&self) -> Option<PathBuf> {
        if let Some(path) = &self.server_binary_override {
            return is_executable_file(path).then(|| path.clone());
        }
        find_bundled_or_path_server()
    }

    pub fn runtime_available(&self) -> bool {
        self.find_server_binary().is_some()
    }

    pub fn is_ready(&self) -> bool {
        self.runtime_available() && !self.installed_tier_ids().is_empty()
    }

    pub fn display_label_for(&self, id: &str) -> String {
        if let Some(spec) = self.spec(id) {
            format!("{} ({})", spec.name, spec.model_name)
        } else {
            id.to_string()
        }
    }

    pub fn status_snapshot(&self) -> BuiltinStatusSnapshot {
        let active_download_id = self
            .active_download
            .lock()
            .unwrap()
            .as_ref()
            .map(|d| d.model_id.clone());

        let running_id = self
            .server
            .try_lock()
            .ok()
            .and_then(|guard| guard.as_ref().map(|s| s.model_id.clone()));

        let recommended_id = self.recommended_tier_id();
        let tiers = self
            .catalog
            .iter()
            .map(|spec| {
                let installed = self.is_model_installed(spec.id);
                let partial_bytes = if installed {
                    0
                } else {
                    fs::metadata(self.part_path(spec)).map(|m| m.len()).unwrap_or(0)
                };
                LocalModelTierStatus {
                    id: spec.id.to_string(),
                    name: spec.name.to_string(),
                    model_name: spec.model_name.to_string(),
                    tagline: spec.tagline.to_string(),
                    size_bytes: spec.size_bytes,
                    size_label: format_gb(spec.size_bytes),
                    installed,
                    partial_bytes,
                    recommended: spec.id == recommended_id,
                    fit_note: self.hardware.fit_note_for(spec.id),
                    downloading: active_download_id.as_deref() == Some(spec.id),
                    running: running_id.as_deref() == Some(spec.id),
                }
            })
            .collect();

        BuiltinStatusSnapshot {
            runtime_available: self.runtime_available(),
            machine_noun: self.hardware.machine_noun().to_string(),
            total_ram_gb: self.hardware.total_ram_gb,
            recommended_tier_id: recommended_id.to_string(),
            active_download_id,
            tiers,
        }
    }

    /// Downloads (or resumes) the GGUF model for `model_id`, verifies SHA-256, and moves it
    /// atomically into place.
    pub async fn download_model<F>(&self, model_id: &str, on_progress: F) -> Result<(), String>
    where
        F: Fn(LocalDownloadProgress) + Send + Sync + 'static,
    {
        let spec = self
            .spec(model_id)
            .cloned()
            .ok_or_else(|| format!("Unknown built-in model: {model_id}"))?;

        if self.is_model_installed(spec.id) {
            on_progress(LocalDownloadProgress {
                model_id: spec.id.to_string(),
                stage: "ready".into(),
                downloaded_bytes: spec.size_bytes,
                total_bytes: spec.size_bytes,
                message: None,
            });
            return Ok(());
        }

        let cancel = {
            let mut active = self.active_download.lock().unwrap();
            if let Some(existing) = active.as_ref() {
                return Err(format!(
                    "Already downloading {}. Wait or cancel it first.",
                    existing.model_id
                ));
            }
            let flag = Arc::new(AtomicBool::new(false));
            *active = Some(ActiveDownload {
                model_id: spec.id.to_string(),
                cancel: Arc::clone(&flag),
            });
            flag
        };

        let _clear = ClearDownloadOnDrop {
            slot: &self.active_download,
        };

        fs::create_dir_all(&self.models_dir)
            .map_err(|e| format!("Could not create models folder: {e}"))?;

        let part_path = self.part_path(&spec);
        let final_path = self.model_path(&spec);

        let existing_len = fs::metadata(&part_path).map(|m| m.len()).unwrap_or(0);
        let mut resume_from = if existing_len > 0 && existing_len < spec.size_bytes {
            existing_len
        } else {
            if existing_len >= spec.size_bytes && existing_len > 0 {
                // Might already be completely downloaded in .part — verify directly below if exact.
                if existing_len == spec.size_bytes {
                    existing_len
                } else {
                    let _ = fs::remove_file(&part_path);
                    0
                }
            } else {
                0
            }
        };

        if resume_from < spec.size_bytes {
            let mut request = self.http.get(spec.url);
            if resume_from > 0 {
                request = request.header(RANGE, format!("bytes={resume_from}-"));
            }

            let mut resp = request
                .send()
                .await
                .map_err(|e| format!("Could not reach Hugging Face to download {}: {e}", spec.name))?;

            // If server rejected the range (e.g. file changed or server doesn't support Range),
            // restart cleanly from byte 0.
            if resp.status().as_u16() == 416 {
                let _ = fs::remove_file(&part_path);
                resume_from = 0;
                resp = self
                    .http
                    .get(spec.url)
                    .send()
                    .await
                    .map_err(|e| format!("Could not download {}: {e}", spec.name))?;
            }

            let status = resp.status().as_u16();
            if status != 200 && status != 206 {
                return Err(format!(
                    "Download server returned HTTP {status} for {}.",
                    spec.name
                ));
            }

            let resuming = status == 206 && resume_from > 0;
            let mut downloaded: u64 = if resuming { resume_from } else { 0 };
            let total_bytes = resp
                .content_length()
                .map(|len| if resuming { downloaded + len } else { len })
                .filter(|&n| n > 0)
                .unwrap_or(spec.size_bytes);

            let mut file = if resuming {
                OpenOptions::new()
                    .append(true)
                    .open(&part_path)
                    .map_err(|e| format!("Could not resume download file: {e}"))?
            } else {
                File::create(&part_path)
                    .map_err(|e| format!("Could not create download file: {e}"))?
            };

            on_progress(LocalDownloadProgress {
                model_id: spec.id.to_string(),
                stage: "downloading".into(),
                downloaded_bytes: downloaded,
                total_bytes,
                message: None,
            });

            let mut stream = resp.bytes_stream();
            let mut last_emit = Instant::now();

            while let Some(item) = stream.next().await {
                if cancel.load(Ordering::Relaxed) {
                    let _ = file.flush();
                    on_progress(LocalDownloadProgress {
                        model_id: spec.id.to_string(),
                        stage: "cancelled".into(),
                        downloaded_bytes: downloaded,
                        total_bytes,
                        message: Some("Download paused. You can resume later.".into()),
                    });
                    return Err("Download cancelled.".into());
                }

                let chunk = item.map_err(|e| format!("Download interrupted: {e}"))?;
                file.write_all(&chunk)
                    .map_err(|e| format!("Could not write model file: {e}"))?;
                downloaded += chunk.len() as u64;

                if last_emit.elapsed() >= Duration::from_millis(PROGRESS_EMIT_INTERVAL_MS) {
                    last_emit = Instant::now();
                    on_progress(LocalDownloadProgress {
                        model_id: spec.id.to_string(),
                        stage: "downloading".into(),
                        downloaded_bytes: downloaded,
                        total_bytes,
                        message: None,
                    });
                }
            }

            file.flush()
                .map_err(|e| format!("Could not flush downloaded model: {e}"))?;
            drop(file);

            on_progress(LocalDownloadProgress {
                model_id: spec.id.to_string(),
                stage: "verifying".into(),
                downloaded_bytes: downloaded,
                total_bytes,
                message: Some("Verifying download…".into()),
            });
        } else {
            on_progress(LocalDownloadProgress {
                model_id: spec.id.to_string(),
                stage: "verifying".into(),
                downloaded_bytes: spec.size_bytes,
                total_bytes: spec.size_bytes,
                message: Some("Verifying download…".into()),
            });
        }

        if !spec.sha256.is_empty() {
            let verify_path = part_path.clone();
            let expected = spec.sha256.to_string();
            let cancel_verify = Arc::clone(&cancel);
            let verified = tokio::task::spawn_blocking(move || {
                verify_file_sha256(&verify_path, &expected, &cancel_verify)
            })
            .await
            .map_err(|e| format!("Verification task failed: {e}"))?;

            match verified {
                Ok(true) => {}
                Ok(false) => {
                    let _ = fs::remove_file(&part_path);
                    return Err(
                        "The downloaded file did not match its checksum and was removed. Please try again."
                            .into(),
                    );
                }
                Err(err) => {
                    return Err(err);
                }
            }
        }

        fs::rename(&part_path, &final_path)
            .map_err(|e| format!("Could not finalize downloaded model: {e}"))?;

        on_progress(LocalDownloadProgress {
            model_id: spec.id.to_string(),
            stage: "ready".into(),
            downloaded_bytes: spec.size_bytes,
            total_bytes: spec.size_bytes,
            message: None,
        });
        Ok(())
    }

    pub fn cancel_download(&self) -> bool {
        let active = self.active_download.lock().unwrap();
        if let Some(d) = active.as_ref() {
            d.cancel.store(true, Ordering::Relaxed);
            true
        } else {
            false
        }
    }

    /// Removes a downloaded model (and any partial file) to reclaim disk space.
    pub async fn delete_model(&self, model_id: &str) -> Result<(), String> {
        let spec = self
            .spec(model_id)
            .cloned()
            .ok_or_else(|| format!("Unknown built-in model: {model_id}"))?;

        // Cancel if currently downloading this model.
        {
            let active = self.active_download.lock().unwrap();
            if let Some(d) = active.as_ref() {
                if d.model_id == model_id {
                    d.cancel.store(true, Ordering::Relaxed);
                }
            }
        }

        // Stop the sidecar if it currently holds this model open.
        {
            let mut guard = self.server.lock().await;
            if guard.as_ref().is_some_and(|s| s.model_id == model_id) {
                if let Some(mut running) = guard.take() {
                    running.idle_task.abort();
                    let _ = running.child.kill().await;
                    let _ = running.child.wait().await;
                }
            }
        }

        for path in [self.model_path(&spec), self.part_path(&spec)] {
            if path.exists() {
                fs::remove_file(&path)
                    .map_err(|e| format!("Could not remove model file: {e}"))?;
            }
        }
        Ok(())
    }

    /// Ensures `proofwrite-llama-server` is running with `model_id` loaded and returns its
    /// OpenAI-compatible base URL (`http://127.0.0.1:<port>/v1`).
    pub async fn ensure_running(&self, model_id: &str) -> Result<String, String> {
        let spec = self
            .spec(model_id)
            .cloned()
            .ok_or_else(|| format!("Unknown built-in model: {model_id}"))?;

        let model_path = self.model_path(&spec);
        if !model_path.is_file() {
            return Err(format!(
                "{} is not downloaded yet. Open Settings to download it.",
                spec.name
            ));
        }

        let server_bin = self.find_server_binary().ok_or_else(|| {
            "The built-in offline engine binary is not bundled in this build. Run scripts/build-llama-server.sh or install llama.cpp."
                .to_string()
        })?;

        let mut guard = self.server.lock().await;
        if let Some(running) = guard.as_mut() {
            let alive = matches!(running.child.try_wait(), Ok(None));
            if alive && running.model_id == spec.id {
                *running.last_used.lock().unwrap() = Instant::now();
                return Ok(format!("http://127.0.0.1:{}/v1", running.port));
            }
            // Different model requested or process died: stop cleanly before restarting.
            running.idle_task.abort();
            let _ = running.child.kill().await;
            let _ = running.child.wait().await;
            *guard = None;
        }

        let port = pick_free_local_port()?;
        let mut child = Command::new(&server_bin)
            .args([
                "--model",
                model_path
                    .to_str()
                    .ok_or_else(|| "Model path is not valid UTF-8.".to_string())?,
                "--alias",
                spec.id,
                "--host",
                "127.0.0.1",
                "--port",
                &port.to_string(),
                "--ctx-size",
                CONTEXT_TOKENS,
                "--n-gpu-layers",
                "99",
                "--reasoning-budget",
                "0",
                "--parallel",
                "1",
                "--no-webui",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| format!("Could not start the built-in offline engine: {e}"))?;

        let health_url = format!("http://127.0.0.1:{port}/health");
        let deadline = Instant::now() + Duration::from_secs(HEALTH_TIMEOUT_SECS);
        loop {
            if let Ok(Some(status)) = child.try_wait() {
                let stderr = read_child_stderr(&mut child).await;
                let detail = if stderr.is_empty() {
                    format!("exited with {status}")
                } else {
                    stderr
                };
                return Err(format!("The built-in offline engine stopped while loading: {detail}"));
            }

            if let Ok(resp) = self.health_http.get(&health_url).send().await {
                if resp.status().is_success() {
                    break;
                }
            }

            if Instant::now() >= deadline {
                let _ = child.kill().await;
                let _ = child.wait().await;
                return Err("The built-in offline engine took too long to load the model.".into());
            }

            tokio::time::sleep(Duration::from_millis(HEALTH_POLL_INTERVAL_MS)).await;
        }

        let last_used = Arc::new(StdMutex::new(Instant::now()));
        let idle_task = spawn_idle_watchdog(
            Arc::clone(&self.server),
            Arc::clone(&last_used),
            self.idle_timeout,
            port,
        );

        *guard = Some(RunningServer {
            model_id: spec.id.to_string(),
            port,
            child,
            last_used,
            idle_task,
        });

        Ok(format!("http://127.0.0.1:{port}/v1"))
    }

    /// Touches the idle timer whenever a built-in request finishes.
    pub fn mark_used(&self) {
        if let Ok(guard) = self.server.try_lock() {
            if let Some(running) = guard.as_ref() {
                *running.last_used.lock().unwrap() = Instant::now();
            }
        }
    }

    /// Stops any running `proofwrite-llama-server` process cleanly.
    pub async fn shutdown(&self) {
        let mut guard = self.server.lock().await;
        if let Some(mut running) = guard.take() {
            running.idle_task.abort();
            let _ = running.child.kill().await;
            let _ = running.child.wait().await;
        }
    }

    /// Best-effort synchronous stop for app exit hooks where an async wait is unavailable.
    pub fn shutdown_now(&self) {
        if let Ok(mut guard) = self.server.try_lock() {
            if let Some(mut running) = guard.take() {
                running.idle_task.abort();
                let _ = running.child.start_kill();
            }
        }
    }
}

impl Drop for LocalRuntime {
    fn drop(&mut self) {
        self.shutdown_now();
    }
}

struct ClearDownloadOnDrop<'a> {
    slot: &'a StdMutex<Option<ActiveDownload>>,
}

impl Drop for ClearDownloadOnDrop<'_> {
    fn drop(&mut self) {
        *self.slot.lock().unwrap() = None;
    }
}

fn spawn_idle_watchdog(
    server: Arc<AsyncMutex<Option<RunningServer>>>,
    last_used: Arc<StdMutex<Instant>>,
    idle_timeout: Duration,
    port: u16,
) -> JoinHandle<()> {
    let check_interval = Duration::from_secs(IDLE_CHECK_SECS).min(idle_timeout / 2 + Duration::from_millis(50));
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(check_interval).await;
            let idle = last_used.lock().unwrap().elapsed();
            if idle < idle_timeout {
                continue;
            }
            let mut guard = server.lock().await;
            let should_stop = guard
                .as_ref()
                .is_some_and(|s| s.port == port && s.last_used.lock().unwrap().elapsed() >= idle_timeout);
            if should_stop {
                if let Some(mut running) = guard.take() {
                    let _ = running.child.kill().await;
                    let _ = running.child.wait().await;
                }
                break;
            }
        }
    })
}

async fn read_child_stderr(child: &mut Child) -> String {
    use tokio::io::AsyncReadExt;
    let Some(mut stderr) = child.stderr.take() else {
        return String::new();
    };
    let mut buf = Vec::new();
    let _ = stderr.read_to_end(&mut buf).await;
    let text = String::from_utf8_lossy(&buf);
    text.lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("")
        .trim()
        .to_string()
}

fn pick_free_local_port() -> Result<u16, String> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .map_err(|e| format!("Could not reserve a local port: {e}"))?;
    listener
        .local_addr()
        .map(|addr| addr.port())
        .map_err(|e| format!("Could not read local port: {e}"))
}

pub fn verify_file_sha256(
    path: &Path,
    expected_hex: &str,
    cancel: &AtomicBool,
) -> Result<bool, String> {
    let mut file = File::open(path).map_err(|e| format!("Could not open downloaded file: {e}"))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 256 * 1024];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("Download cancelled.".into());
        }
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("Could not read downloaded file: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hex_lower(&hasher.finalize());
    Ok(digest.eq_ignore_ascii_case(expected_hex.trim()))
}

fn hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

pub fn format_gb(bytes: u64) -> String {
    let gb = bytes as f64 / 1_000_000_000.0;
    format!("{gb:.1} GB")
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

fn find_bundled_or_path_server() -> Option<PathBuf> {
    if let Ok(explicit) = std::env::var("PROOFWRITE_LLAMA_SERVER") {
        let p = PathBuf::from(explicit.trim());
        if is_executable_file(&p) {
            return Some(p);
        }
    }

    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let sibling = dir.join("proofwrite-llama-server");
            if is_executable_file(&sibling) {
                return Some(sibling);
            }
            // In `cargo run` / `tauri dev`, check `src-tauri/binaries/proofwrite-llama-server-<triple>`.
            if let Some(triple) = current_target_triple() {
                let dev_candidate = dir
                    .parent()
                    .and_then(|p| p.parent())
                    .map(|p| p.join("binaries").join(format!("proofwrite-llama-server-{triple}")));
                if let Some(p) = dev_candidate.filter(|p| is_executable_file(p)) {
                    return Some(p);
                }
            }
        }
    }

    // Graceful dev / distro fallback if llama.cpp is installed on PATH.
    if let Ok(path_var) = std::env::var("PATH") {
        for name in ["proofwrite-llama-server", "llama-server"] {
            for dir in std::env::split_paths(&path_var) {
                let candidate = dir.join(name);
                if is_executable_file(&candidate) {
                    return Some(candidate);
                }
            }
        }
    }

    None
}

fn current_target_triple() -> Option<&'static str> {
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    return Some("aarch64-apple-darwin");
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    return Some("x86_64-apple-darwin");
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    return Some("x86_64-unknown-linux-gnu");
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    return Some("aarch64-unknown-linux-gnu");
    #[allow(unreachable_code)]
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    const GIB: u64 = 1024 * 1024 * 1024;

    #[test]
    fn recommends_tier_by_ram_and_architecture() {
        let mac_8 = HardwareProfile::from_raw(8 * GIB, true, true);
        assert_eq!(mac_8.recommended_tier_id(), TIER_STANDARD);
        assert_eq!(
            mac_8.fit_note_for(TIER_STANDARD).as_deref(),
            Some("Recommended for this Mac")
        );
        assert_eq!(
            mac_8.fit_note_for(TIER_THOROUGH).as_deref(),
            Some("Needs 16 GB+ RAM")
        );

        let mac_16 = HardwareProfile::from_raw(16 * GIB, true, true);
        assert_eq!(mac_16.recommended_tier_id(), TIER_STANDARD);
        assert_eq!(
            mac_16.fit_note_for(TIER_THOROUGH).as_deref(),
            Some("Uses ~7.5 GB RAM")
        );

        let mac_24 = HardwareProfile::from_raw(24 * GIB, true, true);
        assert_eq!(mac_24.recommended_tier_id(), TIER_THOROUGH);
        assert_eq!(
            mac_24.fit_note_for(TIER_THOROUGH).as_deref(),
            Some("Recommended for this Mac")
        );
        assert_eq!(
            mac_24.fit_note_for(TIER_STANDARD).as_deref(),
            Some("Faster, lighter on memory")
        );

        let intel_32 = HardwareProfile::from_raw(32 * GIB, true, false);
        assert_eq!(intel_32.recommended_tier_id(), TIER_STANDARD);
        assert_eq!(
            intel_32.fit_note_for(TIER_THOROUGH).as_deref(),
            Some("May be slow on Intel Macs")
        );

        let linux_32 = HardwareProfile::from_raw(32 * GIB, false, false);
        assert_eq!(linux_32.recommended_tier_id(), TIER_THOROUGH);
        assert_eq!(
            linux_32.fit_note_for(TIER_THOROUGH).as_deref(),
            Some("Recommended for this computer")
        );
    }

    #[test]
    fn parses_linux_proc_meminfo() {
        let sample = "MemTotal:       32768000 kB\nMemFree:         8192000 kB\n";
        assert_eq!(parse_proc_meminfo_bytes(sample), Some(32_768_000 * 1024));
    }

    #[test]
    fn verifies_sha256_and_detects_corruption() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("model.gguf.part");
        fs::write(&path, b"proofwrite local model payload").unwrap();
        let expected = hex_lower(&Sha256::digest(b"proofwrite local model payload"));
        let cancel = AtomicBool::new(false);

        assert!(verify_file_sha256(&path, &expected, &cancel).unwrap());
        assert!(!verify_file_sha256(&path, "0000", &cancel).unwrap());

        cancel.store(true, Ordering::Relaxed);
        assert!(verify_file_sha256(&path, &expected, &cancel).is_err());
    }

    #[tokio::test]
    async fn tracks_installed_and_deletes_model_files() {
        let dir = tempdir().unwrap();
        let fake_bin = dir.path().join("proofwrite-llama-server");
        fs::write(&fake_bin, b"#!/bin/sh\nexit 0\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&fake_bin, fs::Permissions::from_mode(0o755)).unwrap();
        }

        let runtime = LocalRuntime::with_config(
            dir.path().to_path_buf(),
            default_catalog(),
            HardwareProfile::from_raw(16 * GIB, true, true),
            Some(fake_bin),
            Duration::from_secs(60),
        );

        assert!(runtime.runtime_available());
        assert!(!runtime.is_ready());
        assert!(runtime.installed_tier_ids().is_empty());

        let std_spec = runtime.spec(TIER_STANDARD).unwrap();
        fs::write(runtime.model_path(std_spec), b"gguf-bytes").unwrap();
        assert!(runtime.is_ready());
        assert_eq!(runtime.first_installed_tier_id().as_deref(), Some(TIER_STANDARD));

        let snap = runtime.status_snapshot();
        assert!(snap.tiers.iter().find(|t| t.id == TIER_STANDARD).unwrap().installed);
        assert!(!snap.tiers.iter().find(|t| t.id == TIER_THOROUGH).unwrap().installed);

        runtime.delete_model(TIER_STANDARD).await.unwrap();
        assert!(!runtime.is_ready());
        assert!(!runtime.model_path(std_spec).exists());
    }

    #[tokio::test]
    async fn downloads_resumes_and_verifies_sha256_against_mock_http() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let payload: &'static [u8] = b"0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";
        let expected_sha = Box::leak(hex_lower(&Sha256::digest(payload)).into_boxed_str());

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                tokio::spawn(async move {
                    let mut buf = [0u8; 2048];
                    let n = socket.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let range_start = req.lines().find_map(|line| {
                        let (k, v) = line.split_once(':')?;
                        if k.eq_ignore_ascii_case("range") {
                            v.trim()
                                .strip_prefix("bytes=")?
                                .strip_suffix('-')?
                                .parse::<usize>()
                                .ok()
                        } else {
                            None
                        }
                    });
                    if let Some(start) = range_start {
                        let slice = &payload[start.min(payload.len())..];
                        let header = format!(
                            "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            slice.len()
                        );
                        let _ = socket.write_all(header.as_bytes()).await;
                        let _ = socket.write_all(slice).await;
                    } else {
                        let header = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            payload.len()
                        );
                        let _ = socket.write_all(header.as_bytes()).await;
                        let _ = socket.write_all(payload).await;
                    }
                    let _ = socket.shutdown().await;
                });
            }
        });

        let dir = tempdir().unwrap();
        let url: &'static str = Box::leak(format!("http://127.0.0.1:{port}/model.gguf").into_boxed_str());
        let spec = BuiltinModelSpec {
            id: TIER_STANDARD,
            name: "Standard",
            model_name: "Test 4B",
            tagline: "Fast",
            filename: "test.gguf",
            url,
            size_bytes: payload.len() as u64,
            ram_estimate_gb: 4,
            sha256: expected_sha,
        };
        let runtime = LocalRuntime::with_config(
            dir.path().to_path_buf(),
            vec![spec.clone()],
            HardwareProfile::from_raw(16 * GIB, true, true),
            None,
            Duration::from_secs(60),
        );

        // Pre-seed a partial download so Range resume is exercised end-to-end.
        fs::write(runtime.part_path(&spec), &payload[..12]).unwrap();

        let stages = Arc::new(StdMutex::new(Vec::<String>::new()));
        let stages_cb = Arc::clone(&stages);
        runtime
            .download_model(TIER_STANDARD, move |p| {
                stages_cb.lock().unwrap().push(p.stage);
            })
            .await
            .unwrap();

        assert_eq!(fs::read(runtime.model_path(&spec)).unwrap(), payload);
        assert!(!runtime.part_path(&spec).exists());
        let seen = stages.lock().unwrap();
        assert!(seen.iter().any(|s| s == "verifying"));
        assert_eq!(seen.last().map(String::as_str), Some("ready"));
    }
}
