FROM docker.io/library/rust:1-trixie

ENV DEBIAN_FRONTEND=noninteractive \
    XWIN_CACHE_DIR=/cache/xwin \
    XDG_CACHE_HOME=/cache/xdg

RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    curl \
    clang \
    lld \
    llvm \
    nsis \
    cmake \
    pkg-config \
    libssl-dev \
    libayatana-appindicator3-dev \
    && rm -rf /var/lib/apt/lists/*

RUN rustup target add x86_64-pc-windows-msvc \
    && cargo install --locked cargo-xwin \
    && cargo install --locked tauri-cli --version "^2" \
    && mkdir -p /cache/xwin /cache/xdg

RUN rustup target add aarch64-pc-windows-msvc \
    && ln -sf clang /usr/bin/clang-cl

WORKDIR /work
