#!/usr/bin/env bash
# Build every release artifact this machine can produce into ./outputs.
#
# Artifacts are copied into outputs/ as each component finishes, so a failing
# component does not discard artifacts that were built successfully. Pass
# --clean to start from an empty outputs directory.

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$ROOT"
export PATH="${HOME}/.local/share/mise/shims:${HOME}/.local/bin:${HOME}/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:${PATH}"

source "$ROOT/scripts/export_outputs.sh"

PROJECT_NAME="rust-udp-file-transfer-system"
VERSION="$(rtk_version "$ROOT")"
[[ -n "$VERSION" ]] || { echo "error: cannot read version from common/Cargo.toml" >&2; exit 1; }
BASE="${PROJECT_NAME}-v${VERSION}"
OUTPUTS_DIR="$ROOT/outputs"
STAGE="$(mktemp -d "${TMPDIR:-/tmp}/rtk-build-all.XXXXXX")"
STAGE_OUT="$STAGE/out"
mkdir -p "$STAGE_OUT"
trap 'rm -rf "$STAGE"' EXIT

have() { command -v "$1" >/dev/null 2>&1; }
info() { echo "==> $*"; }
warn() { echo "warn: $*" >&2; }

usage() {
  cat <<EOF
Usage: $0 [--keep] [all|rust|gui|android]...
  all      build every component (default)
  rust     server + client_cli cross-platform archives
  gui      desktop GUI bundles (macOS arm64/x64/universal on macOS; native + Linux arm64 + Windows amd64/arm64 on Linux)
  android  signed Android release APK

Options:
  --clean  rebuild outputs/ from scratch (default)
  --keep   keep files already present in outputs/

Environment:
  VERSION            override the version read from common/Cargo.toml
  TARGETS            comma-separated Rust targets for the rust component
  MACOS_GUI_TARGETS  comma-separated macOS GUI targets (default: aarch64-apple-darwin,x86_64-apple-darwin,universal-apple-darwin)
  SKIP_CROSS_GUI     set =1 to skip cross-compiled GUI builds (Podman/Docker on Linux, non-host targets on macOS)
Artifacts: $OUTPUTS_DIR
EOF
}

SELECT_RUST=0 SELECT_GUI=0 SELECT_ANDROID=0 KEEP=0
if (( $# == 0 )); then set -- all; fi
for component in "$@"; do
  case "$component" in
    all) SELECT_RUST=1; SELECT_GUI=1; SELECT_ANDROID=1 ;;
    rust|server|cli) SELECT_RUST=1 ;;
    gui) SELECT_GUI=1 ;;
    android) SELECT_ANDROID=1 ;;
    --clean) KEEP=0 ;;
    --keep) KEEP=1 ;;
    -h|--help|help) usage; exit 0 ;;
    *) usage >&2; exit 2 ;;
  esac
done
if (( SELECT_RUST + SELECT_GUI + SELECT_ANDROID == 0 )); then
  SELECT_RUST=1; SELECT_GUI=1; SELECT_ANDROID=1
fi

info "Release ${BASE}"

[[ "$OUTPUTS_DIR" != "/" && "$OUTPUTS_DIR" != "$ROOT" ]] || { echo "error: unsafe outputs path: $OUTPUTS_DIR" >&2; exit 1; }

collect_rust() {
  local dist="$1" archive name renamed
  shopt -s nullglob
  for archive in "$dist/packages/"*; do
    [[ -f "$archive" ]] || continue
    [[ "$archive" == *.sha256 ]] && continue
    name="$(basename "$archive")"
    renamed="${name/$PROJECT_NAME/$BASE}"
    cp -f "$archive" "$STAGE_OUT/$renamed"
  done
  shopt -u nullglob
}

build_rust() {
  info "Building server + client_cli archives"
  local dist="$STAGE/rust" rc=0
  if have cargo-zigbuild && have zig; then
    # build-cross stops at the first failing target; copy whatever it produced.
    SKIP_OUTPUTS_EXPORT=1 DIST_DIR="$dist" ./build-cross.sh || rc=$?
    collect_rust "$dist"
    return "$rc"
  fi

  warn "cargo-zigbuild/zig not installed; building native host binaries only"
  cargo build --release -p server -p client_cli
  local host_triple native_dir ext=""
  host_triple="$(rtk_host_triple)"
  [[ "$host_triple" == *windows* ]] && ext=".exe"
  native_dir="$STAGE/native-${host_triple}"
  mkdir -p "$native_dir"
  cp -f "$ROOT/target/release/server${ext}" "$native_dir/rtk-udp-server${ext}"
  cp -f "$ROOT/target/release/client_cli${ext}" "$native_dir/rtk-udp-client${ext}"
  tar -C "$native_dir" -czf "$STAGE_OUT/${BASE}-${host_triple}.tar.gz" .
}

