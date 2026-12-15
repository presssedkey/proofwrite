#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(target_os = "linux")]
fn apply_linux_webkit_workarounds() {
    // WebKitGTK 4.1 frequently renders blank or crashes on NVIDIA Wayland (including
    // Hyprland/Omarchy) under the DMA-BUF renderer. Fall back automatically when an
    // NVIDIA kernel module is loaded under Wayland unless the user overrode the flag.
    let on_wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
    let has_nvidia = std::path::Path::new("/sys/module/nvidia").exists();
    if on_wayland && has_nvidia && std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    }
}

fn main() {
    #[cfg(target_os = "linux")]
    apply_linux_webkit_workarounds();

    proofwrite_lib::run();
}
