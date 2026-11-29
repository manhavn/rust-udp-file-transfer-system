# Desktop GUI (Tauri v2)

The cross-platform desktop client for **Linux, macOS, and Windows** uses Tauri v2, Rust, HTML, CSS, and JavaScript. It provides a file picker, optional demo-file creator, server configuration, direct/background upload actions, transfer history, and SHA-256 hashes.

## Prerequisites

Install a recent Rust toolchain, Node.js, and npm. Tauri also needs platform-specific WebView dependencies.

**Ubuntu / Debian**:

```bash
sudo apt-get update
sudo apt-get install -y libwebkit2gtk-4.1-dev build-essential curl wget file \
  libssl-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev
```

**macOS**:

```bash
xcode-select --install
```

**Windows**: install Microsoft C++ Build Tools (Desktop development with C++) and WebView2 Runtime.

## Run and build

From `client_gui/`:

```bash
npm install
npm run tauri dev
npm run tauri build
```

Tauri bundles are placed in the Tauri build output directory, usually `src-tauri/target/release/bundle/` for a standalone build. Output formats depend on the host OS (Linux `.deb` / AppImage, Windows `.msi` / `.exe`, macOS `.app` / `.dmg`).

## Language support (EN / VI)

Click **EN** or **VI** at the top-right of the application. English is the default on first launch; the selected language is saved to `localStorage` under `app_language` and restored at startup. No restart is necessary.

- `src/i18n.js` holds the English and Vietnamese dictionaries.
- `src/index.html` uses `data-i18n`, `data-i18n-placeholder`, and `data-i18n-default` attributes for static messages.
- `src/main.js` uses `t(key, params)` for runtime statuses, validation errors, and history details.
- The **native system tray menu** (Open / Hide to system tray / Quit) follows the same language, updates without a restart, and remembers it across launches. The native file picker title is also translated.
- `src-tauri/src/lib.rs` contains native EN/VI tray labels and the `set_tray_language` Tauri command. Native tray preferences are also saved in the app config directory (`tray-language.txt`), while the UI still uses `localStorage`.

The active transfer is not interrupted by changing the language. History is retained; previously recorded free-form error text may remain in its original language.

## Source structure

- `src/index.html` — application layout and EN / VI selector.
- `src/styles.css` — dark UI, responsive layout, and language selector styling.
- `src/i18n.js` — translation resources and language preference.
- `src/main.js` — UI state, validation, history, Tauri command calls, and localization.
- `src-tauri/src/lib.rs` — Rust backend functions such as `select_file`, `calculate_hash`, and `perform_upload`.

Configuration and history are saved locally in the application WebView. The background action runs asynchronously in the desktop app; it is **not** an OS-level background service after the desktop app itself exits.
