pub mod ai_client;
pub mod ai_wire;
pub mod cli_runner;
pub mod credentials;
pub mod files;
pub mod local_runtime;
pub mod menu;
pub mod oauth;
pub mod omarchy;
pub mod providers;
pub mod settings;

use crate::ai_client::{AIClient, AiStreamEvent, SettingsSnapshot};
use crate::ai_wire::Asked;
use crate::credentials::{Credentials, OsSecretStore};
use crate::files::{is_openable_extension, normalize_path, Draft, FileStore, DEFAULT_EXTENSION, OPENABLE_EXTENSIONS};
use crate::local_runtime::LocalRuntime;
use crate::menu::{
    active_document_label, build_menu, populate_recents_submenu, sync_menu_state, sync_zoom_menu,
    MenuHandles,
};
use crate::omarchy::OmarchyPalette;
use crate::providers::{is_allowed_settings_url, ModelOption, ProviderId};
use crate::settings::AppSettings;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tauri::ipc::Channel;
use tauri::window::Color;
use tauri::{
    AppHandle, DragDropEvent, Emitter, Manager, RunEvent, State, Theme, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, WindowEvent,
};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind, MessageDialogResult};
use tauri_plugin_opener::OpenerExt;
use tokio::sync::oneshot;
use url::Url;
use uuid::Uuid;

const PAGE_BG: Color = Color(5, 10, 28, 255);
const DEFAULT_WIDTH: f64 = 1280.0;
const DEFAULT_HEIGHT: f64 = 840.0;
const MIN_WIDTH: f64 = 420.0;
const MIN_HEIGHT: f64 = 480.0;

fn active_omarchy_palette(settings: &AppSettings) -> Option<OmarchyPalette> {
    if settings.omarchy_theme_enabled() {
        omarchy::load_current_palette()
    } else {
        None
    }
}

fn window_chrome_theme(palette: Option<&OmarchyPalette>) -> (Color, Theme) {
    if let Some(p) = palette {
        let bg = omarchy::hex_to_color(&p.background).unwrap_or(PAGE_BG);
        let theme = if omarchy::is_light_hex(&p.background) {
            Theme::Light
        } else {
            Theme::Dark
        };
        (bg, theme)
    } else {
        (PAGE_BG, Theme::Dark)
    }
}

fn sync_windows_theme(app: &AppHandle, palette: Option<&OmarchyPalette>) {
    let state = app.state::<AppState>();
    *state.last_theme.lock().unwrap() = palette.cloned();
    let (bg, theme) = window_chrome_theme(palette);
    for (_, window) in app.webview_windows() {
        let _ = window.set_background_color(Some(bg));
        let _ = window.set_theme(Some(theme));
    }
    let _ = app.emit("proofwrite://theme-changed", palette);
}

#[derive(Debug, Clone)]
pub enum DocumentStart {
    Welcome,
    Blank,
    File { path: PathBuf, text: String },
    Recovered(Draft),
}

struct DocumentState {
    id: String,
    file_path: Option<PathBuf>,
    former_path: Option<PathBuf>,
    known_text: Option<String>,
    dirty: bool,
    heading: String,
    flags: HashMap<String, bool>,
    can: HashMap<String, bool>,
    start: DocumentStart,
    start_taken: bool,
    allow_close: bool,
    is_asking: bool,
    page_ready: bool,
}

impl DocumentState {
    fn new(start: DocumentStart) -> Self {
        match &start {
            DocumentStart::File { path, text } => Self {
                id: Uuid::new_v4().to_string(),
                file_path: Some(normalize_path(path)),
                former_path: None,
                known_text: Some(text.clone()),
                dirty: false,
                heading: String::new(),
                flags: HashMap::new(),
                can: HashMap::new(),
                start,
                start_taken: false,
                allow_close: false,
                is_asking: false,
                page_ready: false,
            },
            DocumentStart::Recovered(draft) => Self {
                id: draft.id.clone(),
                file_path: None,
                former_path: draft.path.as_ref().map(PathBuf::from),
                known_text: None,
                dirty: true,
                heading: draft.name.clone(),
                flags: HashMap::new(),
                can: HashMap::new(),
                start,
                start_taken: false,
                allow_close: false,
                is_asking: false,
                page_ready: false,
            },
            DocumentStart::Welcome | DocumentStart::Blank => Self {
                id: Uuid::new_v4().to_string(),
                file_path: None,
                former_path: None,
                known_text: None,
                dirty: false,
                heading: String::new(),
                flags: HashMap::new(),
                can: HashMap::new(),
                start,
                start_taken: false,
                allow_close: false,
                is_asking: false,
                page_ready: false,
            },
        }
    }

    fn display_name(&self) -> String {
        if let Some(path) = &self.file_path {
            if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                return stem.to_string();
            }
        }
        if self.heading.is_empty() {
            "Untitled".to_string()
        } else {
            self.heading.clone()
        }
    }

    fn window_title(&self) -> String {
        let name = self.display_name();
        #[cfg(target_os = "macos")]
        {
            name
        }
        #[cfg(not(target_os = "macos"))]
        {
            if self.dirty {
                format!("• {name}")
            } else {
                name
            }
        }
    }

    fn is_pristine(&self) -> bool {
        self.file_path.is_none() && !self.dirty
    }
}

#[cfg(target_os = "macos")]
fn set_window_dirty(window: &WebviewWindow, dirty: bool) {
    let win = window.clone();
    let _ = window.run_on_main_thread(move || {
        if let Ok(ptr) = win.ns_window() {
            if !ptr.is_null() {
                // SAFETY: `ns_window()` returns the AppKit `NSWindow` pointer owned by Tauri
                // and `run_on_main_thread` ensures execution on the main thread.
                unsafe {
                    let ns_window = &*(ptr as *const objc2_app_kit::NSWindow);
                    ns_window.setDocumentEdited(dirty);
                }
            }
        }
    });
}

#[cfg(not(target_os = "macos"))]
fn set_window_dirty(_window: &WebviewWindow, _dirty: bool) {}

pub struct AppState {
    store: FileStore,
    settings: Arc<AppSettings>,
    credentials: Arc<Credentials>,
    local_runtime: Arc<LocalRuntime>,
    ai: Arc<AIClient>,
    documents: Mutex<HashMap<String, DocumentState>>,
    pending_saves: Mutex<HashMap<String, oneshot::Sender<bool>>>,
    menu_handles: Mutex<Option<MenuHandles>>,
    last_theme: Arc<Mutex<Option<OmarchyPalette>>>,
    last_window_size: Mutex<Option<(f64, f64)>>,
    next_window_id: AtomicU64,
    choosing_open: AtomicBool,
    quitting: AtomicBool,
    allow_exit: AtomicBool,
    launched: AtomicBool,
    pending_about: AtomicBool,
    queued_opens: Mutex<Vec<PathBuf>>,
}

