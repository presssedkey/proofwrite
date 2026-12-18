# Proofwrite

Cross-platform desktop writing studio for macOS, Omarchy, and Linux (`presssedkey/proofwrite`, bundle ID `app.proofwrite.desktop`, website `https://proofwrite.app/`).

## Identity and scope

- **Independent homage:** MIT-licensed desktop app inspired by Jason Fried's `Write_On` (always spell with the underscore `Write_On` in credits, UI, and docs) and built on Joey Simhon's `write-on-replica`. State clearly that it is unaffiliated with 37signals and link to Jason's official release when it ships.
- **Stay small:** Proofwrite is intentionally minimal. Favor bug fixes, polish, and faithfulness to `Write_On` over new editor features (see `CONTRIBUTING.md`).
- **AI never rewrites prose:** Proof passes only propose reversible ghost cuts (10% to 50% trims), ask before fixing typos, or attach read-only editorial marks (prose passes plus argument passes: contradictions, unsourced claims, and objections). In the Alternatives panel, writers can type `??` for blind options, `? <cue>` + Return for one-shot directional steer, and toggle `Diff` (or press `Ctrl+D`) for a transient word-level before/after preview in place. Keep parsers (`src/ai/parse.js`) resilient to self-correcting models by reading the final JSON object.

## Architecture and design boundaries

The repo has three zero-bundler surfaces:

- **`src/` (Desktop editor UI, Tauri `frontendDist`):** Vanilla HTML, CSS, and ES modules with no build step. Preserves `Write_On`'s measurements, colors, and chrome. Only modify `src/styles/` or `src/index.html` for concrete bug fixes, platform/accessibility fixes, auto-fade edge chrome (`src/features/autofade.js`), or Omarchy theme sync (`src/theme.js`). Keep `src/**` ignored in `.impeccable/config.json` and do not run Impeccable redesigns on `src/`.
  - Files save as plain UTF-8 Markdown with `<!-- overflow -->` and `<!-- proofwrite ... -->` trailing HTML comments (`src/doc/format.js`).
  - The Welcome Piece (`src/sample.js`) acts as an interactive sandbox until the user explicitly saves it.
- **`src-tauri/` (Rust backend):** Owns atomic local file I/O (preserving symlinks and permissions), native menus (`menu.rs`), OS keyring plus Linux `0600` file fallback (`credentials.rs`), AI HTTP/CLI streaming (`ai_client.rs`, `cli_runner.rs`, `providers.rs`), live Omarchy theme sync (`omarchy.rs`, enabled by default, watching `~/.config/omarchy/current/theme/colors.toml` with `alacritty.toml` fallback), and built-in offline AI (`local_runtime.rs`, RAM-aware Standard 2.7 GB / Thorough 5.7 GB tiers backed by the `proofwrite-llama-server` sidecar in `src-tauri/tauri.local-ai.conf.json` and `scripts/build-llama-server.sh`).
- **`site/` (Static website at `proofwrite.app`):** Zero-build vanilla HTML/CSS/JS with self-hosted `IBM Plex Mono` and `Caveat` fonts only. Read `DESIGN.md` before changing `site/` layout, tokens, or components.
  - Canonical manual lives at `site/guide/index.html` (`/guide/`); keep `site/docs/index.html` as a `noindex` redirect stub that preserves `#hash` anchors.
  - Keep site copy plain, concrete, WCAG AA (`>= 4.5:1`), and free of em-dashes, en-dashes, and AI filler (`unslop`). Keep `site/llms.txt`, `site/sitemap.xml`, and JSON-LD in sync when facts, paths, or install/uninstall steps change.

## Platform and shortcut conventions

- **Shortcuts:** Writing shortcuts (`Ctrl+Shift+A/G/R/L/D/H/X`, `Ctrl+P`, `Ctrl+/`, `Ctrl+B/I/U`, `Ctrl+?`, plus unlisted `Ctrl+Shift+P` for Proof) use `Ctrl` on both macOS and Linux. App-level shortcuts (`New`, `Open`, `Save`, `Save As`, `Close`, `Quit`, `Settings`, `Zoom`, `Copy as HTML`) adapt to `Cmd` on macOS and `Ctrl` on Linux.
- **Linux and Omarchy:** The GTK menu bar starts hidden (`F10` toggles it), `src/features/shortcuts.js` owns Linux `Ctrl` app accelerators so they work while hidden without double-firing when shown, windows tile down to `420px` wide, and Settings opens as a fixed `450x450` floating window. Linux/Omarchy behaviors have not yet been smoke-tested on a physical Omarchy machine; keep Linux guards covered by unit tests.
- **Data paths and uninstall:** When changing app data, cache, or offline-model directories, update `packaging/homebrew/proofwrite.rb.tmpl` (`zap`) and `site/guide/index.html#uninstall` together.

## AI models, benchmarks, and releases

- **Recommended writing models:** `.github/workflows/update-recommended-models.yml` runs twice monthly via `scripts/update-recommended-models.mjs` and `scripts/ci-eval-recommended.mjs` (live OpenRouter eval with gated auto-merge). When changing prompts or proposal/parse logic (`src/ai/`, `src/doc/proposal.js`), run `npm run bench:prompts` (`scripts/benchmark-prompts.mjs` + `scripts/benchmark-corpus.mjs`) to verify EN/ES quality.
- **Releases and Pages:** Read `docs/RELEASING.md` before editing `.github/workflows/release.yml`, signing config, or `packaging/`. Keep the semver version aligned across `package.json`, `src-tauri/Cargo.toml`, and `src-tauri/tauri.conf.json`. macOS signing and notarization use App Store Connect API Key secrets (`APPLE_API_KEY`, `APPLE_API_ISSUER`, `APPLE_API_KEY_BASE64`). Keep `build` and `deploy` as separate jobs in `.github/workflows/deploy-site.yml` to avoid GitHub Artifacts lookup races.

## Verification

- Run `npm test` (`npm run test:web` for JS/site/packaging tests and `npm run test:rust` for Rust tests) before claiming code changes pass. Use `CI=true npm run build` for non-interactive macOS bundle builds.
- Preview `site/` with `npm run site:dev` (zero-dependency Rust server in `scripts/serve-site.rs`). After `site/` edits, verify links, JSON-LD, zero em-dashes, and `impeccable detect` against the local preview.
