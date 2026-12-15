#!/usr/bin/env sh
set -eu

REPO="presssedkey/proofwrite"
BASE_URL="https://github.com/${REPO}/releases"

info() { printf '==> %s\n' "$*"; }
warn() { printf 'warning: %s\n' "$*" >&2; }
die() { printf 'error: %s\n' "$*" >&2; exit 1; }

need_cmd() {
  command -v "$1" >/dev/null 2>&1 || die "missing required command: $1"
}

run_sudo() {
  if [ "$(id -u)" -eq 0 ]; then
    "$@"
  else
    need_cmd sudo
    sudo "$@"
  fi
}

OS="$(uname -s)"
ARCH="$(uname -m)"

case "$OS" in
  Darwin)
    die "macOS detected. Download the signed .dmg from https://proofwrite.app/#download or run: brew install --cask presssedkey/tap/proofwrite"
    ;;
  Linux) ;;
  *)
    die "unsupported OS: $OS (Proofwrite supports macOS and Linux)"
    ;;
esac

case "$ARCH" in
  x86_64|amd64)
    ARCH_NORM="x86_64"
    DEB_ARCH="amd64"
    ;;
  aarch64|arm64)
    ARCH_NORM="aarch64"
    DEB_ARCH="arm64"
    ;;
  *)
    die "unsupported Linux architecture: $ARCH (prebuilt Linux packages target x86_64 and aarch64; build from source with 'npm run build')"
    ;;
esac

need_cmd curl
need_cmd sha256sum

if [ -n "${VERSION:-}" ]; then
  TAG="$VERSION"
else
  info "Resolving latest Proofwrite release..."
  FINAL_URL="$(curl -fsSL -o /dev/null -w '%{url_effective}' "${BASE_URL}/latest")"
  TAG="${FINAL_URL##*/}"
  if [ -z "$TAG" ] || [ "$TAG" = "releases" ] || [ "$TAG" = "latest" ]; then
    die "could not determine latest release tag from ${BASE_URL}/latest (no release published yet?)"
  fi
fi

VER="${TAG#v}"
DL_BASE="${BASE_URL}/download/${TAG}"

TMPDIR="$(mktemp -d)"
trap 'rm -rf "$TMPDIR"' EXIT INT TERM

info "Downloading SHA256SUMS.txt for ${TAG}..."
curl -fsSL "${DL_BASE}/SHA256SUMS.txt" -o "${TMPDIR}/SHA256SUMS.txt"

verify_file() {
  file="$1"
  name="$(basename "$file")"
  expected="$(awk -v target="$name" '$2 == target || $2 == ("*" target) { print $1; exit }' "${TMPDIR}/SHA256SUMS.txt")"
  [ -n "$expected" ] || die "checksum entry for ${name} not found in SHA256SUMS.txt"
  actual="$(sha256sum "$file" | awk '{ print $1 }')"
  [ "$expected" = "$actual" ] || die "SHA-256 mismatch for ${name} (expected ${expected}, got ${actual})"
  info "Verified SHA-256 for ${name}"
}

detect_method() {
  if [ -n "${INSTALL_METHOD:-}" ]; then
    printf '%s' "$INSTALL_METHOD"
    return
  fi

  id=""
  id_like=""
  if [ -r /etc/os-release ]; then
    # shellcheck disable=SC1091
    . /etc/os-release
    id="$(printf '%s' "${ID:-}" | tr '[:upper:]' '[:lower:]')"
    id_like="$(printf '%s' "${ID_LIKE:-}" | tr '[:upper:]' '[:lower:]')"
  fi

  case " ${id} ${id_like} " in
    *" omarchy "*|*" arch "*|*" endeavouros "*|*" cachyos "*|*" manjaro "*|*" garuda "*)
      if command -v pacman >/dev/null 2>&1; then
        printf 'arch'
        return
      fi
      ;;
    *" debian "*|*" ubuntu "*|*" pop "*|*" linuxmint "*|*" elementary "*|*" zorin "*)
      if command -v apt-get >/dev/null 2>&1; then
        printf 'deb'
        return
      fi
      ;;
    *" fedora "*|*" rhel "*|*" centos "*|*" rocky "*|*" almalinux "*|*" opensuse"*)
      if command -v dnf >/dev/null 2>&1 || command -v zypper >/dev/null 2>&1 || command -v rpm >/dev/null 2>&1; then
        printf 'rpm'
        return
      fi
      ;;
  esac

  printf 'appimage'
}

METHOD="$(detect_method)"
if [ "$METHOD" = "arch" ] && [ "$ARCH_NORM" != "x86_64" ] && [ -z "${INSTALL_METHOD:-}" ]; then
  warn "Native Arch package is currently x86_64-only; falling back to AppImage for ${ARCH_NORM}."
  METHOD="appimage"