impl AppState {
    fn new() -> Self {
        let store = FileStore::default_store();
        let settings = Arc::new(AppSettings::default_settings());
        let credentials = Arc::new(Credentials::new(Arc::new(OsSecretStore::new())));
        let local_runtime = Arc::new(LocalRuntime::default_runtime());
        let ai = Arc::new(AIClient::with_local_runtime(
            Arc::clone(&credentials),
            Arc::clone(&settings),
            Arc::clone(&local_runtime),
            std::time::Duration::from_secs(60),
        ));
        let initial_theme = active_omarchy_palette(&settings);
        let initial_size = settings.window_size();
        Self {
            store,
            settings,
            credentials,
            local_runtime,
            ai,
            documents: Mutex::new(HashMap::new()),
            pending_saves: Mutex::new(HashMap::new()),
            menu_handles: Mutex::new(None),
            last_theme: Arc::new(Mutex::new(initial_theme)),
            last_window_size: Mutex::new(initial_size),
            next_window_id: AtomicU64::new(1),
            choosing_open: AtomicBool::new(false),
            quitting: AtomicBool::new(false),
            allow_exit: AtomicBool::new(false),
            launched: AtomicBool::new(false),
            pending_about: AtomicBool::new(false),
            queued_opens: Mutex::new(Vec::new()),
        }
    }

    fn untitled_start(&self) -> DocumentStart {
        if self.settings.welcomed() {
            DocumentStart::Blank
        } else {
            self.settings.set_welcomed(true);
            DocumentStart::Welcome
        }
    }

    fn refresh_recents_menu(&self, app: &AppHandle) {
        let recents = self.settings.recents();
        let guard = self.menu_handles.lock().unwrap();
        if let Some(handles) = guard.as_ref() {
            let _ = populate_recents_submenu(app, &handles.recents_submenu, &recents);
        }
    }

    fn sync_menu_for_window(&self, label: &str) {
        let docs = self.documents.lock().unwrap();
        let Some(doc) = docs.get(label) else {
            return;
        };
        let flags = doc.flags.clone();
        let can = doc.can.clone();
        drop(docs);
        let guard = self.menu_handles.lock().unwrap();
        if let Some(handles) = guard.as_ref() {
            sync_menu_state(handles, &flags, &can);
        }
    }

    fn persist_open_files(&self) {
        let mut entries: Vec<(String, PathBuf)> = {
            let docs = self.documents.lock().unwrap();
            docs.iter()
                .filter_map(|(label, doc)| {
                    doc.file_path.as_ref().map(|p| (label.clone(), p.clone()))
                })
                .collect()
        };
        entries.sort_by_key(|(label, _)| {
            label
                .strip_prefix("doc-")
                .and_then(|n| n.parse::<u64>().ok())
                .unwrap_or(u64::MAX)
        });
        let paths: Vec<PathBuf> = entries.into_iter().map(|(_, p)| p).collect();
        self.settings.set_open_files(&paths);
    }

