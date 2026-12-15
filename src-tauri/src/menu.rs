use crate::settings::AppSettings;
use std::collections::HashMap;
use std::path::PathBuf;
#[cfg(not(target_os = "macos"))]
use tauri::menu::AboutMetadata;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Manager, Wry};

pub struct MenuHandles {
    pub recents_submenu: Submenu<Wry>,
    pub undo: MenuItem<Wry>,
    pub redo: MenuItem<Wry>,
    pub read: CheckMenuItem<Wry>,
    pub alternates: CheckMenuItem<Wry>,
    pub overflow: CheckMenuItem<Wry>,
    pub zoom_in: MenuItem<Wry>,
    pub zoom_out: MenuItem<Wry>,
    pub zoom_reset: MenuItem<Wry>,
}

pub fn build_menu(app: &AppHandle, settings: &AppSettings) -> tauri::Result<(Menu<Wry>, MenuHandles)> {
    let recents_submenu = Submenu::with_id(app, "submenu:recent", "Open Recent", true)?;
    populate_recents_submenu(app, &recents_submenu, &settings.recents())?;

    // On macOS, Cmd shortcuts come through the native menu bar. On Linux, the GTK menu bar
    // starts hidden and shortcuts.js owns Ctrl shortcuts so they work reliably without
    // duplicate firing when the menu is revealed with F10.
    #[cfg(target_os = "macos")]
    let (new_accel, open_accel, close_accel, save_accel, save_as_accel) = (
        Some("Cmd+N"),
        Some("Cmd+O"),
        Some("Cmd+W"),
        Some("Cmd+S"),
        Some("Cmd+Shift+S"),
    );
    #[cfg(not(target_os = "macos"))]
    let (new_accel, open_accel, close_accel, save_accel, save_as_accel): (
        Option<&str>,
        Option<&str>,
        Option<&str>,
        Option<&str>,
        Option<&str>,
    ) = (None, None, None, None, None);

    let file_new = MenuItem::with_id(app, "file:new", "New", true, new_accel)?;
    let file_open = MenuItem::with_id(app, "file:open", "Open…", true, open_accel)?;
    let file_close = MenuItem::with_id(app, "file:close", "Close", true, close_accel)?;
    let file_save = MenuItem::with_id(app, "file:save", "Save…", true, save_accel)?;
    let file_save_as = MenuItem::with_id(app, "file:save-as", "Save As…", true, save_as_accel)?;
    let file_post = MenuItem::with_id(app, "cmd:post", "Post to X", true, None::<&str>)?;

    #[cfg(target_os = "macos")]
    let file_menu = Submenu::with_items(
        app,
        "File",
        true,
        &[
            &file_new,
            &file_open,
            &recents_submenu,
            &PredefinedMenuItem::separator(app)?,
            &file_close,
            &file_save,
            &file_save_as,
            &PredefinedMenuItem::separator(app)?,
            &file_post,
        ],
    )?;

    #[cfg(not(target_os = "macos"))]
    let file_menu = {
        let settings_item =
            MenuItem::with_id(app, "app:settings", "Settings…", true, None::<&str>)?;
        let quit_item = MenuItem::with_id(app, "app:quit", "Quit Proofwrite", true, None::<&str>)?;
        Submenu::with_items(
            app,
            "File",
            true,
            &[
                &file_new,
                &file_open,
                &recents_submenu,
                &PredefinedMenuItem::separator(app)?,
                &file_save,
                &file_save_as,
                &PredefinedMenuItem::separator(app)?,
                &settings_item,
                &PredefinedMenuItem::separator(app)?,
                &file_post,
                &PredefinedMenuItem::separator(app)?,
                &file_close,
                &quit_item,
            ],
        )?
    };

    // Undo and Redo are managed by the document model in the frontend.
    // On Linux, leaving the accelerator off the GTK menu avoids stealing Ctrl+Z from inputs
    // and prevents double-firing with shortcuts.js; on macOS, Cmd+Z is routed cleanly.
    #[cfg(target_os = "macos")]
    let (undo_accel, redo_accel) = (Some("Cmd+Z"), Some("Cmd+Shift+Z"));
    #[cfg(not(target_os = "macos"))]
    let (undo_accel, redo_accel): (Option<&str>, Option<&str>) = (None, None);

    #[cfg(target_os = "macos")]
    let copy_html_accel = Some("Cmd+Shift+C");
    #[cfg(not(target_os = "macos"))]
    let copy_html_accel: Option<&str> = None;

    let undo = MenuItem::with_id(app, "cmd:undo", "Undo", false, undo_accel)?;
    let redo = MenuItem::with_id(app, "cmd:redo", "Redo", false, redo_accel)?;
    let copy_html = MenuItem::with_id(app, "cmd:copy-html", "Copy as HTML", true, copy_html_accel)?;

    let edit_menu = Submenu::with_items(
        app,
        "Edit",
        true,
        &[
            &undo,
            &redo,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::cut(app, None)?,
            &PredefinedMenuItem::copy(app, None)?,
            &copy_html,
            &PredefinedMenuItem::paste(app, None)?,
            &PredefinedMenuItem::select_all(app, None)?,
        ],
    )?;

    // On macOS, Cmd+B / Cmd+I come through the Format menu while Ctrl+B / Ctrl+I come through
    // shortcuts.js. On Linux, shortcuts.js owns Ctrl+B / Ctrl+I so the menu item has no duplicate
    // GTK accelerator.
    #[cfg(target_os = "macos")]
    let (bold_accel, italic_accel) = (Some("Cmd+B"), Some("Cmd+I"));
    #[cfg(not(target_os = "macos"))]
    let (bold_accel, italic_accel): (Option<&str>, Option<&str>) = (None, None);

    let fmt_bold = MenuItem::with_id(app, "cmd:bold", "Bold", true, bold_accel)?;
    let fmt_italic = MenuItem::with_id(app, "cmd:italic", "Italic", true, italic_accel)?;
    let format_menu = Submenu::with_items(app, "Format", true, &[&fmt_bold, &fmt_italic])?;

    let read = CheckMenuItem::with_id(app, "cmd:read", "Read Mode", true, false, None::<&str>)?;
    let alternates =
        CheckMenuItem::with_id(app, "cmd:alternates", "Alternates", true, true, None::<&str>)?;
    let overflow =
        CheckMenuItem::with_id(app, "cmd:overflow", "Overflow", true, false, None::<&str>)?;
    let source = MenuItem::with_id(app, "cmd:source", "Source", true, None::<&str>)?;

    #[cfg(target_os = "macos")]
    let (zoom_in_accel, zoom_out_accel, zoom_reset_accel) =
        (Some("Cmd+="), Some("Cmd+-"), Some("Cmd+0"));
    #[cfg(not(target_os = "macos"))]
    let (zoom_in_accel, zoom_out_accel, zoom_reset_accel): (
        Option<&str>,
        Option<&str>,
        Option<&str>,
    ) = (None, None, None);

    let zoom_in = MenuItem::with_id(app, "cmd:zoom-in", "Zoom In", true, zoom_in_accel)?;
    let zoom_out = MenuItem::with_id(app, "cmd:zoom-out", "Zoom Out", true, zoom_out_accel)?;
    let zoom_reset =
        MenuItem::with_id(app, "cmd:zoom-reset", "Actual Size", true, zoom_reset_accel)?;

    let view_menu = Submenu::with_items(
        app,
        "View",
        true,
        &[
            &read,
            &alternates,
            &PredefinedMenuItem::separator(app)?,
            &overflow,
            &source,
            &PredefinedMenuItem::separator(app)?,
            &zoom_in,
            &zoom_out,
            &zoom_reset,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::fullscreen(app, None)?,
        ],
    )?;

    let tools_alts = MenuItem::with_id(app, "cmd:alternatives", "Alternatives", true, None::<&str>)?;
    let tools_ai =
        MenuItem::with_id(app, "cmd:ai-alternatives", "AI Alternatives", true, None::<&str>)?;
    let tools_ghost =
        MenuItem::with_id(app, "cmd:ghost", "Ghost or Revive", true, None::<&str>)?;
    let tools_stash =
        MenuItem::with_id(app, "cmd:stash", "Stash in Overflow", true, None::<&str>)?;
    let tools_proof = MenuItem::with_id(app, "cmd:proof", "Proof", true, None::<&str>)?;

    let tools_menu = Submenu::with_items(
        app,
        "Tools",
        true,
        &[
            &tools_alts,
            &tools_ai,
            &PredefinedMenuItem::separator(app)?,
            &tools_ghost,
            &tools_stash,
            &PredefinedMenuItem::separator(app)?,
            &tools_proof,
        ],
    )?;

    let window_menu = Submenu::with_items(
        app,
        "Window",
        true,
        &[
            &PredefinedMenuItem::minimize(app, None)?,
            &PredefinedMenuItem::maximize(app, None)?,
        ],
    )?;

    let help_shortcuts =
        MenuItem::with_id(app, "cmd:shortcuts", "Keyboard Shortcuts", true, None::<&str>)?;
    let help_welcome =
        MenuItem::with_id(app, "help:welcome", "The Welcome Piece", true, None::<&str>)?;

    #[cfg(not(target_os = "macos"))]
    let about_meta = AboutMetadata {
        name: Some("Proofwrite".into()),
        version: Some(app.package_info().version.to_string()),
        authors: Some(vec![
            "Inspired by Jason Fried (Write_On)".into(),
            "Built on Joey Simhon (write-on-replica)".into(),
            "Proofwrite Contributors".into(),
        ]),
        copyright: Some("Copyright © 2026 Joey Simhon, Pressed Key".into()),
        license: Some(include_str!("../../LICENSE").into()),
        website: Some("https://proofwrite.app".into()),
        website_label: Some("proofwrite.app".into()),
        comments: Some(
            "A calm desktop writing studio for macOS and Linux. Inspired by Jason Fried's Write_On and built on Joey Simhon's write-on-replica."
                .into(),
        ),
        ..Default::default()
    };

    #[cfg(target_os = "macos")]
    let help_menu = Submenu::with_items(
        app,
        "Help",
        true,
        &[&help_shortcuts, &help_welcome],
    )?;

    #[cfg(not(target_os = "macos"))]
    let help_menu = Submenu::with_items(
        app,
        "Help",
        true,
        &[
            &help_shortcuts,
            &help_welcome,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::about(app, Some("About Proofwrite"), Some(about_meta))?,
        ],
    )?;

    #[cfg(target_os = "macos")]
    let menu = {
        let about_item =
            MenuItem::with_id(app, "app:about", "About Proofwrite", true, None::<&str>)?;
        let settings_item =
            MenuItem::with_id(app, "app:settings", "Settings…", true, Some("Cmd+,"))?;
        let quit_item = MenuItem::with_id(app, "app:quit", "Quit Proofwrite", true, Some("Cmd+Q"))?;
        let app_menu = Submenu::with_items(
            app,
            "Proofwrite",
            true,
            &[
                &about_item,
                &PredefinedMenuItem::separator(app)?,
                &settings_item,
                &PredefinedMenuItem::separator(app)?,
                &PredefinedMenuItem::services(app, None)?,
                &PredefinedMenuItem::separator(app)?,
                &PredefinedMenuItem::hide(app, None)?,
                &PredefinedMenuItem::hide_others(app, None)?,
                &PredefinedMenuItem::show_all(app, None)?,
                &PredefinedMenuItem::separator(app)?,
                &quit_item,
            ],
        )?;
        Menu::with_items(
            app,
            &[
                &app_menu,
                &file_menu,
                &edit_menu,
                &format_menu,
                &view_menu,
                &tools_menu,
                &window_menu,
                &help_menu,
            ],
        )?
    };

    #[cfg(not(target_os = "macos"))]
    let menu = Menu::with_items(
        app,
        &[
            &file_menu,
            &edit_menu,
            &format_menu,
            &view_menu,
            &tools_menu,
            &window_menu,
            &help_menu,
        ],
    )?;

    let handles = MenuHandles {
        recents_submenu,
        undo,
        redo,
        read,
        alternates,
        overflow,
        zoom_in,
        zoom_out,
        zoom_reset,
    };
    sync_zoom_menu(&handles, settings.text_size());
    Ok((menu, handles))
}

