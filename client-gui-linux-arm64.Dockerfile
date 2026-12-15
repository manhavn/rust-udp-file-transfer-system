FROM docker.io/library/rust:1-trixie

ENV DEBIAN_FRONTEND=noninteractive

# Host dependencies for building tauri-cli and satisfying Tauri's host tray-icon check
RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    curl \
    pkg-config \
    libssl-dev \
    libayatana-appindicator3-1 \
    && rm -rf /var/lib/apt/lists/*

# Build tauri-cli BEFORE setting cross-compilation PKG_CONFIG env vars
RUN rustup target add aarch64-unknown-linux-gnu \
    && cargo install --locked tauri-cli --version "^2"

# Enable Debian multiarch arm64 and install cross-compiler + Tauri v2 arm64 libraries
RUN dpkg --add-architecture arm64 \
    && apt-get update \
    && apt-get install -y -o Dpkg::Options::="--force-overwrite" --no-install-recommends \
        gcc-aarch64-linux-gnu \
        g++-aarch64-linux-gnu \
        libc6-dev-arm64-cross \
        libwebkit2gtk-4.1-dev:arm64 \
        libgtk-3-dev:arm64 \
        libayatana-appindicator3-dev:arm64 \
        librsvg2-dev:arm64 \
        libssl-dev:arm64 \
    && rm -rf /var/lib/apt/lists/*

ENV CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc \
    CC_aarch64_unknown_linux_gnu=aarch64-linux-gnu-gcc \
    CXX_aarch64_unknown_linux_gnu=aarch64-linux-gnu-g++ \
    PKG_CONFIG_ALLOW_CROSS=1 \
    PKG_CONFIG_LIBDIR=/usr/lib/aarch64-linux-gnu/pkgconfig:/usr/share/pkgconfig \
    PKG_CONFIG_PATH=/usr/lib/aarch64-linux-gnu/pkgconfig

WORKDIR /work