    fn persist_window_size(&self) {
        if let Some((w, h)) = *self.last_window_size.lock().unwrap() {
            self.settings.set_window_size(w, h);
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AppInfo {
    in_app: bool,
    version: String,
    platform: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DocStartPayload {
    kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DocStatePayload {
    dirty: Option<bool>,
    name: Option<String>,
    flags: Option<HashMap<String, bool>>,
    can: Option<HashMap<String, bool>>,
}

#[derive(Serialize)]
struct SaveOutcome {
    saved: bool,
}

#[derive(Serialize)]
struct ModelReply {
    model: String,
    ready: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AiStartRequest {
    id: String,
    messages: Vec<Value>,
    max_tokens: Option<u32>,
    effort: Option<String>,
    schema: Option<Value>,
}

// MARK: - Window & Document Helpers

fn open_document_window(app: &AppHandle, start: DocumentStart) -> tauri::Result<WebviewWindow> {
    let state = app.state::<AppState>();
    let n = state.next_window_id.fetch_add(1, Ordering::Relaxed);
    let label = format!("doc-{n}");
    let doc_state = DocumentState::new(start);
    let title = doc_state.window_title();
    let initial_dirty = doc_state.dirty;

    // Cascade slightly from the most recent open document window.
    let existing_pos = app
        .webview_windows()
        .into_iter()
        .filter(|(l, _)| l.starts_with("doc-"))
        .last()
        .and_then(|(_, w)| {
            let scale = w.scale_factor().ok().unwrap_or(1.0);
            w.outer_position()
                .ok()
                .map(|p| (p.x as f64 / scale + 26.0, p.y as f64 / scale + 26.0))
        });

    state.documents.lock().unwrap().insert(label.clone(), doc_state);

    let palette = active_omarchy_palette(&state.settings);
    let (bg, theme) = window_chrome_theme(palette.as_ref());
    let (width, height) = state
        .last_window_size
        .lock()
        .unwrap()
        .unwrap_or((DEFAULT_WIDTH, DEFAULT_HEIGHT));

    let mut builder = WebviewWindowBuilder::new(app, &label, WebviewUrl::App("index.html".into()))
        .title(&title)
        .inner_size(width, height)
        .min_inner_size(MIN_WIDTH, MIN_HEIGHT)
        .background_color(bg)
        .theme(Some(theme))
        .visible(true)
        .focused(true);

    if let Some((x, y)) = existing_pos {
        builder = builder.position(x, y);
    } else {
        builder = builder.center();
    }

    let window = builder.build()?;
    set_window_dirty(&window, initial_dirty);
    #[cfg(target_os = "linux")]
    {
        let _ = window.hide_menu();
    }
    let _ = window.set_focus();

    Ok(window)
}

fn open_file_path(app: &AppHandle, path: PathBuf, preferred_label: Option<&str>) {
    let state = app.state::<AppState>();
    let normalized = normalize_path(&path);

    // If a window already has this file open, bring it to front.
    let existing_label = {
        let docs = state.documents.lock().unwrap();
        docs.iter()
            .find(|(_, d)| d.file_path.as_ref() == Some(&normalized))
            .map(|(l, _)| l.clone())
    };
    if let Some(label) = existing_label {
        if let Some(win) = app.get_webview_window(&label) {
            let _ = win.unminimize();
            let _ = win.show();
            let _ = win.set_focus();
        }
        return;
    }

    let text = match state.store.read(&normalized) {
        Ok(text) => text,
        Err(err) => {
            let name = normalized
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("document");
            app.dialog()
                .message(format!(
                    "The document \"{name}\" could not be opened.\n\n{err}"
                ))
                .title("Unable to Open Document")
                .kind(MessageDialogKind::Error)
                .show(|_| {});
            return;
        }
    };

    state.settings.note_recent(&normalized);
    state.refresh_recents_menu(app);

    // Reuse a pristine (untitled, unmodified) window if one exists, preferring the requester.
    let pristine_label = {
        let docs = state.documents.lock().unwrap();
        preferred_label
            .and_then(|l| docs.get(l).filter(|d| d.is_pristine()).map(|_| l.to_string()))
            .or_else(|| {
                docs.iter()
                    .find(|(_, d)| d.is_pristine())
                    .map(|(l, _)| l.clone())
            })
    };

    if let Some(label) = pristine_label {
        let file_name = normalized
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("Untitled")
            .to_string();
        let (title, should_emit) = {
            let mut docs = state.documents.lock().unwrap();
            if let Some(doc) = docs.get_mut(&label) {
                doc.file_path = Some(normalized.clone());
                doc.known_text = Some(text.clone());
                doc.former_path = None;
                doc.dirty = false;
                let taken = doc.start_taken;
                if !taken {
                    doc.start = DocumentStart::File {
                        path: normalized,
                        text: text.clone(),
                    };
                }
                (doc.window_title(), taken)
            } else {
                return;
            }
        };
        if let Some(win) = app.get_webview_window(&label) {
            let _ = win.set_title(&title);
            set_window_dirty(&win, false);
            if should_emit {
                let _ = win.emit(
                    "proofwrite://file-opened",
                    json!({ "text": text, "name": file_name }),
                );
            }
            let _ = win.show();
            let _ = win.set_focus();
        }
    } else {
        let _ = open_document_window(
            app,
            DocumentStart::File {
                path: normalized,
                text,
            },
        );
    }
    state.persist_open_files();
}

fn choose_and_open(app: AppHandle, preferred_label: Option<String>) {
    let state = app.state::<AppState>();
    if state
        .choosing_open
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }

    let app_for_cb = app.clone();
    let mut builder = app
        .dialog()
        .file()
        .add_filter("Markdown & Text", OPENABLE_EXTENSIONS);
    if let Some(label) = &preferred_label {
        if let Some(win) = app.get_webview_window(label) {
            builder = builder.set_parent(&win);
        }
    }
    builder.pick_files(move |selection| {
        app_for_cb
            .state::<AppState>()
            .choosing_open
            .store(false, Ordering::SeqCst);
        if let Some(files) = selection {
            for file in files {
                if let Ok(path) = file.into_path() {
                    open_file_path(&app_for_cb, path, preferred_label.as_deref());
                }
            }
        }
    });
}

fn open_settings_window(app: &AppHandle) -> tauri::Result<()> {
    if let Some(existing) = app.get_webview_window("settings") {
        let _ = existing.unminimize();
        let _ = existing.show();
        let _ = existing.set_focus();
        return Ok(());
    }

    let state = app.state::<AppState>();
    let palette = active_omarchy_palette(&state.settings);
    let (bg, theme) = window_chrome_theme(palette.as_ref());

    let builder =
        WebviewWindowBuilder::new(app, "settings", WebviewUrl::App("settings.html".into()))
            .title("Settings")
            .inner_size(450.0, 450.0)
            .min_inner_size(400.0, 340.0)
            .resizable(cfg!(not(target_os = "linux")))
            .minimizable(false)
            .maximizable(false)
            .background_color(bg)
            .theme(Some(theme))
            .center();

    let window = builder.build()?;
    #[cfg(target_os = "linux")]
    {
        let _ = window.hide_menu();
    }
    let _ = window.set_focus();
    Ok(())
}

async fn save_document(
    app: &AppHandle,
    window: &WebviewWindow,
    text: String,
    save_as: bool,
) -> Result<bool, String> {
    let state = app.state::<AppState>();
    let label = window.label().to_string();

    let (file_path, former_path, known_text, display_name) = {
        let mut docs = state.documents.lock().unwrap();
        let Some(doc) = docs.get_mut(&label) else {
            return Ok(false);
        };
        if doc.is_asking {
            return Ok(false);
        }
        (
            doc.file_path.clone(),
            doc.former_path.clone(),
            doc.known_text.clone(),
            doc.display_name(),
        )
    };

    if let (Some(path), false) = (file_path.clone(), save_as) {
        // Detect external changes on disk before overwriting.
        if let Some(known) = known_text {
            if let Ok(on_disk) = state.store.read(&path) {
                if on_disk != known {
                    set_asking(&state, &label, true);
                    let file_name = path
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("This file")
                        .to_string();
                    let replace = ask_yes_no(
                        app,
                        Some(window),
                        "File Changed Externally",
                        &format!(
                            "\"{file_name}\" has been changed by another application.\n\nIf you save, external changes will be replaced by what is in this window."
                        ),
                        "Save Anyway",
                        "Cancel",
                    )
                    .await;
                    set_asking(&state, &label, false);
                    if !replace {
                        return Ok(false);
                    }
                }
            }
        }
        return Ok(write_document(app, window, &path, &text));
    }

    let reference = file_path.or(former_path);
    let suggested = reference
        .as_ref()
        .and_then(|p| p.file_name().and_then(|s| s.to_str()).map(String::from))
        .unwrap_or_else(|| format!("{display_name}.{DEFAULT_EXTENSION}"));
    let start_dir = reference
        .as_ref()
        .and_then(|p| p.parent())
        .map(Path::to_path_buf);

    set_asking(&state, &label, true);
    let chosen = pick_save_path(app, window, &suggested, start_dir.as_deref()).await;
    set_asking(&state, &label, false);

    let Some(target) = chosen else {
        return Ok(false);
    };
    Ok(write_document(app, window, &target, &text))
}

fn write_document(app: &AppHandle, window: &WebviewWindow, path: &Path, text: &str) -> bool {
    let state = app.state::<AppState>();
    let label = window.label();

    if let Err(err) = state.store.write(path, text) {
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("file");
        app.dialog()
            .message(format!("Could not save \"{name}\".\n\n{err}"))
            .title("Save Failed")
            .kind(MessageDialogKind::Error)
            .parent(window)
            .show(|_| {});
        return false;
    }

    let normalized = normalize_path(path);
    let (doc_id, title) = {
        let mut docs = state.documents.lock().unwrap();
        let Some(doc) = docs.get_mut(label) else {
            return false;
        };
        doc.file_path = Some(normalized.clone());
        doc.known_text = Some(text.to_string());
        doc.former_path = None;
        doc.dirty = false;
        (doc.id.clone(), doc.window_title())
    };

    state.store.discard_draft(&doc_id);
    state.settings.note_recent(&normalized);
    state.persist_open_files();
    state.refresh_recents_menu(app);
    let _ = window.set_title(&title);
    set_window_dirty(window, false);
    true
}

fn set_asking(state: &AppState, label: &str, value: bool) {
    if let Some(doc) = state.documents.lock().unwrap().get_mut(label) {
        doc.is_asking = value;
    }
}

async fn pick_save_path(
    app: &AppHandle,
    window: &WebviewWindow,
    suggested: &str,
    directory: Option<&Path>,
) -> Option<PathBuf> {
    let (tx, rx) = oneshot::channel();
    let mut builder = app
        .dialog()
        .file()
        .set_parent(window)
        .set_file_name(suggested)
        .add_filter("Markdown", &["md", "markdown"])
        .add_filter("Plain Text", &["txt"]);
    if let Some(dir) = directory {
        if dir.is_dir() {
            builder = builder.set_directory(dir);
        }
    }
    builder.save_file(move |selected| {
        let path = selected.and_then(|fp| fp.into_path().ok());
        let _ = tx.send(path);
    });
    rx.await.ok().flatten()
}

async fn ask_yes_no(
    app: &AppHandle,
    window: Option<&WebviewWindow>,
    title: &str,
    message: &str,
    ok_label: &str,
    cancel_label: &str,
) -> bool {
    let (tx, rx) = oneshot::channel();
    let mut builder = app
        .dialog()
        .message(message)
        .title(title)
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom(
            ok_label.to_string(),
            cancel_label.to_string(),
        ));
    if let Some(w) = window {
        builder = builder.parent(w);
    }
    builder.show(move |confirmed| {
        let _ = tx.send(confirmed);
    });
    rx.await.unwrap_or(false)
}

enum UnsavedChoice {
    Save,
    Discard,
    Cancel,
}

async fn ask_unsaved_changes(
    app: &AppHandle,
    window: &WebviewWindow,
    name: &str,
) -> UnsavedChoice {
    let (tx, rx) = oneshot::channel();
    let save_label = "Save".to_string();
    let discard_label = "Don't Save".to_string();
    let cancel_label = "Cancel".to_string();
    let save_cmp = save_label.clone();
    let discard_cmp = discard_label.clone();

    app.dialog()
        .message(format!(
            "Do you want to save the changes made to \"{name}\"?\n\nYour changes will be lost if you don't save them."
        ))
        .title("Unsaved Changes")
        .kind(MessageDialogKind::Warning)
        .parent(window)
        .buttons(MessageDialogButtons::YesNoCancelCustom(
            save_label,
            discard_label,
            cancel_label,
        ))
        .show_with_result(move |result| {
            let choice = match result {
                MessageDialogResult::Yes => UnsavedChoice::Save,
                MessageDialogResult::No => UnsavedChoice::Discard,
                MessageDialogResult::Custom(ref s) if s == &save_cmp => UnsavedChoice::Save,
                MessageDialogResult::Custom(ref s) if s == &discard_cmp => UnsavedChoice::Discard,
                _ => UnsavedChoice::Cancel,
            };
            let _ = tx.send(choice);
        });

    rx.await.unwrap_or(UnsavedChoice::Cancel)
}

/// Prompts to save/discard/cancel a single dirty window. Returns `true` if the window may close.
async fn confirm_close_window(app: &AppHandle, label: &str) -> bool {
    let state = app.state::<AppState>();
    let (dirty, is_asking, display_name, doc_id) = {
        let mut docs = state.documents.lock().unwrap();
        let Some(doc) = docs.get_mut(label) else {
            return true;
        };
        if !doc.dirty {
            return true;
        }
        if doc.is_asking {
            return false;
        }
        doc.is_asking = true;
        (doc.dirty, doc.is_asking, doc.display_name(), doc.id.clone())
    };
    let _ = (dirty, is_asking);

    let Some(window) = app.get_webview_window(label) else {
        set_asking(&state, label, false);
        return true;
    };
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();

    let choice = ask_unsaved_changes(app, &window, &display_name).await;
    set_asking(&state, label, false);

    match choice {
        UnsavedChoice::Cancel => false,
        UnsavedChoice::Discard => {
            state.store.discard_draft(&doc_id);
            if let Some(doc) = state.documents.lock().unwrap().get_mut(label) {
                doc.dirty = false;
                doc.allow_close = true;
            }
            set_window_dirty(&window, false);
            true
        }
        UnsavedChoice::Save => {
            let req_id = Uuid::new_v4().to_string();
            let (tx, rx) = oneshot::channel();
            state
                .pending_saves
                .lock()
                .unwrap()
                .insert(req_id.clone(), tx);

            if window
                .emit("proofwrite://ask-save", json!({ "requestId": req_id }))
                .is_err()
            {
                state.pending_saves.lock().unwrap().remove(&req_id);
                return false;
            }

            let saved = rx.await.unwrap_or(false);
            if saved {
                if let Some(doc) = state.documents.lock().unwrap().get_mut(label) {
                    doc.allow_close = true;
                }
            }
            saved
        }
    }
}

fn request_app_quit(app: AppHandle) {
    let state = app.state::<AppState>();
    if state
        .quitting
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }

    tauri::async_runtime::spawn(async move {
        let dirty_labels: Vec<String> = {
            let state = app.state::<AppState>();
            let docs = state.documents.lock().unwrap();
            docs.iter()
                .filter(|(_, d)| d.dirty)
                .map(|(l, _)| l.clone())
                .collect()
        };

        for label in dirty_labels {
            if !confirm_close_window(&app, &label).await {
                app.state::<AppState>()
                    .quitting
                    .store(false, Ordering::SeqCst);
                return;
            }
        }

        let state = app.state::<AppState>();
        state.persist_open_files();
        state.persist_window_size();
        {
            let mut docs = state.documents.lock().unwrap();
            for doc in docs.values_mut() {
                doc.allow_close = true;
            }
        }
        state.allow_exit.store(true, Ordering::SeqCst);
        app.exit(0);
    });
}

// MARK: - Tauri IPC Commands

#[tauri::command]
fn app_info(app: AppHandle) -> AppInfo {
    AppInfo {
        in_app: true,
        version: app.package_info().version.to_string(),
        platform: std::env::consts::OS.to_string(),
    }
}

#[tauri::command]
fn app_ready(window: WebviewWindow, state: State<'_, AppState>) {
    let label = window.label();
    if let Some(doc) = state.documents.lock().unwrap().get_mut(label) {
        if doc.page_ready {
            return;
        }
        doc.page_ready = true;
    }
    let _ = window.show();
    let _ = window.set_focus();
    if state.pending_about.swap(false, Ordering::SeqCst) {
        let _ = window.emit("proofwrite://menu-command", json!({ "name": "about" }));
    }
}

#[tauri::command]
fn settings_get(state: State<'_, AppState>) -> HashMap<String, Value> {
    state.settings.interface()
}

#[tauri::command]
fn settings_set(app: AppHandle, state: State<'_, AppState>, changes: HashMap<String, Value>) {
    let sound_change = changes.get("sound").and_then(|v| v.as_bool());
    let text_size_change = changes.get("textSize").and_then(|v| v.as_f64());
    state.settings.update_interface(changes);
    if let Some(sound) = sound_change {
        let _ = app.emit("proofwrite://settings-changed", json!({ "sound": sound }));
    }
    if let Some(text_size) = text_size_change {
        let clamped = text_size.clamp(14.0, 32.0);
        if let Some(handles) = state.menu_handles.lock().unwrap().as_ref() {
            sync_zoom_menu(handles, clamped);
        }
        let _ = app.emit("proofwrite://settings-changed", json!({ "textSize": clamped }));
    }
}

#[tauri::command]
fn clipboard_write(app: AppHandle, text: String, html: Option<String>) -> Result<(), String> {
    let result = match html {
        Some(markup) => app.clipboard().write_html(markup, Some(text)),
        None => app.clipboard().write_text(text),
    };
    result.map_err(|e| format!("the text could not be copied: {e}"))
}

fn is_allowed_browser_url(parsed: &Url) -> bool {
    if parsed.scheme() != "https" {
        return false;
    }
    matches!(
        (parsed.host_str(), parsed.path()),
        (Some("x.com"), "/intent/post" | "/jasonfried/status/2105403067793584590")
            | (
                Some("github.com"),
                "/joeysim/write-on-replica"
                    | "/presssedkey/proofwrite"
                    | "/presssedkey/proofwrite/blob/main/LICENSE"
            )
            | (Some("proofwrite.app"), "" | "/")
    )
}

fn open_about_card(app: &AppHandle) {
    if let Some(settings_win) = app.get_webview_window("settings") {
        let _ = settings_win.close();
    }
    if let Some(label) = active_document_label(app) {
        if let Some(win) = app.get_webview_window(&label) {
            let _ = win.show();
            let _ = win.set_focus();
            let _ = win.emit("proofwrite://menu-command", json!({ "name": "about" }));
            return;
        }
    }
    app.state::<AppState>()
        .pending_about
        .store(true, Ordering::SeqCst);
    let _ = open_document_window(app, DocumentStart::Blank);
}

#[tauri::command]
fn about_open(app: AppHandle) {
    open_about_card(&app);
}

#[tauri::command]
fn browser_open(app: AppHandle, url: String) -> Result<(), String> {
    let parsed = Url::parse(&url).map_err(|_| "this link cannot be opened from Proofwrite".to_string())?;
    if !is_allowed_browser_url(&parsed) {
        return Err("this link cannot be opened from Proofwrite".to_string());
    }
    app.opener()
        .open_url(parsed.as_str(), None::<&str>)
        .map_err(|e| format!("the browser could not be opened: {e}"))
}

#[tauri::command]
fn doc_start(window: WebviewWindow, state: State<'_, AppState>) -> DocStartPayload {
    let label = window.label();
    let mut docs = state.documents.lock().unwrap();
    let Some(doc) = docs.get_mut(label) else {
        return DocStartPayload {
            kind: "blank".into(),
            text: None,
            name: None,
        };
    };

    if doc.start_taken {
        if let Some(draft) = state.store.draft(&doc.id) {
            let name = doc
                .file_path
                .as_ref()
                .and_then(|p| p.file_name().and_then(|s| s.to_str()).map(String::from))
                .unwrap_or(draft.name);
            return DocStartPayload {
                kind: "recovered".into(),
                text: Some(draft.text),
                name: Some(name),
            };
        }
        if let Some(path) = &doc.file_path {
            if let Ok(text) = state.store.read(path) {
                doc.known_text = Some(text.clone());
                let name = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .map(String::from);
                return DocStartPayload {
                    kind: "file".into(),
                    text: Some(text),
                    name,
                };
            }
        }
    }

    doc.start_taken = true;
    match &doc.start {
        DocumentStart::Welcome => DocStartPayload {
            kind: "welcome".into(),
            text: None,
            name: None,
        },
        DocumentStart::Blank => DocStartPayload {
            kind: "blank".into(),
            text: None,
            name: None,
        },
        DocumentStart::File { path, text } => DocStartPayload {
            kind: "file".into(),
            text: Some(text.clone()),
            name: path
                .file_name()
                .and_then(|s| s.to_str())
                .map(String::from),
        },
        DocumentStart::Recovered(draft) => DocStartPayload {
            kind: "recovered".into(),
            text: Some(draft.text.clone()),
            name: Some(draft.name.clone()),
        },
    }
}

#[tauri::command]
fn doc_state(window: WebviewWindow, state: State<'_, AppState>, payload: DocStatePayload) {
    let label = window.label();
    let (title, is_dirty, discard_id) = {
        let mut docs = state.documents.lock().unwrap();
        let Some(doc) = docs.get_mut(label) else {
            return;
        };
        if let Some(dirty) = payload.dirty {
            doc.dirty = dirty;
        }
        if let Some(name) = payload.name {
            doc.heading = name;
        }
        if let Some(flags) = payload.flags {
            doc.flags = flags;
        }
        if let Some(can) = payload.can {
            doc.can = can;
        }
        let discard = if !doc.dirty {
            Some(doc.id.clone())
        } else {
            None
        };
        (doc.window_title(), doc.dirty, discard)
    };

    if let Some(id) = discard_id {
        state.store.discard_draft(&id);
    }
    let _ = window.set_title(&title);
    set_window_dirty(&window, is_dirty);
    if window.is_focused().unwrap_or(false) {
        state.sync_menu_for_window(label);
    }
}

#[tauri::command]
fn draft_write(window: WebviewWindow, state: State<'_, AppState>, text: String) {
    let label = window.label();
    let draft = {
        let docs = state.documents.lock().unwrap();
        let Some(doc) = docs.get(label) else {
            return;
        };
        Draft {
            id: doc.id.clone(),
            text,
            name: doc.display_name(),
            path: doc
                .file_path
                .as_ref()
                .or(doc.former_path.as_ref())
                .map(|p| p.to_string_lossy().to_string()),
        }
    };
    if let Err(err) = state.store.keep_draft(&draft) {
        eprintln!("[shell] a draft could not be kept: {err}");
    }
}

#[tauri::command]
fn file_open(app: AppHandle, window: WebviewWindow) {
    choose_and_open(app, Some(window.label().to_string()));
}

#[tauri::command]
async fn file_save(
    app: AppHandle,
    window: WebviewWindow,
    text: String,
    save_as: bool,
) -> Result<SaveOutcome, String> {
    let saved = save_document(&app, &window, text, save_as).await?;
    Ok(SaveOutcome { saved })
}

#[tauri::command]
fn doc_save_reply(state: State<'_, AppState>, request_id: String, saved: bool) {
    if let Some(tx) = state.pending_saves.lock().unwrap().remove(&request_id) {
        let _ = tx.send(saved);
    }
}

#[tauri::command]
async fn ai_start(
    window: WebviewWindow,
    state: State<'_, AppState>,
    request: AiStartRequest,
    on_event: Channel<AiStreamEvent>,
) -> Result<(), String> {
    if request.id.is_empty() || request.messages.is_empty() {
        return Err("ai.start needs an id and messages".into());
    }
    let asked = Asked {
        messages: request.messages,
        max_tokens: request.max_tokens,
        effort: request.effort,
        schema: request.schema,
    };
    state
        .ai
        .start(window.label().to_string(), request.id, asked, move |event| {
            let _ = on_event.send(event);
        });
    Ok(())
}

#[tauri::command]
fn ai_cancel(window: WebviewWindow, state: State<'_, AppState>, id: String) {
    state.ai.cancel(window.label(), &id);
}

#[tauri::command]
async fn ai_model(state: State<'_, AppState>) -> Result<ModelReply, String> {
    let snapshot = state.ai.settings_snapshot().await;
    Ok(ModelReply {
        model: state.ai.current_model().await,
        ready: snapshot.effective_ready,
    })
}

fn emit_ai_ready(app: &AppHandle, ready: bool) {
    let _ = app.emit("proofwrite://settings-changed", json!({ "aiReady": ready }));
}

#[tauri::command]
fn page_log(level: String, message: String) {
    eprintln!("[page:{level}] {message}");
}

#[tauri::command]
fn settings_window_open(app: AppHandle) -> Result<(), String> {
    open_settings_window(&app).map_err(|e| e.to_string())
}

#[tauri::command]
async fn settings_snapshot(state: State<'_, AppState>) -> Result<SettingsSnapshot, String> {
    Ok(state.ai.settings_snapshot().await)
}

#[tauri::command]
async fn settings_refresh_providers(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SettingsSnapshot, String> {
    let snapshot = state.ai.settings_snapshot_fresh().await;
    emit_ai_ready(&app, snapshot.effective_ready);
    Ok(snapshot)
}

#[tauri::command]
async fn settings_select_provider(
    app: AppHandle,
    state: State<'_, AppState>,
    provider: ProviderId,
) -> Result<SettingsSnapshot, String> {
    state.settings.set_ai_provider(provider);
    let snapshot = state.ai.settings_snapshot().await;
    emit_ai_ready(&app, snapshot.effective_ready);
    Ok(snapshot)
}

#[tauri::command]
async fn settings_save_provider_key(
    app: AppHandle,
    state: State<'_, AppState>,
    provider: ProviderId,
    key: Option<String>,
) -> Result<SettingsSnapshot, String> {
    let creds = Arc::clone(&state.credentials);
    let has_key = key.as_deref().is_some_and(|k| !k.trim().is_empty());
    tokio::task::spawn_blocking(move || creds.save_for_provider(provider, key.as_deref()))
        .await
        .map_err(|e| e.to_string())??;
    if has_key {
        state.settings.set_ai_provider(provider);
    } else if state.settings.ai_provider() == provider {
        state.settings.set_ai_provider(ProviderId::Auto);
    }
    let snapshot = state.ai.settings_snapshot().await;
    emit_ai_ready(&app, snapshot.effective_ready);
    Ok(snapshot)
}

#[tauri::command]
async fn settings_save_provider_model(
    state: State<'_, AppState>,
    provider: ProviderId,
    model: Option<String>,
) -> Result<SettingsSnapshot, String> {
    state
        .settings
        .set_ai_model_for(provider, model.as_deref());
    Ok(state.ai.settings_snapshot().await)
}

#[tauri::command]
async fn settings_save_custom(
    app: AppHandle,
    state: State<'_, AppState>,
    address: Option<String>,
    format: Option<String>,
) -> Result<SettingsSnapshot, String> {
    if let Some(addr) = address {
        state.settings.set_ai_address(Some(&addr));
    }
    if let Some(fmt) = format {
        state.settings.set_ai_format(Some(&fmt));
    }
    let snapshot = state.ai.settings_snapshot().await;
    emit_ai_ready(&app, snapshot.effective_ready);
    Ok(snapshot)
}

#[tauri::command]
async fn settings_connect_openrouter(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SettingsSnapshot, String> {
    let app_for_open = app.clone();
    let key = oauth::connect_openrouter(move |auth_url| {
        app_for_open
            .opener()
            .open_url(&auth_url, None::<&str>)
            .map_err(|e| format!("Could not open browser for OpenRouter sign-in: {e}"))
    })
    .await?;

    let creds = Arc::clone(&state.credentials);
    tokio::task::spawn_blocking(move || {
        creds.save_for_provider(ProviderId::Openrouter, Some(&key))
    })
    .await
    .map_err(|e| e.to_string())??;

    state.settings.set_ai_provider(ProviderId::Openrouter);
    if let Some(win) = app.get_webview_window("settings") {
        let _ = win.set_focus();
    }
    let snapshot = state.ai.settings_snapshot().await;
    emit_ai_ready(&app, snapshot.effective_ready);
    Ok(snapshot)
}

#[tauri::command]
async fn settings_download_local_model(
    app: AppHandle,
    state: State<'_, AppState>,
    model_id: String,
) -> Result<SettingsSnapshot, String> {
    let app_for_progress = app.clone();
    state
        .local_runtime
        .download_model(&model_id, move |progress| {
            let _ = app_for_progress.emit("proofwrite://local-model-progress", &progress);
        })
        .await?;

    state
        .settings
        .set_ai_model_for(ProviderId::Builtin, Some(&model_id));
    state.settings.set_ai_provider(ProviderId::Builtin);
    let snapshot = state.ai.settings_snapshot().await;
    emit_ai_ready(&app, snapshot.effective_ready);
    Ok(snapshot)
}

#[tauri::command]
fn settings_cancel_local_download(state: State<'_, AppState>) -> bool {
    state.local_runtime.cancel_download()
}

#[tauri::command]
async fn settings_delete_local_model(
    app: AppHandle,
    state: State<'_, AppState>,
    model_id: String,
) -> Result<SettingsSnapshot, String> {
    state.local_runtime.delete_model(&model_id).await?;

    let remaining = state.local_runtime.first_installed_tier_id();
    if state.settings.ai_model_for(ProviderId::Builtin).as_deref() == Some(model_id.as_str()) {
        state
            .settings
            .set_ai_model_for(ProviderId::Builtin, remaining.as_deref());
    }
    if remaining.is_none() && state.settings.ai_provider() == ProviderId::Builtin {
        state.settings.set_ai_provider(ProviderId::Auto);
    }

    let snapshot = state.ai.settings_snapshot().await;
    emit_ai_ready(&app, snapshot.effective_ready);
    Ok(snapshot)
}

#[tauri::command]
fn settings_open_help_url(app: AppHandle, url: String) -> Result<(), String> {
    if !is_allowed_settings_url(&url) {
        return Err("Unsupported settings help URL.".into());
    }
    app.opener()
        .open_url(&url, None::<&str>)
        .map_err(|e| format!("Could not open browser: {e}"))
}

#[tauri::command]
async fn settings_save_key(
    app: AppHandle,
    state: State<'_, AppState>,
    key: Option<String>,
) -> Result<SettingsSnapshot, String> {
    let creds = Arc::clone(&state.credentials);
    tokio::task::spawn_blocking(move || creds.save(key.as_deref()))
        .await
        .map_err(|e| e.to_string())??;
    let snapshot = state.ai.settings_snapshot().await;
    emit_ai_ready(&app, snapshot.effective_ready);
    Ok(snapshot)
}

#[tauri::command]
async fn settings_save_ai(
    app: AppHandle,
    state: State<'_, AppState>,
    address: Option<String>,
    model: Option<String>,
    format: Option<String>,
) -> Result<SettingsSnapshot, String> {
    if let Some(addr) = address {
        state.settings.set_ai_address(Some(&addr));
    }
    if let Some(m) = model {
        state.settings.set_ai_model(Some(&m));
    }
    if let Some(fmt) = format {
        state.settings.set_ai_format(Some(&fmt));
    }
    let snapshot = state.ai.settings_snapshot().await;
    emit_ai_ready(&app, snapshot.effective_ready);
    Ok(snapshot)
}

#[tauri::command]
fn theme_get(state: State<'_, AppState>) -> Option<OmarchyPalette> {
    active_omarchy_palette(&state.settings)
}

#[tauri::command]
fn menu_toggle(window: WebviewWindow) {
    #[cfg(target_os = "linux")]
    {
        if window.is_menu_visible().unwrap_or(false) {
            let _ = window.hide_menu();
        } else {
            let _ = window.show_menu();
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = window;
    }
}

#[tauri::command]
fn window_action(app: AppHandle, window: WebviewWindow, action: String) {
    match action.as_str() {
        "new" => {
            let _ = open_document_window(&app, DocumentStart::Blank);
        }
        "close" => {
            let _ = window.close();
        }
        "quit" => {
            request_app_quit(app);
        }
        _ => {}
    }
}

#[tauri::command]
async fn settings_save_sound(
    app: AppHandle,
    state: State<'_, AppState>,
    sound: bool,
) -> Result<SettingsSnapshot, String> {
    let mut patch = HashMap::new();
    patch.insert("sound".into(), json!(sound));
    state.settings.update_interface(patch);
    let _ = app.emit("proofwrite://settings-changed", json!({ "sound": sound }));
    Ok(state.ai.settings_snapshot().await)
}

#[tauri::command]
async fn settings_save_omarchy_theme(
    app: AppHandle,
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<SettingsSnapshot, String> {
    let mut patch = HashMap::new();
    patch.insert("omarchyTheme".into(), json!(enabled));
    state.settings.update_interface(patch);
    let palette = active_omarchy_palette(&state.settings);
    sync_windows_theme(&app, palette.as_ref());
    Ok(state.ai.settings_snapshot().await)
}

#[tauri::command]
async fn ai_list_models(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    Ok(state.ai.list_models().await)
}

#[tauri::command]
async fn ai_list_models_for(
    state: State<'_, AppState>,
    provider: ProviderId,
) -> Result<Vec<ModelOption>, String> {
    Ok(state.ai.list_models_for(provider).await)
}

#[tauri::command]
async fn ai_test_connection(state: State<'_, AppState>) -> Result<String, String> {
    Ok(state.ai.test_connection().await)
}

// MARK: - CLI Argument Parsing

fn parse_cli_file_args<I, S>(args: I, base_dir: Option<&Path>) -> Vec<PathBuf>
where
    I: IntoIterator<Item = S>,
    S: AsRef<std::ffi::OsStr>,
{
    args.into_iter()
        .skip(1)
        .filter_map(|arg| {
            let os = arg.as_ref();
            let s = os.to_str()?;
            if s.starts_with('-') || s.is_empty() {
                return None;
            }
            let raw = PathBuf::from(os);
            let path = if raw.is_relative() {
                match base_dir {
                    Some(dir) => dir.join(&raw),
                    None => raw,
                }
            } else {
                raw
            };
            if path.is_file() || is_openable_extension(&path) {
                Some(path)
            } else {
                None
            }
        })
        .collect()
}

fn cli_file_args() -> Vec<PathBuf> {
    parse_cli_file_args(std::env::args_os(), None)
}

#[cfg(target_os = "linux")]
fn spawn_omarchy_theme_watcher(
    app_theme: AppHandle,
    settings_theme: Arc<AppSettings>,
    last_theme: Arc<Mutex<Option<OmarchyPalette>>>,
) {
    use notify::{EventKind, RecursiveMode, Watcher};

    let initial_dirs = omarchy::watch_dirs();
    if initial_dirs.is_empty() {
        return;
    }

    tauri::async_runtime::spawn(async move {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<()>();
        let mut watcher = match notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            if let Ok(event) = res {
                if !matches!(event.kind, EventKind::Access(_)) {
                    let _ = tx.send(());
                }
            }
        }) {
            Ok(w) => w,
            Err(err) => {
                eprintln!("[omarchy] could not start theme watcher: {err}");
                return;
            }
        };

        let mut watched = std::collections::HashSet::<PathBuf>::new();
        for dir in initial_dirs {
            if watcher.watch(&dir, RecursiveMode::NonRecursive).is_ok() {
                watched.insert(dir);
            }
        }
        if watched.is_empty() {
            return;
        }

        while rx.recv().await.is_some() {
            // Coalesce bursty symlink + file writes from `omarchy-theme-set`.
            tokio::time::sleep(std::time::Duration::from_millis(120)).await;
            while rx.try_recv().is_ok() {}

            for dir in omarchy::watch_dirs() {
                if !watched.contains(&dir) && watcher.watch(&dir, RecursiveMode::NonRecursive).is_ok() {
                    watched.insert(dir);
                }
            }

            let current = active_omarchy_palette(&settings_theme);
            let changed = {
                let last = last_theme.lock().unwrap();
                *last != current
            };
            if changed {
                sync_windows_theme(&app_theme, current.as_ref());
            }
        }
    });
}

// MARK: - App Bootstrap

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let state = AppState::new();

    let builder = tauri::Builder::default();
    #[cfg(target_os = "linux")]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, argv, cwd| {
        let base_dir = (!cwd.is_empty()).then_some(Path::new(&cwd));
        let paths = parse_cli_file_args(&argv, base_dir);
        if !paths.is_empty() {
            let front = active_document_label(app);
            for path in paths {
                open_file_path(app, path, front.as_deref());
            }
            return;
        }
        if let Some(label) = active_document_label(app) {
            if let Some(win) = app.get_webview_window(&label) {
                let _ = win.unminimize();
                let _ = win.show();
                let _ = win.set_focus();
                return;
            }
        }
        let start = app.state::<AppState>().untitled_start();
        let _ = open_document_window(app, start);
    }));

    let app = builder
        .manage(state)
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .invoke_handler(tauri::generate_handler![
            app_info,
            app_ready,
            settings_get,
            settings_set,
            clipboard_write,
            browser_open,
            about_open,
            doc_start,
            doc_state,
            draft_write,
            file_open,
            file_save,
            doc_save_reply,
            ai_start,
            ai_cancel,
            ai_model,
            page_log,
            settings_window_open,
            settings_snapshot,
            settings_refresh_providers,
            settings_select_provider,
            settings_save_provider_key,
            settings_save_provider_model,
            settings_save_custom,
            settings_connect_openrouter,
            settings_download_local_model,
            settings_cancel_local_download,
            settings_delete_local_model,
            settings_open_help_url,
            settings_save_key,
            settings_save_ai,
            settings_save_sound,
            settings_save_omarchy_theme,
            theme_get,
            menu_toggle,
            window_action,
            ai_list_models,
            ai_list_models_for,
            ai_test_connection,
        ])
        .setup(|app| {
            let handle = app.handle();
            let state = app.state::<AppState>();

            let (app_menu, handles) = build_menu(handle, &state.settings)?;
            app.set_menu(app_menu)?;
            *state.menu_handles.lock().unwrap() = Some(handles);

            // Pre-warm CLI and local provider probes on launch so Settings opens immediately.
            let ai_preload = Arc::clone(&state.ai);
            let app_preload = handle.clone();
            tauri::async_runtime::spawn(async move {
                let snapshot = ai_preload.settings_snapshot_fresh().await;
                emit_ai_ready(&app_preload, snapshot.effective_ready);
            });

            #[cfg(target_os = "linux")]
            spawn_omarchy_theme_watcher(
                handle.clone(),
                Arc::clone(&state.settings),
                Arc::clone(&state.last_theme),
            );

            app.on_menu_event(|app, event| {
                let id = event.id().as_ref();
                match id {
                    "app:about" => {
                        open_about_card(app);
                    }
                    "app:settings" => {
                        let _ = open_settings_window(app);
                    }
                    "app:quit" => {
                        request_app_quit(app.clone());
                    }
                    "file:new" => {
                        let _ = open_document_window(app, DocumentStart::Blank);
                    }
                    "file:open" => {
                        let front = active_document_label(app);
                        choose_and_open(app.clone(), front);
                    }
                    "file:close" => {
                        if let Some(label) = active_document_label(app) {
                            if let Some(win) = app.get_webview_window(&label) {
                                let _ = win.close();
                            }
                        } else if let Some(win) = app.get_webview_window("settings") {
                            let _ = win.close();
                        }
                    }
                    "file:save" => {
                        if let Some(label) = active_document_label(app) {
                            if let Some(win) = app.get_webview_window(&label) {
                                let _ = win.emit("proofwrite://menu-command", json!({ "name": "save" }));
                            }
                        }
                    }
                    "file:save-as" => {
                        if let Some(label) = active_document_label(app) {
                            if let Some(win) = app.get_webview_window(&label) {
                                let _ = win.emit("proofwrite://menu-command", json!({ "name": "save-as" }));
                            }
                        }
                    }
                    "help:welcome" => {
                        let _ = open_document_window(app, DocumentStart::Welcome);
                    }
                    "recent:clear" => {
                        let state = app.state::<AppState>();
                        state.settings.clear_recents();
                        state.refresh_recents_menu(app);
                    }
                    other if other.starts_with("recent:") => {
                        if let Ok(index) = other["recent:".len()..].parse::<usize>() {
                            let path = app.state::<AppState>().settings.recents().get(index).cloned();
                            if let Some(path) = path {
                                let front = active_document_label(app);
                                open_file_path(app, path, front.as_deref());
                            }
                        }
                    }
                    other if other.starts_with("cmd:") => {
                        let cmd_name = &other["cmd:".len()..];
                        if let Some(label) = active_document_label(app) {
                            if let Some(win) = app.get_webview_window(&label) {
                                let _ = win.emit("proofwrite://menu-command", json!({ "name": cmd_name }));
                            }
                        }
                    }
                    _ => {}
                }
            });

            // 1. Recover unsaved drafts from before a crash.
            for draft in state.store.drafts() {
                let _ = open_document_window(handle, DocumentStart::Recovered(draft));
            }

            // 2. Open any files passed on the command line or queued by macOS before launch.
            let mut to_open = cli_file_args();
            {
                let mut queued = state.queued_opens.lock().unwrap();
                to_open.append(&mut queued);
            }
            state.launched.store(true, Ordering::SeqCst);
            for path in to_open {
                open_file_path(handle, path, None);
            }

            // 3. If no document window opened yet, restore saved files open when the app last quit,
            //    or fall back to the welcome piece (first run) or a blank page.
            let has_docs = !state.documents.lock().unwrap().is_empty();
            if !has_docs && state.settings.welcomed() {
                for path in state.settings.open_files() {
                    if path.is_file() {
                        if let Ok(text) = state.store.read(&path) {
                            let _ = open_document_window(
                                handle,
                                DocumentStart::File {
                                    path: normalize_path(&path),
                                    text,
                                },
                            );
                        }
                    }
                }
                state.persist_open_files();
            }
            let has_docs = !state.documents.lock().unwrap().is_empty();
            if !has_docs {
                let start = state.untitled_start();
                let _ = open_document_window(handle, start);
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            let label = window.label().to_string();
            if !label.starts_with("doc-") {
                return;
            }
            match event {
                WindowEvent::Focused(true) => {
                    window.app_handle().state::<AppState>().sync_menu_for_window(&label);
                }
                WindowEvent::Resized(size) => {
                    if size.width > 0
                        && size.height > 0
                        && !window.is_minimized().unwrap_or(false)
                        && !window.is_fullscreen().unwrap_or(false)
                    {
                        let scale = window.scale_factor().ok().unwrap_or(1.0).max(0.5);
                        let w = size.width as f64 / scale;
                        let h = size.height as f64 / scale;
                        if w >= MIN_WIDTH && h >= MIN_HEIGHT {
                            *window.app_handle().state::<AppState>().last_window_size.lock().unwrap() =
                                Some((w, h));
                        }
                    }
                }
                WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) => {
                    let app = window.app_handle();
                    for path in paths {
                        if path.is_file() && is_openable_extension(path) {
                            open_file_path(app, path.clone(), Some(&label));
                        }
                    }
                }
                WindowEvent::CloseRequested { api, .. } => {
                    let app = window.app_handle().clone();
                    let state = app.state::<AppState>();
                    let should_prompt = {
                        let docs = state.documents.lock().unwrap();
                        docs.get(&label)
                            .map(|d| d.dirty && !d.allow_close)
                            .unwrap_or(false)
                    };
                    if should_prompt {
                        api.prevent_close();
                        tauri::async_runtime::spawn(async move {
                            if confirm_close_window(&app, &label).await {
                                if let Some(win) = app.get_webview_window(&label) {
                                    let _ = win.close();
                                }
                            }
                        });
                    }
                }
                WindowEvent::Destroyed => {
                    let app = window.app_handle();
                    let state = app.state::<AppState>();
                    state.ai.cancel_all(&label);
                    state.documents.lock().unwrap().remove(&label);
                    if !state.quitting.load(Ordering::SeqCst)
                        && !state.allow_exit.load(Ordering::SeqCst)
                    {
                        state.persist_open_files();
                        state.persist_window_size();
                    }
                }
                _ => {}
            }
        })
        .build(tauri::generate_context!())
        .expect("error while building Proofwrite");

    app.run(|app_handle, event| match event {
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        RunEvent::Opened { urls } => {
            let state = app_handle.state::<AppState>();
            let launched = state.launched.load(Ordering::SeqCst);
            for url in urls {
                if let Ok(path) = url.to_file_path() {
                    if launched {
                        open_file_path(app_handle, path, None);
                    } else {
                        state.queued_opens.lock().unwrap().push(path);
                    }
                }
            }
        }
        #[cfg(target_os = "macos")]
        RunEvent::Reopen {
            has_visible_windows: false,
            ..
        } => {
            let start = app_handle.state::<AppState>().untitled_start();
            let _ = open_document_window(app_handle, start);
        }
        RunEvent::ExitRequested { api, .. } => {
            let state = app_handle.state::<AppState>();
            if state.allow_exit.load(Ordering::SeqCst) {
                return;
            }
            let has_dirty = state
                .documents
                .lock()
                .unwrap()
                .values()
                .any(|d| d.dirty);
            if has_dirty {
                api.prevent_exit();
                request_app_quit(app_handle.clone());
            } else {
                state.persist_open_files();
                state.persist_window_size();
                state.quitting.store(true, Ordering::SeqCst);
            }
        }
        RunEvent::Exit => {
            app_handle.state::<AppState>().local_runtime.shutdown_now();
        }
        _ => {}
    });
}

#[cfg(test)]
mod tests {
    use super::{is_allowed_browser_url, parse_cli_file_args};
    use std::path::PathBuf;
    use tempfile::TempDir;
    use url::Url;