build_gui() {
  local rc=0
  local run_native=1

  if ! have node || ! have npm; then
    warn "Native GUI skipped: node/npm not installed"
    run_native=0
  elif [[ "$(uname -s)" == "Linux" ]]; then
    if ! have pkg-config || ! pkg-config --exists webkit2gtk-4.1 gtk+-3.0; then
      warn "Native GUI skipped: WebKitGTK/GTK development packages not installed"
      run_native=0
    fi
  fi

  if (( run_native == 1 )); then
    if [[ "$(uname -s)" == "Darwin" ]]; then
      local mac_targets_csv="${MACOS_GUI_TARGETS:-}"
      if [[ -z "$mac_targets_csv" ]]; then
        if [[ "${SKIP_CROSS_GUI:-0}" == "1" ]]; then
          mac_targets_csv="$(rtk_host_triple)"
        else
          mac_targets_csv="aarch64-apple-darwin,x86_64-apple-darwin,universal-apple-darwin"
        fi
      fi

      local mac_targets=() mac_target
      IFS=',' read -r -a mac_targets <<< "$mac_targets_csv"
      for mac_target in "${mac_targets[@]}"; do
        mac_target="${mac_target#"${mac_target%%[![:space:]]*}"}"
        mac_target="${mac_target%"${mac_target##*[![:space:]]}"}"
        [[ -n "$mac_target" ]] || continue
        info "Building macOS desktop GUI ($mac_target)"
        OUTPUTS_DIR="$STAGE_OUT" SKIP_SHA256=1 "$ROOT/build_client_gui.sh" --target "$mac_target" || {
          warn "macOS GUI ($mac_target) build failed"
          rc=1
        }
      done
    else
      info "Building desktop GUI for this platform"
      rm -rf "$ROOT/target/release/bundle"
      local native_rc=0
      (
        cd client_gui
        [[ -d node_modules ]] || npm install
        # Tauri patches the binary in place, and cargo hardlinks it from deps/, so
        # rebuild client_gui to hand Tauri an unstamped binary on every run.
        cargo clean -p client_gui --release
        npm run tauri build
      ) || native_rc=$?
      if (( native_rc != 0 )); then
        warn "Native GUI build failed"
        rc=1
      fi

      local bundle="target/release/bundle" dest copied=0
      while IFS= read -r dest; do
        [[ -n "$dest" ]] && copied=$((copied + 1))
      done < <(rtk_collect_gui_bundles "$ROOT/$bundle" "$STAGE_OUT")
      (( copied > 0 )) || warn "Native GUI build produced no installer bundles"
    fi
  fi

  if [[ "$(uname -s)" == "Linux" && "${SKIP_CROSS_GUI:-0}" != "1" ]]; then
    if have podman || have docker; then
      if [[ "$(uname -m)" == "x86_64" && -x "$ROOT/build_client_gui_linux_arm64.sh" ]]; then
        info "Building Linux arm64 GUI via container"
        OUTPUTS_DIR="$STAGE_OUT" SKIP_SHA256=1 "$ROOT/build_client_gui_linux_arm64.sh" || {
          warn "Linux arm64 GUI build failed"
          rc=1
        }
      fi

      if [[ -x "$ROOT/build_client_gui_windows.sh" ]]; then
        local win_target
        for win_target in x86_64-pc-windows-msvc aarch64-pc-windows-msvc; do
          info "Building Windows GUI ($win_target) via container"
          OUTPUTS_DIR="$STAGE_OUT" SKIP_SHA256=1 "$ROOT/build_client_gui_windows.sh" --target "$win_target" || {
            warn "Windows GUI ($win_target) build failed"
            rc=1
          }
        done
      fi
    else
      warn "Cross-GUI skipped: podman/docker not installed"
    fi
  fi

  return "$rc"
}

build_android() {
  info "Building signed Android release APK"
  SKIP_OUTPUTS_EXPORT=1 ./build_android.sh release
  local apk="android-app/app/build/outputs/apk/release/app-release.apk"
  [[ -f "$apk" ]] || { echo "error: APK not found: $apk" >&2; return 1; }
  cp -f "$apk" "$STAGE_OUT/${BASE}-android.apk"
}

FAILED=()
if (( SELECT_RUST )); then build_rust || FAILED+=("rust"); fi
if (( SELECT_GUI )); then build_gui || FAILED+=("gui"); fi
if (( SELECT_ANDROID )); then build_android || FAILED+=("android"); fi

# Publish only after every component ran, so a failure keeps what did build.
if (( KEEP == 0 )); then
  rm -rf "$OUTPUTS_DIR"
fi
mkdir -p "$OUTPUTS_DIR"
shopt -s nullglob
staged=("$STAGE_OUT/"*)
if (( ${#staged[@]} > 0 )); then
  cp -f "${staged[@]}" "$OUTPUTS_DIR/"
fi
shopt -u nullglob

info "Writing SHA256SUMS.txt"
rtk_write_sha256sums "$OUTPUTS_DIR" || { echo "error: no artifacts were produced" >&2; exit 1; }

echo
info "Upload-ready artifacts in $OUTPUTS_DIR"
ls -lh "$OUTPUTS_DIR"

if (( ${#FAILED[@]} > 0 )); then
  warn "failed component(s): ${FAILED[*]}; artifacts that did build are in $OUTPUTS_DIR"
  exit 1
fi
