#!/usr/bin/env bash
set -euo pipefail

# Standalone release builder for the server and CLI client.
# GUI, Android, and client library packages retain their dedicated builders.
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$ROOT"
export PATH="${HOME}/.local/share/mise/shims:${HOME}/.local/bin:${HOME}/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:${PATH}"
export MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-11.0}"

source "$ROOT/scripts/export_outputs.sh"

PROJECT_NAME="rust-udp-file-transfer-system"
VERSION="$(rtk_version "$ROOT")"
BASE="${PROJECT_NAME}-v${VERSION}"
BIN_NAMES=("server" "client_cli")
BIN_OUT_NAMES=("rtk-udp-server" "rtk-udp-client")
DEFAULT_TARGETS="x86_64-unknown-linux-gnu,x86_64-unknown-linux-musl,aarch64-unknown-linux-gnu,aarch64-unknown-linux-musl,x86_64-apple-darwin,aarch64-apple-darwin,x86_64-pc-windows-gnu"
TARGETS_CSV="${TARGETS:-$DEFAULT_TARGETS}"
HOST_OS="$(uname -s)"

have() { command -v "$1" >/dev/null 2>&1; }
fail() { echo "error: $*" >&2; exit 1; }
have rustup || fail "rustup is required"

IFS=',' read -r -a BUILD_TARGETS <<< "$TARGETS_CSV"
NEEDS_ZIGBUILD=0
for t in "${BUILD_TARGETS[@]}"; do
  t="$(echo "$t" | xargs)"
  [[ -n "$t" ]] || continue
  if ! [[ "$HOST_OS" == "Darwin" && "$t" == *apple-darwin* ]]; then
    NEEDS_ZIGBUILD=1
    break
  fi
done
if (( NEEDS_ZIGBUILD == 1 )); then
  have cargo-zigbuild || fail "cargo-zigbuild is required (cargo install cargo-zigbuild --locked)"
  have zig || fail "Zig is required"
fi

if [[ "$TARGETS_CSV" == *apple-darwin* && -z "${SDKROOT:-}" ]]; then
  if [[ "$HOST_OS" == "Darwin" ]] && have xcrun; then
    export SDKROOT="$(xcrun --show-sdk-path)"
  else
    for sdk in "${HOME}/.sdk/MacOSX11.3.sdk" "${HOME}/.local/macos-sdk/MacOSX11.3.sdk" "${HOME}/.local/macos-sdk/MacOSX12.3.sdk" "${HOME}/.local/macos-sdk/MacOSX13.3.sdk" "${HOME}/.local/macos-sdk/MacOSX14.0.sdk"; do
      if [[ -d "$sdk" ]]; then export SDKROOT="$sdk"; break; fi
    done
  fi
fi
if [[ "$TARGETS_CSV" == *apple-darwin* ]]; then
  [[ -d "${SDKROOT:-}" ]] || fail "Apple SDK not found; set SDKROOT=/path/to/MacOSX.sdk"
fi

cargo fmt --all --check
DIST_DIR_PROVIDED=0
[[ -n "${DIST_DIR:-}" ]] && DIST_DIR_PROVIDED=1
DIST_DIR="${DIST_DIR:-$ROOT/dist}"
[[ "$DIST_DIR" != "/" && "$DIST_DIR" != "$ROOT" ]] || fail "unsafe dist path: $DIST_DIR"
rm -rf "$DIST_DIR"
mkdir -p "$DIST_DIR/packages"

package_target() {
  local target="$1" target_dist="$DIST_DIR/$1" archive
  if [[ "$target" == *windows* ]] && have zip; then
    archive="$DIST_DIR/packages/${PROJECT_NAME}-${target}.zip"
    (cd "$target_dist" && zip -q -9 "$archive" ./*.exe)
  else
    archive="$DIST_DIR/packages/${PROJECT_NAME}-${target}.tar.gz"
    tar -C "$target_dist" -czf "$archive" .
  fi
  (cd "$DIST_DIR/packages" && rtk_sha256 "$(basename "$archive")" > "$(basename "$archive").sha256")
  echo "    $archive"
}

built=()
for target in "${BUILD_TARGETS[@]}"; do
  target="$(echo "$target" | xargs)"
  [[ -n "$target" ]] || continue
  echo "==> Building $PROJECT_NAME for $target"
  rustup target add "$target" >/dev/null
  if [[ "$HOST_OS" == "Darwin" && "$target" == *apple-darwin* ]]; then
    SDKROOT="${SDKROOT:-}" cargo build --release --target "$target" -p server -p client_cli
  else
    SDKROOT="${SDKROOT:-}" cargo zigbuild --release --target "$target" -p server -p client_cli
  fi
  target_dist="$DIST_DIR/$target"
  mkdir -p "$target_dist"
  ext=""; [[ "$target" == *windows* ]] && ext=".exe"
  for i in "${!BIN_NAMES[@]}"; do
    bin="${BIN_NAMES[$i]}"
    out="${BIN_OUT_NAMES[$i]}${ext}"
    src="$ROOT/target/$target/release/${bin}${ext}"
    [[ -f "$src" ]] || fail "binary not found: $src"
    cp -f "$src" "$target_dist/$out"
  done
  package_target "$target"
  built+=("$target")
done

if [[ -d "$DIST_DIR/x86_64-apple-darwin" && -d "$DIST_DIR/aarch64-apple-darwin" ]]; then
  lipo_cmd=""; have llvm-lipo && lipo_cmd="llvm-lipo"; [[ -z "$lipo_cmd" ]] && have lipo && lipo_cmd="lipo"
  if [[ -n "$lipo_cmd" ]]; then
    universal_dir="$DIST_DIR/universal-apple-darwin"
    mkdir -p "$universal_dir"
    for out in "${BIN_OUT_NAMES[@]}"; do
      "$lipo_cmd" -create "$DIST_DIR/x86_64-apple-darwin/$out" "$DIST_DIR/aarch64-apple-darwin/$out" -output "$universal_dir/$out"
      chmod +x "$universal_dir/$out"
    done
    package_target "universal-apple-darwin"
    built+=("universal-apple-darwin")
  else
    echo "warn: universal macOS skipped; install llvm-lipo or run on macOS" >&2
  fi
fi

echo "Built: ${built[*]}"
echo "Upload-ready files: $DIST_DIR/packages/"

if [[ "${SKIP_OUTPUTS_EXPORT:-0}" != "1" ]] && (( DIST_DIR_PROVIDED == 0 )); then
  OUTPUTS_DIR="$ROOT/outputs"
  mkdir -p "$OUTPUTS_DIR"
  shopt -s nullglob
  for archive in "$DIST_DIR/packages/"*; do
    [[ -f "$archive" ]] || continue
    [[ "$archive" == *.sha256 ]] && continue
    name="$(basename "$archive")"
    renamed="${name/$PROJECT_NAME/$BASE}"
    cp -f "$archive" "$OUTPUTS_DIR/$renamed"
  done
  shopt -u nullglob
  rtk_write_sha256sums "$OUTPUTS_DIR" >/dev/null || true
  echo "Exported to: $OUTPUTS_DIR"
fi

