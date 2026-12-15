<img src="assets/icon.svg" width="64" height="64" alt="Proofwrite icon">

# Proofwrite

Cross-platform desktop writing studio for **macOS** and **Linux** ([proofwrite.app](https://proofwrite.app)), completely inspired by [Jason Fried's Write_On posts on X](https://x.com/jasonfried/status/2105403067793584590) and built with **Tauri v2** (Rust backend + vanilla HTML/CSS/ES-module editor frontend) on top of [Joey Simhon's `write-on-replica`](https://github.com/joeysim/write-on-replica).

> **Credits & Independence:** The visual design, craft, and interaction model behind Proofwrite—the midnight palette, typography, inline alternatives, ghosted drafts, overflow scratchpad, and Proof passes—come straight from **Jason Fried's Write_On**, and the editor foundation grew directly out of **Joey Simhon's** generous open-source work in [`joeysim/write-on-replica`](https://github.com/joeysim/write-on-replica). Proofwrite is a free, MIT-licensed independent desktop app (not affiliated with 37signals) with its own name so it never steps on Jason's. When Jason ships his official Write_On release, we’ll link to it prominently right here.

## Download & Website

- **Website & Docs**: [proofwrite.app](https://proofwrite.app/) (source in `site/`)
- **macOS**: Signed Universal `.dmg` from [GitHub Releases](https://github.com/presssedkey/proofwrite/releases/latest) or `brew install --cask presssedkey/tap/proofwrite`
- **Omarchy / Arch & Linux**:
  ```bash
  curl -fsSL https://proofwrite.app/install.sh | sh
  ```
  *(Detects Omarchy/Arch `.pkg.tar.zst`, Debian/Ubuntu `.deb`, Fedora `.rpm`, or `.AppImage` and verifies SHA-256 checksums. See [`docs/RELEASING.md`](docs/RELEASING.md) for release & signing setup.)*

## Features

- **Distraction-free Markdown editor** with inline word/sentence/paragraph alternatives, ghosted drafts, overflow scratchpad, Proof passes (trims, typos, marks), auto-fading edge chrome while typing, read mode, source view, Copy as HTML (`Ctrl+Shift+C` / `Cmd+Shift+C`), persistent View text zoom (`Cmd+` / `Cmd-` / `Cmd+0`), and canvas particle/audio effects.
- **Native desktop files (macOS & Linux)**:
  - Native Open / Save / Save As dialogs (`tauri-plugin-dialog`) with atomic local file reads/writes preserving symlinks and Unix permissions.
  - Opens `.md`, `.markdown`, and `.txt` files via OS file associations (double-click, CLI arguments, and macOS open-file events).
  - External-modification conflict detection, unsaved-changes close/quit prompts, recent documents menu, and crash-recovery drafts.
- **Rust AI client over Tauri IPC (`reqwest` + `tauri::ipc::Channel`)**:
  - Supports **Built-in offline AI** (on-demand static `proofwrite-llama-server` sidecar + 1-click resumable GGUF download with RAM-based `Standard` / `Thorough` tier recommendation and idle auto-shutdown), signed-in CLI subscriptions (**Claude Code**, **ChatGPT / Codex**, **Antigravity**, **Gemini CLI**, **Grok CLI**), 1-click **OpenRouter** browser OAuth, direct API keys (**Anthropic**, **OpenAI**, **Google Gemini**, **xAI / Grok**, **DeepSeek**, **Moonshot / Kimi**, **Z.ai / GLM**), local servers (**Ollama**, **LM Studio**), and **Custom** OpenAI/Anthropic-compatible endpoints (including LAN endpoints over private HTTP).
  - Preloads provider status at launch, shows curated writing models by default with a `Show all models` option, learns API parameter fallbacks (`max_tokens` → `max_completion_tokens`, `reasoning_effort`, Anthropic `output_config`), doubles thinking-budget room on cut-short responses, and supports live `/models` discovery and connection testing.
  - Stores API keys in the OS keyring (macOS Keychain / Linux Secret Service via `keyring`), with an automatic `0600`-permissioned local file fallback if no Secret Service daemon is running on Linux, plus provider environment and login-shell lookup.

## Project Layout

```text
├── src/                  # Vanilla HTML/CSS/ES modules frontend (Tauri frontendDist)
│   ├── index.html        # Editor window
│   ├── settings.html     # Native Settings window (Cmd+, on macOS / Ctrl+, on Linux)
│   ├── fonts/            # Bundled IBM Plex Mono & Caveat fonts
│   ├── styles/           # Editor, chrome, panels, popovers, proof, and settings CSS
│   └── *.js, doc/, ...   # Editor model, features, FX, and Tauri v2 IPC bridge (native.js)
├── src-tauri/            # Tauri v2 Rust shell
│   ├── tauri.conf.json   # App config, file associations, macOS & Linux bundle targets
│   ├── capabilities/     # Tauri v2 ACL permissions
│   ├── icons/            # macOS (.icns) and Linux (.png) icon assets
│   └── src/
│       ├── lib.rs        # Window lifecycle, OS open-file/CLI handling, IPC commands
│       ├── menu.rs       # Native menu bar & platform shortcuts
│       ├── files.rs      # Atomic file I/O, encoding fallbacks, crash-recovery drafts
│       ├── settings.rs   # Persistent JSON settings & recent documents
│       ├── credentials.rs# OS keyring + Linux 0600 fallback + env/login-shell resolution
│       ├── providers.rs  # Provider metadata, curated writing models, and URL allowlists
│       ├── oauth.rs      # OpenRouter PKCE OAuth browser sign-in flow
│       ├── cli_runner.rs # Subprocess probes and streaming for local AI CLIs
│       ├── ai_wire.rs    # OpenAI & Anthropic wire formats, SSE & JSON parsing
│       └── ai_client.rs  # Streaming reqwest client, probe cache, parameter fallback, model listing
└── tests/unit/           # Frontend unit tests (node --test)
```

## Development & Building

### Prerequisites

- **Rust** (`rustc` / `cargo`, 1.85+)
- **Node.js** (for local `@tauri-apps/cli` and JS unit tests)

#### macOS

- Xcode Command Line Tools (`xcode-select --install`)

#### Linux (Debian / Ubuntu)

```bash
sudo apt update
sudo apt install -y \
  libwebkit2gtk-4.1-dev \
  libgtk-3-dev \
  libayatana-appindicator3-dev \
  librsvg2-dev \
  patchelf \
  build-essential \
  pkg-config \
  libssl-dev
```

*(Fedora equivalent: `webkit2gtk4.1-devel gtk3-devel libappindicator-gtk3-devel librsvg2-devel patchelf`)*

#### Linux (Arch / Omarchy)

```bash
sudo pacman -S --needed webkit2gtk-4.1 gtk3 librsvg patchelf base-devel
```

### Commands

```bash
npm install
npm test          # Runs both JS unit tests (node --test) and Rust unit tests (cargo test)
npm run dev       # Launches the desktop app in development mode
npm run build     # Builds native bundles (macOS: .app + .dmg; Linux: AppImage + .deb + .rpm)
# To bundle the static built-in offline AI sidecar (used by release CI):
# scripts/build-llama-server.sh && npm run build -- -c src-tauri/tauri.local-ai.conf.json
# Note: in non-interactive macOS shells / CI without Finder Automation permission, use:
# CI=true npm run build
```

## Linux & WebKitGTK Notes

- **Keyring fallback**: On Linux desktops running GNOME Keyring or KWallet, API keys are stored via D-Bus Secret Service (`keyring` with pure-Rust `zbus` + `crypto-rust`, requiring no `libdbus-1-dev`). On minimal window managers or headless setups without a Secret Service daemon, Proofwrite automatically falls back to `~/.config/proofwrite/credentials.secret` with `0600` permissions and indicates this in Settings.
- **Wayland / NVIDIA GPU compositing**: Proofwrite automatically sets `WEBKIT_DISABLE_DMABUF_RENDERER=1` when `WAYLAND_DISPLAY` and `/sys/module/nvidia` are present (unless overridden). On other drivers exhibiting WebKitGTK 4.1 blank frames or flicker under Wayland DMABUF, launch with `WEBKIT_DISABLE_DMABUF_RENDERER=1 proofwrite`.
- **Hyprland / Omarchy**: On Linux, Proofwrite hides the GTK menu bar by default (press `F10` to show or hide it), tiles cleanly down to `420px` wide, opens Settings as a fixed-size `450×450` window so Hyprland floats it automatically, and follows your active Omarchy theme by default (uncheck **Follow Omarchy theme** in Settings to switch back to the midnight palette).
- **Web Audio**: Synthesized tick/boom/thump effects require GStreamer plugins (`gstreamer1.0-plugins-base`, `gstreamer1.0-plugins-good`) for WebKitGTK WebAudio; if unavailable, the audio engine degrades silently without affecting editing.
- **Shortcuts**: Document shortcuts (`Ctrl+Shift+R`, `Ctrl+Shift+A`, `Ctrl+Shift+G`, `Ctrl+/`, `Ctrl+B`, `Ctrl+I`, `Ctrl+U`, `Ctrl+Shift+C`, `Ctrl+Shift+D`, `Ctrl+Shift+X`, `Ctrl+Shift+L`, `Ctrl+Shift+P`, `Ctrl+?`) work identically on macOS and Linux. App-level shortcuts adapt per OS (`Cmd+N/O/S/Shift+S/Shift+C/W/Q/,` and `Cmd+`/`Cmd-`/`Cmd+0` on macOS; `Ctrl+N/O/S/Shift+S/W/Q/,`, `Ctrl+`/`Ctrl-`/`Ctrl+0`, and `F10` menu toggle on Linux).

## Uninstalling

To remove only a downloaded built-in model (2.7–5.7 GB) while keeping Proofwrite, open Settings (`Cmd+,` / `Ctrl+,`), choose **Built-in**, and click **Remove**.

To uninstall Proofwrite completely — including downloaded offline models, settings, crash-recovery drafts, and caches:

- **macOS (Homebrew)**:
  ```bash
  brew uninstall --cask --zap proofwrite
  ```
- **macOS (`.dmg` / manual)**:
  ```bash
  rm -rf "/Applications/Proofwrite.app" \
    "$HOME/Library/Application Support/proofwrite" \
    "$HOME/Library/Application Support/app.proofwrite.desktop" \
    "$HOME/Library/Caches/app.proofwrite.desktop" \
    "$HOME/Library/Preferences/app.proofwrite.desktop.plist" \
    "$HOME/Library/Saved Application State/app.proofwrite.desktop.savedState"
  ```
  *(If you saved API keys in Settings, remove them in Settings first or delete `app.proofwrite.desktop` entries in Keychain Access.)*
- **Linux**: remove the package (`sudo pacman -Rns proofwrite` / `proofwrite-bin`, `sudo apt purge proofwrite`, `sudo dnf remove proofwrite`, or delete the `.AppImage`), then delete local data and models:
  ```bash
  rm -rf "$HOME/.local/share/proofwrite" \
    "$HOME/.config/proofwrite" \
    "$HOME/.cache/app.proofwrite.desktop" \
    "$HOME/.local/share/app.proofwrite.desktop"
  ```
  *(Saved API keys in GNOME Keyring / KWallet, if any, live under `app.proofwrite.desktop`.)*

## Credits

- **[Jason Fried](https://x.com/jasonfried/status/2105403067793584590)** — for conceiving Write_On, designing its unmistakable visual aesthetic and calm writing workflow, sharing it publicly, and inspiring the entire "alternative control" approach to drafting and revising prose.
- **[Joey Simhon](https://github.com/joeysim/write-on-replica)** — for building `write-on-replica` in clean, dependency-free vanilla JS/HTML/CSS under the MIT license, which gave Proofwrite its editor core and made this cross-platform desktop app possible.

## Contributing

Bug fixes and performance improvements are welcome. Because Proofwrite is intentionally kept small and focused, new features are unlikely to be added. See [CONTRIBUTING.md](CONTRIBUTING.md) for details.

## License

[MIT](LICENSE)
