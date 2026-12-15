# Releasing & Hosting Proofwrite

Proofwrite hosts its static marketing/docs website on **GitHub Pages** (`proofwrite.app`) and distributes all macOS, Omarchy/Arch, and Linux binaries via **GitHub Releases** ($0/month on this public repository, served over GitHub's global CDN).

## 1. Enable GitHub Pages (one-time)

1. Open **Settings → Pages** on `presssedkey/proofwrite`.
2. Set **Source** to **GitHub Actions**.
3. Push to `main` (or trigger **Actions → Deploy Website to GitHub Pages → Run workflow**).
4. `site/CNAME` is set to `proofwrite.app`. Configure DNS `A`/`CNAME` records per GitHub Pages docs and enable **Enforce HTTPS** so the site serves at `https://proofwrite.app/` (and the Linux/Omarchy installer at `https://proofwrite.app/install.sh`).

## 2. Configure macOS Signing & Notarization Secrets (one-time)

The release workflow signs and notarizes the Universal macOS `.dmg` automatically when these repository secrets are present (**Settings → Secrets and variables → Actions**):

### Code signing (required)
- `APPLE_CERTIFICATE`: Base64-encoded `.p12` Developer ID Application certificate (`openssl base64 -A -in cert.p12`)
- `APPLE_CERTIFICATE_PASSWORD`: Password set when exporting the `.p12`
- `APPLE_SIGNING_IDENTITY`: Full identity string, e.g. `Developer ID Application: Your Name (TEAMID)`

### Notarization (choose one method)
**Method A — App Store Connect API Key (recommended for CI):**
- `APPLE_API_KEY`: Key ID (e.g. `2X94YYY9YK`)
- `APPLE_API_ISSUER`: Issuer UUID
- `APPLE_API_KEY_BASE64`: Base64-encoded `.p8` key (`openssl base64 -A -in AuthKey_XXXX.p8`)

**Method B — Apple ID + App-Specific Password:**
- `APPLE_ID`: Apple Developer email
- `APPLE_PASSWORD`: App-specific password from `account.apple.com`
- `APPLE_TEAM_ID`: 10-character Team ID

## 3. Cut a Release

1. Ensure the version matches in all three files:
   - `package.json`
   - `src-tauri/Cargo.toml`
   - `src-tauri/tauri.conf.json`
2. Tag and push:
   ```bash
   git tag v0.1.0
   git push origin v0.1.0
   ```
3. GitHub Actions (`Build & Publish Release`) runs tests, builds:
   - `Proofwrite_<ver>_universal.dmg` (macOS Apple Silicon + Intel, signed & notarized)
   - `proofwrite-<ver>-1-x86_64.pkg.tar.zst` (Omarchy / Arch native package)
   - `Proofwrite_<ver>_amd64.deb` & `Proofwrite_<ver>_arm64.deb` (Debian / Ubuntu)
   - `Proofwrite_<ver>_x86_64.rpm` & `Proofwrite_<ver>_aarch64.rpm` (Fedora / RHEL)
   - `Proofwrite_<ver>_x86_64.AppImage` & `Proofwrite_<ver>_aarch64.AppImage` (Universal Linux)
   - `SHA256SUMS.txt`, `proofwrite.rb` (Homebrew Cask), `PKGBUILD` & `.SRCINFO` (AUR `proofwrite-bin`)
4. Once published, the website automatically hydrates the new version, download links, and file sizes from GitHub Releases.

### Dry-run builds (before Apple Developer approval)

Trigger **Actions → Build & Publish Release → Run workflow** with `publish_release: false` and `require_macos_signing: false` to test the entire multi-OS build pipeline and download artifacts without publishing a release.

## 4. Optional Channels (5 minutes each)

### Homebrew Tap (`brew install --cask presssedkey/tap/proofwrite`)
1. Create a public repo `presssedkey/homebrew-tap`.
2. Create a fine-grained PAT with `Contents: Read and write` on `presssedkey/homebrew-tap` and save it as `HOMEBREW_TAP_TOKEN` in `presssedkey/proofwrite` secrets.
3. Future releases automatically commit and push `Casks/proofwrite.rb` to the tap.

### AUR (`yay -S proofwrite-bin`)
Each release attaches a ready-to-push `PKGBUILD` and `.SRCINFO`. To push updates automatically on every release, add an SSH key registered on your AUR account as `AUR_SSH_PRIVATE_KEY` in `presssedkey/proofwrite` secrets; otherwise push the attached files to `ssh://aur@aur.archlinux.org/proofwrite-bin.git` manually.