pub fn populate_recents_submenu(
    app: &AppHandle,
    submenu: &Submenu<Wry>,
    recents: &[PathBuf],
) -> tauri::Result<()> {
    let existing = submenu.items()?;
    for item in existing {
        let _ = submenu.remove(&item);
    }

    for (index, path) in recents.iter().enumerate() {
        let label = path
            .file_name()
            .and_then(|s| s.to_str())
            .map(String::from)
            .unwrap_or_else(|| path.to_string_lossy().to_string());
        let item = MenuItem::with_id(app, format!("recent:{index}"), label, true, None::<&str>)?;
        submenu.append(&item)?;
    }

    if !recents.is_empty() {
        submenu.append(&PredefinedMenuItem::separator(app)?)?;
    }
    let clear = MenuItem::with_id(
        app,
        "recent:clear",
        "Clear Menu",
        !recents.is_empty(),
        None::<&str>,
    )?;
    submenu.append(&clear)?;
    Ok(())
}

pub fn sync_menu_state(
    handles: &MenuHandles,
    flags: &HashMap<String, bool>,
    can: &HashMap<String, bool>,
) {
    let _ = handles.undo.set_enabled(*can.get("undo").unwrap_or(&false));
    let _ = handles.redo.set_enabled(*can.get("redo").unwrap_or(&false));
    let _ = handles.read.set_checked(*flags.get("read").unwrap_or(&false));
    let _ = handles
        .alternates
        .set_checked(*flags.get("alternates").unwrap_or(&true));
    let _ = handles
        .overflow
        .set_checked(*flags.get("overflow").unwrap_or(&false));
}

pub fn sync_zoom_menu(handles: &MenuHandles, text_size: f64) {
    let _ = handles.zoom_in.set_enabled(text_size < 32.0);
    let _ = handles.zoom_out.set_enabled(text_size > 14.0);
    let _ = handles.zoom_reset.set_enabled((text_size - 20.0).abs() > 0.5);
}

pub fn active_document_label(app: &AppHandle) -> Option<String> {
    let mut fallback = None;
    for (label, window) in app.webview_windows() {
        if !label.starts_with("doc-") {
            continue;
        }
        if window.is_focused().unwrap_or(false) {
            return Some(label);
        }
        fallback = Some(label);
    }
    fallback
}
