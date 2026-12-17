#!/bin/bash
# Script để đóng gói và biên dịch ứng dụng Desktop GUI (Tauri) cho Production

set -e

# Màu sắc hiển thị
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[0;33m'
BLUE='\033[0;34m'
NC='\033[0m' # No Color

ROOT="$(cd "$(dirname "$0")" && pwd)"
export PATH="${HOME}/.local/share/mise/shims:${HOME}/.local/bin:${HOME}/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:${PATH}"
source "$ROOT/scripts/export_outputs.sh"

HOST_OS="$(uname -s)"
OUTPUTS_DIR="${OUTPUTS_DIR:-$ROOT/outputs}"
SKIP_SHA256="${SKIP_SHA256:-0}"
TARGET_SPEC="${GUI_TARGETS:-}"
TARGET_OVERRIDE=""

usage() {
    cat <<EOF
Cách dùng: $0 [tùy chọn]

Tùy chọn:
  --target <triple|all>   Target Rust/Tauri hoặc danh sách cách nhau bởi dấu phẩy
                          (trên macOS mặc định: aarch64-apple-darwin,x86_64-apple-darwin,universal-apple-darwin)
  -h, --help              Hiển thị hướng dẫn này

Biến môi trường:
  GUI_TARGETS   Danh sách target mặc định nếu không truyền --target
  OUTPUTS_DIR   Thư mục xuất thành phẩm (mặc định: ${ROOT}/outputs)
  SKIP_SHA256   Đặt =1 để bỏ qua cập nhật SHA256SUMS.txt
EOF
}

while [ $# -gt 0 ]; do
    case "$1" in
        --target)
            if [ $# -lt 2 ]; then
                echo -e "${RED}Lỗi: --target cần một giá trị.${NC}" >&2
                exit 2
            fi
            TARGET_OVERRIDE="$2"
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

if [ -n "$TARGET_OVERRIDE" ]; then
    TARGET_SPEC="$TARGET_OVERRIDE"
fi

if [ -z "$TARGET_SPEC" ] && [ "$HOST_OS" = "Darwin" ]; then
    TARGET_SPEC="aarch64-apple-darwin,x86_64-apple-darwin,universal-apple-darwin"
elif [ "$TARGET_SPEC" = "all" ] && [ "$HOST_OS" = "Darwin" ]; then
    TARGET_SPEC="aarch64-apple-darwin,x86_64-apple-darwin,universal-apple-darwin"
fi

BUILD_TARGETS=()
if [ -n "$TARGET_SPEC" ]; then
    IFS=',' read -r -a RAW_TARGETS <<< "$TARGET_SPEC"
    for t in "${RAW_TARGETS[@]}"; do
        t="${t#"${t%%[![:space:]]*}"}"
        t="${t%"${t##*[![:space:]]}"}"
        [ -n "$t" ] && BUILD_TARGETS+=("$t")
    done
fi

echo -e "${BLUE}=== UDP Transfer System - Build Script cho Desktop GUI ===${NC}"

# 1. Chỉ kiểm tra và cài đặt dependencies trên Linux
if [ "$HOST_OS" == "Linux" ]; then
    echo -e "${BLUE}[1/4] Đang kiểm tra các thư viện đồ họa hệ thống (GTK, WebKit, SSL)...${NC}"
    MISSING_DEPS=()
    
    if command -v pkg-config &> /dev/null; then
        if ! pkg-config --exists gdk-3.0; then
            MISSING_DEPS+=("libgtk-3-dev")
        fi
        if ! pkg-config --exists webkit2gtk-4.1; then
            MISSING_DEPS+=("libwebkit2gtk-4.1-dev")
        fi
        if ! pkg-config --exists openssl; then
            MISSING_DEPS+=("libssl-dev")
        fi
    else
        MISSING_DEPS+=("libgtk-3-dev" "libwebkit2gtk-4.1-dev" "libssl-dev")
    fi
    
    if [ ${#MISSING_DEPS[@]} -ne 0 ]; then
        echo -e "${YELLOW}   -> Phát hiện thiếu thư viện hệ thống: ${MISSING_DEPS[*]}${NC}"
        echo -e "${YELLOW}   -> Yêu cầu quyền sudo để cập nhật hệ thống và tự động cài đặt...${NC}"
        sudo apt-get update
        sudo apt-get install -y "${MISSING_DEPS[@]}" build-essential libayatana-appindicator3-dev librsvg2-dev
    else
        echo -e "${GREEN}   -> Các thư viện hệ thống đã đầy đủ.${NC}"
    fi
fi

# Di chuyển tới thư mục client_gui
cd "$ROOT/client_gui"

# 2. Kiểm tra Node.js & npm
echo -e "${BLUE}[2/4] Đang kiểm tra Node.js & npm...${NC}"
if ! command -v node &> /dev/null; then
    echo -e "${RED}Lỗi: Node.js chưa được cài đặt. Vui lòng cài đặt Node.js trước khi build GUI.${NC}"
    exit 1
fi
if ! command -v npm &> /dev/null; then
    echo -e "${RED}Lỗi: npm chưa được cài đặt.${NC}"
    exit 1
fi
echo -e "${GREEN}   -> Node.js và npm đã sẵn sàng.${NC}"

# 3. Kiểm tra node_modules
echo -e "${BLUE}[3/4] Đang chuẩn bị các gói Node dependencies...${NC}"
if [ ! -d "node_modules" ]; then
    echo "Không tìm thấy thư mục node_modules. Đang chạy 'npm install'..."
    npm install
else
    echo -e "${GREEN}   -> Các thư viện Node.js đã sẵn sàng.${NC}"
fi

# 4. Chạy tauri build
echo -e "${BLUE}[4/4] Bắt đầu quá trình biên dịch và đóng gói Tauri GUI...${NC}"
echo "Quá trình này sẽ biên dịch mã nguồn Rust tối ưu hóa ở chế độ Release."
echo "----------------------------------------------------------"

EXPORTED=()
if [ ${#BUILD_TARGETS[@]} -gt 0 ]; then
    for t in "${BUILD_TARGETS[@]}"; do
        echo -e "${BLUE}   -> Building target: ${t}${NC}"
        if command -v rustup >/dev/null 2>&1; then
            if [ "$t" = "universal-apple-darwin" ]; then
                rustup target add aarch64-apple-darwin x86_64-apple-darwin >/dev/null
            else
                rustup target add "$t" >/dev/null
            fi
        fi
        rm -rf "$ROOT/target/$t/release/bundle"
        if [ "$t" = "universal-apple-darwin" ]; then
            cargo clean -p client_gui --release --target aarch64-apple-darwin
            cargo clean -p client_gui --release --target x86_64-apple-darwin
        else
            cargo clean -p client_gui --release --target "$t"
        fi
        npm run tauri build -- --target "$t"
        while IFS= read -r dest; do
            [ -n "$dest" ] && EXPORTED+=("$dest")
        done < <(rtk_collect_gui_bundles "$ROOT/target/$t/release/bundle" "$OUTPUTS_DIR")
    done
else
    rm -rf "$ROOT/target/release/bundle"
    cargo clean -p client_gui --release
    npm run tauri build
    while IFS= read -r dest; do
        [ -n "$dest" ] && EXPORTED+=("$dest")
    done < <(rtk_collect_gui_bundles "$ROOT/target/release/bundle" "$OUTPUTS_DIR")
fi

if [ "$SKIP_SHA256" != "1" ]; then
    rtk_write_sha256sums "$OUTPUTS_DIR" >/dev/null || true
fi

echo "----------------------------------------------------------"
echo -e "${GREEN}✔ Quá trình đóng gói thành công!${NC}"
if [ ${#BUILD_TARGETS[@]} -gt 0 ]; then
    echo -e "Tệp tin cài đặt ứng dụng đã được xuất ra tại các thư mục target/.../release/bundle/"
else
    echo -e "Tệp tin cài đặt ứng dụng đã được xuất ra tại:"
    echo -e "${YELLOW}target/release/bundle/${NC}"
fi
if [ ${#EXPORTED[@]} -gt 0 ]; then
    echo -e "Đã xuất ra thư mục outputs/:"
    for f in "${EXPORTED[@]}"; do
        echo -e "  ${GREEN}$f${NC}"
    done
fi