fi
info "Installing Proofwrite ${TAG} via ${METHOD} (${ARCH_NORM})..."

case "$METHOD" in
  arch)
    [ "$ARCH_NORM" = "x86_64" ] || die "Arch package is only built for x86_64 (use INSTALL_METHOD=appimage on ${ARCH_NORM})"
    ASSET="proofwrite-${VER}-1-x86_64.pkg.tar.zst"
    curl -fL --progress-bar "${DL_BASE}/${ASSET}" -o "${TMPDIR}/${ASSET}"
    verify_file "${TMPDIR}/${ASSET}"
    run_sudo pacman -U --needed --noconfirm "${TMPDIR}/${ASSET}"
    info "Installed Proofwrite ${TAG} via pacman."
    if [ -n "${HYPRLAND_INSTANCE_SIGNATURE:-}" ] || [ -d "${HOME}/.local/share/omarchy" ]; then
      printf '\nOmarchy / Hyprland: Proofwrite follows your active Omarchy theme by default\n'
      printf '(toggle off in Settings with Ctrl+,), and hides the GTK menu bar (F10 toggles it).\n\n'
    fi
    ;;

  deb)
    ASSET="Proofwrite_${VER}_${DEB_ARCH}.deb"
    curl -fL --progress-bar "${DL_BASE}/${ASSET}" -o "${TMPDIR}/${ASSET}"
    verify_file "${TMPDIR}/${ASSET}"
    run_sudo apt-get update -qq
    run_sudo apt-get install -y "${TMPDIR}/${ASSET}"
    info "Installed Proofwrite ${TAG} via apt."
    ;;

  rpm)
    ASSET="Proofwrite_${VER}_${ARCH_NORM}.rpm"
    curl -fL --progress-bar "${DL_BASE}/${ASSET}" -o "${TMPDIR}/${ASSET}"
    verify_file "${TMPDIR}/${ASSET}"
    if command -v dnf >/dev/null 2>&1; then
      run_sudo dnf install -y "${TMPDIR}/${ASSET}"
    elif command -v zypper >/dev/null 2>&1; then
      run_sudo zypper --non-interactive install --allow-unsigned-rpm "${TMPDIR}/${ASSET}"
    else
      run_sudo rpm -Uvh "${TMPDIR}/${ASSET}"
    fi
    info "Installed Proofwrite ${TAG} via rpm."
    ;;

  appimage)
    ASSET="Proofwrite_${VER}_${ARCH_NORM}.AppImage"
    BIN_DIR="${XDG_BIN_HOME:-${HOME}/.local/bin}"
    DATA_DIR="${XDG_DATA_HOME:-${HOME}/.local/share}"
    APP_DIR="${DATA_DIR}/applications"
    ICON_THEME_DIR="${DATA_DIR}/icons/hicolor"
    ICON_DIR="${ICON_THEME_DIR}/scalable/apps"
    mkdir -p "$BIN_DIR" "$APP_DIR" "$ICON_DIR"

    curl -fL --progress-bar "${DL_BASE}/${ASSET}" -o "${TMPDIR}/${ASSET}"
    verify_file "${TMPDIR}/${ASSET}"
    install -m 0755 "${TMPDIR}/${ASSET}" "${BIN_DIR}/proofwrite"

    curl -fsSL "https://proofwrite.app/assets/icon.svg" -o "${ICON_DIR}/proofwrite.svg" || true
    cat > "${APP_DIR}/proofwrite.desktop" <<EOF
[Desktop Entry]
Name=Proofwrite
Comment=A focused desktop writing studio
Exec=${BIN_DIR}/proofwrite %F
Icon=proofwrite
Terminal=false
Type=Application
Categories=Office;TextEditor;Utility;
MimeType=text/markdown;text/plain;
StartupWMClass=proofwrite
Keywords=markdown;writing;editor;notes;
EOF
    if command -v update-desktop-database >/dev/null 2>&1; then
      update-desktop-database "$APP_DIR" >/dev/null 2>&1 || true
    fi
    if command -v gtk-update-icon-cache >/dev/null 2>&1; then
      gtk-update-icon-cache -f -t "$ICON_THEME_DIR" >/dev/null 2>&1 || true
    fi

    info "Installed AppImage to ${BIN_DIR}/proofwrite"
    case ":${PATH}:" in
      *":${BIN_DIR}:"*) ;;
      *) warn "${BIN_DIR} is not in your PATH. Add it or launch Proofwrite from your app launcher." ;;
    esac
    ;;

  *)
    die "unknown INSTALL_METHOD: ${METHOD} (expected arch, deb, rpm, or appimage)"
    ;;
esac

info "Done! Launch Proofwrite from your application launcher or run: proofwrite"
