#!/usr/bin/env bash
# Builds a self-contained static `proofwrite-llama-server` sidecar binary from a pinned
# ggml-org/llama.cpp tag and places it where Tauri's `externalBin` expects it:
#   src-tauri/binaries/proofwrite-llama-server-<target-triple>
#
# Usage:
#   scripts/build-llama-server.sh                          # host target
#   scripts/build-llama-server.sh aarch64-apple-darwin     # specific Rust target triple
#   scripts/build-llama-server.sh universal-apple-darwin   # builds both macOS triples
#
# Environment:
#   LLAMA_CPP_TAG   Pinned git tag/commit (default: v1.1.1)
#   LLAMA_CPP_SRC   Optional existing llama.cpp checkout to reuse
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT_DIR="${ROOT_DIR}/src-tauri/binaries"
TAG="${LLAMA_CPP_TAG:-v1.1.1}"
REPO_URL="https://github.com/ggml-org/llama.cpp.git"

detect_host_triple() {
  local os arch
  os="$(uname -s)"
  arch="$(uname -m)"
  case "${os}:${arch}" in
    Darwin:arm64) echo "aarch64-apple-darwin" ;;
    Darwin:x86_64) echo "x86_64-apple-darwin" ;;
    Linux:x86_64) echo "x86_64-unknown-linux-gnu" ;;
    Linux:aarch64) echo "aarch64-unknown-linux-gnu" ;;
    *)
      echo "Unsupported host platform: ${os}/${arch}" >&2
      exit 1
      ;;
  esac
}

TARGET="${1:-$(detect_host_triple)}"

if [ "${TARGET}" = "universal-apple-darwin" ]; then
  "$0" aarch64-apple-darwin
  "$0" x86_64-apple-darwin
  UNI_BIN="${OUT_DIR}/proofwrite-llama-server-universal-apple-darwin"
  lipo -create \
    "${OUT_DIR}/proofwrite-llama-server-aarch64-apple-darwin" \
    "${OUT_DIR}/proofwrite-llama-server-x86_64-apple-darwin" \
    -output "${UNI_BIN}"
  chmod 755 "${UNI_BIN}"
  echo "Created universal macOS sidecar: ${UNI_BIN}"
  ls -lh "${UNI_BIN}"
  exit 0
fi

OUT_BIN="${OUT_DIR}/proofwrite-llama-server-${TARGET}"
if [ -x "${OUT_BIN}" ] && [ "${FORCE_REBUILD:-0}" != "1" ]; then
  echo "Reusing existing sidecar: ${OUT_BIN}"
  exit 0
fi

mkdir -p "${OUT_DIR}"

WORK_DIR=""
cleanup() {
  if [ -n "${WORK_DIR}" ] && [ -d "${WORK_DIR}" ]; then
    rm -rf "${WORK_DIR}"
  fi
}
trap cleanup EXIT

if [ -n "${LLAMA_CPP_SRC:-}" ] && [ -d "${LLAMA_CPP_SRC}" ]; then
  SRC_DIR="${LLAMA_CPP_SRC}"
  BUILD_DIR="$(mktemp -d)"
  WORK_DIR="${BUILD_DIR}"
else
  WORK_DIR="$(mktemp -d)"
  SRC_DIR="${WORK_DIR}/llama.cpp"
  BUILD_DIR="${WORK_DIR}/build"
  echo "Cloning llama.cpp (${TAG})..."
  git clone --depth 1 --branch "${TAG}" "${REPO_URL}" "${SRC_DIR}"
fi

CMAKE_ARGS=(
  -S "${SRC_DIR}"
  -B "${BUILD_DIR}"
  -DCMAKE_BUILD_TYPE=Release
  -DBUILD_SHARED_LIBS=OFF
  -DLLAMA_BUILD_SERVER=ON
  -DLLAMA_BUILD_TOOLS=ON
  -DLLAMA_BUILD_TESTS=OFF
  -DLLAMA_BUILD_EXAMPLES=OFF
  -DLLAMA_CURL=OFF
  -DLLAMA_OPENSSL=OFF
  -DGGML_NATIVE=OFF
  -DGGML_OPENMP=OFF
)

case "${TARGET}" in
  aarch64-apple-darwin)
    CMAKE_ARGS+=(
      -DCMAKE_OSX_ARCHITECTURES=arm64
      -DCMAKE_OSX_DEPLOYMENT_TARGET=11.0
      -DGGML_METAL=ON
      -DGGML_METAL_EMBED_LIBRARY=ON
      -DGGML_ACCELERATE=ON
    )
    ;;
  x86_64-apple-darwin)
    CMAKE_ARGS+=(
      -DCMAKE_OSX_ARCHITECTURES=x86_64
      -DCMAKE_OSX_DEPLOYMENT_TARGET=11.0
      -DGGML_METAL=ON
      -DGGML_METAL_EMBED_LIBRARY=ON
      -DGGML_ACCELERATE=ON
      -DGGML_AVX=ON
      -DGGML_AVX2=OFF
      -DGGML_FMA=OFF
      -DGGML_F16C=OFF
    )
    ;;
  x86_64-unknown-linux-gnu)
    CMAKE_ARGS+=(
      -DGGML_AVX=ON
      -DGGML_AVX2=ON
      -DGGML_FMA=ON
      -DGGML_F16C=ON
      -DGGML_AVX512=OFF
    )
    if [ "${LLAMA_VULKAN:-0}" = "1" ]; then
      CMAKE_ARGS+=(-DGGML_VULKAN=ON)
    fi
    ;;
  aarch64-unknown-linux-gnu)
    CMAKE_ARGS+=()
    if [ "${LLAMA_VULKAN:-0}" = "1" ]; then
      CMAKE_ARGS+=(-DGGML_VULKAN=ON)
    fi
    ;;
  *)
    echo "Unsupported target triple: ${TARGET}" >&2
    exit 1
    ;;
esac

JOBS="$(getconf _NPROCESSORS_ONLN 2>/dev/null || sysctl -n hw.ncpu 2>/dev/null || echo 4)"

echo "Configuring static llama-server for ${TARGET}..."
cmake "${CMAKE_ARGS[@]}"

echo "Building llama-server (${JOBS} jobs)..."
cmake --build "${BUILD_DIR}" --target llama-server --config Release -j "${JOBS}"

BUILT_BIN="${BUILD_DIR}/bin/llama-server"
if [ ! -x "${BUILT_BIN}" ]; then
  BUILT_BIN="$(find "${BUILD_DIR}" -type f -name 'llama-server' -perm -111 | head -n 1)"
fi
if [ -z "${BUILT_BIN}" ] || [ ! -x "${BUILT_BIN}" ]; then
  echo "Failed to locate built llama-server binary under ${BUILD_DIR}" >&2
  exit 1
fi

cp "${BUILT_BIN}" "${OUT_BIN}"
chmod 755 "${OUT_BIN}"
echo "Installed static sidecar: ${OUT_BIN}"
ls -lh "${OUT_BIN}"
