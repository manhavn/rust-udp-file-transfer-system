# 📡 RTK UDP File Transfer System

A high-performance file transfer system built in **Rust**, combining a custom reliable UDP transport, an HTTP REST API for upload coordination, and a real-time server dashboard. Clients include a command-line tool, a **Tauri desktop app** (Linux, Windows, macOS), and an **Android app** (Kotlin + Jetpack Compose).

## Features

- **Custom UDP protocol:** byte-delimited packets (`255u8`) and greedy digit grouping to encode numeric packet metadata safely.
- **Reliable delivery:** retransmission, timeouts, exponential backoff, duplicate detection, and idempotent server-side writes.
- **Resumable uploads:** resume from an acknowledged, block-aligned checkpoint following a connection interruption.
- **Persistence:** SQLite (`db/data.sqlite`) stores transfer records across server restarts.
- **Durable writes:** upload checkpoints are updated after successful disk writes.
- **Automatic cleanup:** configurable cleanup of completed, incomplete, and orphaned files.
- **Cross-platform clients:** Rust CLI, Tauri desktop UI, and Android foreground-service uploads.
- **English / Vietnamese UI:** both Android and desktop default to **English** and offer an **EN / VI** toggle. Language preferences are saved locally and applied without a restart.
- **Background Android uploads:** foreground service continues transfers when you switch apps; Android 13+ notification permission is optional for starting that service. Device battery restrictions may still apply.

## Repository layout

| Path | Purpose |
| --- | --- |
| `common/` | UDP packet structures, encoding, and parsing. |
| `server/` | UDP receiver, HTTP API, real-time dashboard, database, and cleanup. |
| `client_cli/` | Command-line sender with SHA-256 support. |
| `client_gui/` | Tauri v2 desktop application. See [desktop README](client_gui/README.md). |
| `client_lib/` | Rust C-FFI library used by Android and other integrations. |
| `android-app/` | Android application. See [Android README](android-app/README.md). |
| `scripts/` | Per-platform server and sender scripts. |
| `docker/`, `podman/` | Container launch scripts. |
| `docs/` | Protocol, deployment, and integration documents. |

## Prerequisites

Install a recent Rust toolchain with Cargo. Building the desktop client also requires Node.js, npm, and platform-specific Tauri dependencies; see the desktop README. Building the Android app requires an Android SDK/NDK, JDK, Gradle, and the required Rust Android targets; see the Android README.

## Build

From the repository root:

```bash
cargo build --release
```

The default Rust binaries are placed in `target/release/`.

Interactive cross-compilation scripts:

```bash
./build_server.sh  # choose a server target
./build_client.sh  # choose a CLI target
```

Build release packages for all supported targets available on your build host:

```bash
./build_all.sh              # build all supported components
./build_all.sh android      # signed Android release APK only
./build_all.sh rust gui     # Rust packages and desktop GUI
./build_all.sh --keep       # retain existing files in outputs/
TARGETS=x86_64-unknown-linux-musl ./build_all.sh rust
```

Successful artifacts are placed in `outputs/`, along with `SHA256SUMS.txt`. The scripts build components independently and report failures if a toolchain is not installed. The project version comes from `common/Cargo.toml` and can be overridden using `VERSION`.

## Quick start

**1. Start a server** (defaults: UDP `5000`, HTTP `8080`):

```bash
# Linux / macOS
./scripts/run_server_linux.sh
# or: ./scripts/run_server_macos.sh

# Windows (Command Prompt)
scripts\run_server_windows.bat
```

**2. Upload a file:**

```bash
# Linux
./scripts/send_file_linux.sh video.mp4 127.0.0.1 5000 8080

# macOS
./scripts/send_file_macos.sh video.mp4 127.0.0.1 5000 8080

# Windows (Command Prompt)
scripts\send_file_windows.bat video.mp4 127.0.0.1 5000 8080
```

Or run the compiled CLI directly:

```bash
./target/release/client_cli video.mp4 \
  --server-ip 127.0.0.1 \
  --udp-port 5000 \
  --http-port 8080 \
  --block-size 16384 \
  --log-progress
```

Set an optional download password for the transferred file with `--password mysecret123`.

**3. Launch the desktop GUI:**

```bash
cd client_gui
npm install
npm run tauri dev
# or: npm run tauri build
```

**4. Build the Android app:** from the project root, run `./build_debug.sh` or `./build_release.sh`. See [Android setup](android-app/README.md) for native library requirements and background-upload notes.

## Application language settings (i18n)

Both graphical clients start in **English (EN)** unless the user previously selected Vietnamese:

- **Android:** tap **EN** or **VI** in the compact language switch above the main screen. Translation resources are in `android-app/app/src/main/res/values/strings.xml` (English) and `values-vi/strings.xml` (Vietnamese). The selection is saved in SharedPreferences.
- **Desktop:** select **EN** or **VI** in the top-right corner. Translation dictionaries are in `client_gui/src/i18n.js`. The selection is stored in `localStorage`.

Changing the language does not change the transfer protocol or interrupt an active upload. Upload history is preserved. Some legacy history entries or errors originally recorded as free-form text may retain their original language.

## Server options

