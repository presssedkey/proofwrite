# Proofwrite

Cross-platform desktop writing studio for macOS, Omarchy, and Linux (Tauri v2 Rust backend in `src-tauri/`, vanilla HTML/CSS/ES-module editor in `web/`, and static website in `site/`).

## Design boundaries

- **Do not redesign or restyle `web/`.** The desktop editor UI (`web/`) faithfully reproduces Jason Fried's original `Write_On` design, measurements, colors, and chrome (adapted from `joeysim/write-on-replica`). Only touch `web/styles/` or `web/index.html` for concrete bug fixes, accessibility/platform fixes, or Omarchy theme sync support. Do not run Impeccable redesigns against `web/` (`web/**` is intentionally excluded in `.impeccable/config.json`).
- **`DESIGN.md` applies to `site/` only.** Keep `site/` (`proofwrite.app`) zero-build vanilla HTML/CSS/JS, self-hosted fonts only, WCAG AA contrast, and free of em-dashes or AI filler copy.

## Verification

- Run `npm test` (or `npm run test:web` for frontend/site/packaging JS tests and `npm run test:rust` for Rust tests) before claiming changes pass.
- Serve `site/` locally with `npm run site:dev` (zero-dependency Rust server in `scripts/serve-site.rs`).