    #[test]
    fn browser_open_allowlist_permits_post_and_credit_urls_only() {
        for allowed in [
            "https://x.com/intent/post?text=hello",
            "https://x.com/jasonfried/status/2105403067793584590",
            "https://github.com/joeysim/write-on-replica",
            "https://github.com/presssedkey/proofwrite",
            "https://github.com/presssedkey/proofwrite/blob/main/LICENSE",
            "https://proofwrite.app",
            "https://proofwrite.app/",
        ] {
            let url = Url::parse(allowed).unwrap();
            assert!(is_allowed_browser_url(&url), "expected allowed: {allowed}");
        }

        for rejected in [
            "http://proofwrite.app/",
            "https://evil.example.com/",
            "https://x.com/other/status/123",
            "https://github.com/someone/else",
            "file:///etc/passwd",
        ] {
            let url = Url::parse(rejected).unwrap();
            assert!(!is_allowed_browser_url(&url), "expected rejected: {rejected}");
        }
    }

    #[test]
    fn parses_cli_file_args_resolving_relative_paths_against_cwd() {
        let dir = TempDir::new().unwrap();
        let plain = dir.path().join("README");
        std::fs::write(&plain, "hello").unwrap();

        let args = [
            "proofwrite",
            "--flag",
            "",
            "notes.md",
            "README",
            "missing.png",
            "/abs/essay.txt",
        ];
        let parsed = parse_cli_file_args(args, Some(dir.path()));
        assert_eq!(
            parsed,
            vec![
                dir.path().join("notes.md"),
                plain,
                PathBuf::from("/abs/essay.txt"),
            ]
        );
    }
}
