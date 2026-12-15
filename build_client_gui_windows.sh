#!/usr/bin/env bash
# Script cross-compile Tauri Desktop GUI sang Windows (.exe + NSIS setup) ngay trên Linux bằng Podman/Docker

set -euo pipefail

RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[0;33m'
BLUE='\033[0;34m'
NC='\033[0m'

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$ROOT"

source "$ROOT/scripts/export_outputs.sh"

IMAGE_TAG="${IMAGE_TAG:-rtk-tauri-win-builder:latest}"
DOCKERFILE="$ROOT/client-gui-windows.Dockerfile"
TARGET_SPEC="x86_64-pc-windows-msvc"
OUTPUTS_DIR="${OUTPUTS_DIR:-$ROOT/outputs}"
SKIP_SHA256="${SKIP_SHA256:-0}"
REBUILD_IMAGE=0
NO_BUNDLE=0

usage() {
  cat <<EOF
Cách dùng: $0 [tùy chọn]

Tùy chọn:
  --rebuild-image         Build lại container image (${IMAGE_TAG}) kể cả khi đã có sẵn
  --no-bundle             Chỉ build file .exe portable (bỏ qua tạo bộ cài NSIS)
  --target <triple|all>   Target Windows MSVC hoặc danh sách cách nhau bởi dấu phẩy,
                          hoặc 'all' cho cả x86_64 + aarch64
                          (mặc định: x86_64-pc-windows-msvc)
  -h, --help              Hiển thị hướng dẫn này

Biến môi trường:
  CONTAINER_ENGINE  Chỉ định podman hoặc docker (mặc định: ưu tiên podman)
  IMAGE_TAG         Tên tag của builder image (mặc định: ${IMAGE_TAG})
  OUTPUTS_DIR       Thư mục xuất thành phẩm (mặc định: ${ROOT}/outputs)
  SKIP_SHA256       Đặt =1 để bỏ qua cập nhật SHA256SUMS.txt
EOF
}

while (( $# > 0 )); do
  case "$1" in
    --rebuild-image)
      REBUILD_IMAGE=1
      shift
      ;;
    --no-bundle)
      NO_BUNDLE=1
      shift
      ;;
    --target)
      [[ $# -ge 2 ]] || { echo -e "${RED}Lỗi: --target cần một giá trị.${NC}" >&2; exit 2; }
      TARGET_SPEC="$2"
      shift 2
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo -e "${RED}Lỗi: Tham số không hợp lệ: $1${NC}" >&2
      usage >&2
      exit 2
      ;;
  esac
done

if [[ "$TARGET_SPEC" == "all" ]]; then
  TARGET_SPEC="x86_64-pc-windows-msvc,aarch64-pc-windows-msvc"
fi

IFS=',' read -r -a TARGETS <<< "$TARGET_SPEC"
CLEAN_TARGETS=()
for t in "${TARGETS[@]}"; do
  t="${t#"${t%%[![:space:]]*}"}"
  t="${t%"${t##*[![:space:]]}"}"
  [[ -n "$t" ]] && CLEAN_TARGETS+=("$t")
done
if (( ${#CLEAN_TARGETS[@]} == 0 )); then
  echo -e "${RED}Lỗi: Danh sách --target rỗng.${NC}" >&2
  exit 2
fi

ENGINE="${CONTAINER_ENGINE:-}"
if [[ -z "$ENGINE" ]]; then
  if command -v podman >/dev/null 2>&1; then
    ENGINE="podman"
  elif command -v docker >/dev/null 2>&1; then
    ENGINE="docker"
  else
    echo -e "${RED}Lỗi: Không tìm thấy podman hoặc docker trên hệ thống!${NC}" >&2
    exit 1
  fi
elif ! command -v "$ENGINE" >/dev/null 2>&1; then
  echo -e "${RED}Lỗi: Không tìm thấy container engine '${ENGINE}'!${NC}" >&2
  exit 1
fi

echo -e "${BLUE}=== UDP Transfer System - Build Windows GUI qua [${ENGINE}] ===${NC}"

if (( REBUILD_IMAGE == 1 )) || ! "$ENGINE" image inspect "$IMAGE_TAG" >/dev/null 2>&1; then
  echo -e "${BLUE}[1/3] Đang build container image ${IMAGE_TAG} từ $(basename "$DOCKERFILE")...${NC}"
  "$ENGINE" build -f "$DOCKERFILE" -t "$IMAGE_TAG" "$ROOT"
else
  echo -e "${GREEN}[1/3] Đã có sẵn image ${IMAGE_TAG}.${NC}"
fi

MOUNT_OPT=""
if [[ "$ENGINE" == "podman" ]]; then
  if [[ "$("$ENGINE" info --format '{{.Host.Security.SELinuxEnabled}}' 2>/dev/null || true)" == "true" ]]; then
    MOUNT_OPT=":Z"
  fi
fi

VERSION="$(rtk_version "$ROOT")"
mkdir -p "$OUTPUTS_DIR"
EXPORTED=()

for TARGET in "${CLEAN_TARGETS[@]}"; do
  echo -e "${BLUE}[2/3] Đang cross-compile Windows GUI cho target ${TARGET}...${NC}"
  rm -rf "$ROOT/target/$TARGET/release/bundle"

  "$ENGINE" run --rm \
    -v "$ROOT:/work${MOUNT_OPT}" \
    -v "rtk-win-cargo-registry:/usr/local/cargo/registry" \
    -v "rtk-win-cargo-git:/usr/local/cargo/git" \
    -v "rtk-win-build-cache:/cache" \
    -w /work/client_gui/src-tauri \
    "$IMAGE_TAG" \
    bash -euo pipefail -c '
      if ! rustup target list --installed | grep -qx "$1"; then
        rustup target add "$1"
      fi
      if [[ "$1" == "aarch64-pc-windows-msvc" ]]; then
        export XWIN_CROSS_COMPILER=clang
      fi
      cargo clean -p client_gui --release --target "$1" || true
      if [[ "$2" == "1" ]]; then
        cargo tauri build --runner cargo-xwin --target "$1" --no-bundle
      else
        cargo tauri build --runner cargo-xwin --target "$1" --bundles nsis
      fi
    ' -- "$TARGET" "$NO_BUNDLE"

  case "$TARGET" in
    x86_64-*) ARCH_LABEL="x64" ;;
    aarch64-*) ARCH_LABEL="arm64" ;;
    i686-*) ARCH_LABEL="x86" ;;
    *) ARCH_LABEL="$TARGET" ;;
  esac

  PORTABLE_SRC="$ROOT/target/$TARGET/release/rtk-udp-transfer.exe"
  if [[ -f "$PORTABLE_SRC" ]]; then
    PORTABLE_DEST="$OUTPUTS_DIR/rtk-udp-transfer_${VERSION}_${ARCH_LABEL}-portable.exe"
    cp -f "$PORTABLE_SRC" "$PORTABLE_DEST"
    EXPORTED+=("$PORTABLE_DEST")
  else
    echo -e "${RED}Lỗi: Không tìm thấy file binary tại ${PORTABLE_SRC}${NC}" >&2
    exit 1
  fi

  if (( NO_BUNDLE == 0 )); then
    BUNDLE_DIR="$ROOT/target/$TARGET/release/bundle"
    while IFS= read -r dest; do
      [[ -n "$dest" ]] && EXPORTED+=("$dest")
    done < <(rtk_collect_gui_bundles "$BUNDLE_DIR" "$OUTPUTS_DIR")
  fi
done

echo -e "${BLUE}[3/3] Đang hoàn tất xuất thành phẩm vào ${OUTPUTS_DIR}...${NC}"
if [[ "$SKIP_SHA256" != "1" ]]; then
  rtk_write_sha256sums "$OUTPUTS_DIR" >/dev/null || true
fi

echo "----------------------------------------------------------"
echo -e "${GREEN}✔ Build Windows GUI thành công!${NC}"
echo -e "Đã xuất ra thư mục ${YELLOW}${OUTPUTS_DIR}${NC}:"
for f in "${EXPORTED[@]}"; do
  echo -e "  ${GREEN}$f${NC}"
done