| Option | Default | Description |
| --- | --- | --- |
| `--udp-port` | `5000` | UDP upload listener. |
| `--http-port` | `8080` | REST API and dashboard listener. |
| `--upload-dir` | `./uploads` | Where incoming files are written. |
| `--db-path` | `./db/data.sqlite` | SQLite database path. |
| `--cleanup-interval` | `5` | Cleanup scan interval (minutes). |
| `--incomplete-timeout` | `60` | Incomplete-file retention (minutes). |
| `--completed-timeout` | `15` | Completed-file retention (minutes). |
| `--disable-request-log` | false | Disable HTTP/UDP request and progress logging. |

Example:

```bash
./run_server.sh --udp-port 5000 --http-port 8080 \
  --upload-dir ./uploads --db-path ./db/data.sqlite \
  --cleanup-interval 5 --incomplete-timeout 60 --completed-timeout 15
```

On Windows, use `run_server.bat` instead.

### Linux service management

The server binary includes service commands for systemd:

```bash
rtk-udp-server enable --now
sudo rtk-udp-server enable --system --now --udp-port 5000 --http-port 8080
rtk-udp-server status
rtk-udp-server start
rtk-udp-server stop
rtk-udp-server restart
rtk-udp-server disable
rtk-udp-server logs -f
rtk-udp-server install
rtk-udp-server uninstall
```

A binary installed via [mise](https://mise.jdx.dev/) can use the GitHub release entry:

```bash
mise use -g github:manhavn/rust-udp-file-transfer-system
rtk-udp-server --help
rtk-udp-client --help
```

## CLI options

| Option | Default | Description |
| --- | --- | --- |
| positional `file_path` | required | File to upload. |
| `--server-ip`, `-s` | `127.0.0.1` | Destination host. |
| `--udp-port`, `-u` | `5000` | Destination UDP port. |
| `--http-port`, `-t` | `8080` | Destination HTTP port. |
| `--block-size`, `-b` | `16384` | UDP block size in bytes. |
| `--log-progress` | false | Emit line-by-line progress logs. |
| `--password`, `-p` | none | Download password for this file. |

## Environment variables

CLI arguments take precedence over environment variables.

| Server variable | Default | Description |
| --- | --- | --- |
| `UDP_PORT` | `5000` | UDP port. |
| `HTTP_PORT` | `8080` | HTTP port. |
| `UPLOAD_DIR` | `./uploads` | Upload directory. |
| `DB_PATH` | `./db/data.sqlite` | SQLite path. |
| `CLEANUP_INTERVAL` | `5` | Cleanup interval in minutes. |
| `INCOMPLETE_TIMEOUT` | `60` | Incomplete-file retention in minutes. |
| `COMPLETED_TIMEOUT` | `15` | Completed-file retention in minutes. |
| `DISABLE_REQUEST_LOG` | `false` | Disable logging. |

| Client variable | Default | Description |
| --- | --- | --- |
| `FILE_PATH` | required | File to send. |
| `SERVER_IP` | `127.0.0.1` | Destination host. |
| `UDP_PORT` | `5000` | Destination UDP port. |
| `HTTP_PORT` | `8080` | Destination HTTP port. |
| `BLOCK_SIZE` | `16384` | UDP block size in bytes. |
| `LOG_PROGRESS` | `false` | Log each progress update. |
| `DOWNLOAD_PASSWORD` | none | Optional password. |

## Docker and Podman

Use the provided build helper for cached, interactive image builds:

```bash
./build_container.sh
```

Or build images manually:

```bash
docker build -f builder.Dockerfile -t rtk.builder/base:latest .
docker build -f runtime.Dockerfile -t rtk.runtime/base:latest .
docker build -f dep-cache.Dockerfile -t rtk.app/dep-cache:latest .
docker build -f server.Dockerfile -t rtk.udp/server .
docker build -f client.Dockerfile -t rtk.udp/client .
docker save rtk.udp/server -o rtk-udp-server.tar
docker save rtk.udp/client -o rtk-udp-client.tar
```

The helper can remove intermediate images to save disk space. Re-import the saved images if needed:

```bash
docker load -i rtk-udp-server.tar
docker load -i rtk-udp-client.tar
```

Launch with the wrapper scripts:

```bash
./docker/run_server.sh --udp-port 5000 --http-port 8080
./docker/run_client.sh video.mp4 --server-ip 192.168.1.100

# or using Podman:
./podman/run_server.sh --udp-port 5000 --http-port 8080
./podman/run_client.sh video.mp4 --server-ip 192.168.1.100
```

Or run a container directly (use `:Z` on mounted volumes with SELinux-enabled Podman):

```bash
docker run -d --name rtk-server -p 5000:5000/udp -p 8080:8080/tcp \
  -v "$(pwd)/uploads:/app/uploads" -v "$(pwd)/db:/app/db" rtk.udp/server

docker run --rm -it -v "$(pwd):/data:ro" rtk.udp/client /data/video.mp4 \
  --server-ip 192.168.1.100 --udp-port 5000 --http-port 8080
```

## Documentation

- [Protocol specification](docs/protocol_spec.md)
- [Deployment guide](docs/deployment_guide.md)
- [Android integration](docs/android_integration.md)
- [Android background uploads](android-app/BACKGROUND_UPLOAD.md)
- [Desktop setup](client_gui/README.md)

The original Vietnamese version of this guide remains available as [README.vi.md](README.vi.md).
