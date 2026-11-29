#!/usr/bin/env bash
# Shared bash-3.2-compatible helpers for exporting release/build artifacts to ./outputs.

rtk_lower() {
    printf '%s' "$1" | tr '[:upper:]' '[:lower:]'
}

rtk_upper() {
    printf '%s' "$1" | tr '[:lower:]' '[:upper:]'
}

rtk_version() {
    local root="$1"
    local ver="${VERSION:-}"
    if [[ -z "$ver" && -f "$root/common/Cargo.toml" ]]; then
        ver="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$root/common/Cargo.toml" | head -1)"
    fi
    printf '%s' "${ver:-0.0.0}"
}

rtk_host_triple() {
    local triple=""
    if command -v rustc >/dev/null 2>&1; then
        triple="$(rustc -vV 2>/dev/null | sed -n 's/^host: //p' | head -1)"
    fi
    if [[ -z "$triple" ]]; then
        triple="$(rtk_lower "$(uname -s)-$(uname -m)")"
    fi
    printf '%s' "$triple"
}

rtk_sha256() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$@"
    elif command -v shasum >/dev/null 2>&1; then
        shasum -a 256 "$@"
    else
        echo "error: neither sha256sum nor shasum is available" >&2
        return 1
    fi
}

rtk_write_sha256sums() {
    local outputs_dir="$1"
    mkdir -p "$outputs_dir"
    (
        cd "$outputs_dir"
        local files=() file
        while IFS= read -r -d '' file; do
            file="${file#./}"
            if [[ "$file" != "SHA256SUMS.txt" && "$file" != "SHA256SUMS.tmp" ]]; then
                files+=("$file")
            fi
        done < <(find . -maxdepth 1 -type f -print0 | sort -z)

        if (( ${#files[@]} == 0 )); then
            return 1
        fi
        rtk_sha256 "${files[@]}" > SHA256SUMS.tmp
        mv -f SHA256SUMS.tmp SHA256SUMS.txt
    )
}

rtk_collect_gui_bundles() {
    local bundle_dir="$1"
    local dest_dir="$2"
    mkdir -p "$dest_dir"
    [[ -d "$bundle_dir" ]] || return 0

    local file name ext stem dest copied=0
    while IFS= read -r -d '' file; do
        name="$(basename "$file")"
        ext="${name##*.}"
        stem="${name%.*}"
        stem="$(rtk_lower "$stem")"
        stem="${stem// /-}"
        dest="$dest_dir/${stem}.${ext}"
        cp -f "$file" "$dest"
        printf '%s\n' "$dest"
        copied=$((copied + 1))
    done < <(find "$bundle_dir" -type f \( -name '*.deb' -o -name '*.rpm' -o -name '*.AppImage' \
             -o -name '*.dmg' -o -name '*.msi' -o -name '*.exe' \) -print0)

    if (( copied == 0 )) && [[ "$(uname -s)" == "Darwin" ]] && [[ -d "$bundle_dir/macos" ]]; then
        local app
        while IFS= read -r -d '' app; do
            name="$(basename "$app")"
            stem="${name%.app}"
            stem="$(rtk_lower "$stem")"
            stem="${stem// /-}"
            dest="$dest_dir/${stem}.app.zip"
            rm -f "$dest"
            if command -v ditto >/dev/null 2>&1; then
                ditto -c -k --sequesterRsrc --keepParent "$app" "$dest"
            elif command -v zip >/dev/null 2>&1; then
                (cd "$(dirname "$app")" && zip -qry "$dest" "$name")
            else
                continue
            fi
            printf '%s\n' "$dest"
            copied=$((copied + 1))
        done < <(find "$bundle_dir/macos" -maxdepth 1 -type d -name '*.app' -print0)
    fi

    return 0
}

rtk_export_file() {
    local src_file="$1"
    local outputs_dir="$2"
    local dest_name="${3:-$(basename "$src_file")}"
    [[ -f "$src_file" ]] || { echo "error: artifact not found: $src_file" >&2; return 1; }
    mkdir -p "$outputs_dir"
    local dest="$outputs_dir/$dest_name"
    cp -f "$src_file" "$dest"
    rtk_write_sha256sums "$outputs_dir" >/dev/null || true
    printf '%s\n' "$dest"
}
