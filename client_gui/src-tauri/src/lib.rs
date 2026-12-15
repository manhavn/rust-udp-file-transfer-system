use std::ffi::CString;
use std::fs::{self, File};
use std::io::Write;
use std::os::raw::c_char;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Manager, RunEvent, WindowEvent,
};

struct AppQuitState(AtomicBool);

#[cfg(desktop)]
struct TrayId(String);

struct SingleInstancePath(PathBuf);

#[cfg(desktop)]
fn tray_id_for_pid(pid: u32) -> String {
    format!("rtk-udp-transfer-tray-{pid}")
}

#[cfg(desktop)]
fn cleanup_tray(app: &tauri::AppHandle) {
    if let Some(tray_id) = app.try_state::<TrayId>() {
        if let Some(tray) = app.remove_tray_by_id(tray_id.0.as_str()) {
            let _ = tray.set_visible(false);
            drop(tray);
        }
    }
}

mod single_instance {
    use std::io::{Read, Write};
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    const ACTIVATE_CMD: &[u8] = b"rtk-udp-transfer:show\n";
    const ACTIVATE_ACK: &[u8] = b"ok\n";
    const IO_TIMEOUT: Duration = Duration::from_millis(500);

    pub enum AcquireResult {
        Primary(Guard),
        ActivatedExisting,
        Unavailable,
    }

    #[cfg(unix)]
    mod imp {
        use super::*;
        use std::fs;
        use std::io::ErrorKind;
        use std::os::unix::net::{UnixListener, UnixStream};

        pub struct Guard {
            path: PathBuf,
            listener: UnixListener,
        }

        pub fn default_endpoint_path() -> PathBuf {
            if let Some(runtime_dir) = std::env::var_os("XDG_RUNTIME_DIR") {
                if !runtime_dir.is_empty() {
                    return PathBuf::from(runtime_dir).join("com.dev.client-gui.sock");
                }
            }
            let user = std::env::var("USER").unwrap_or_else(|_| "user".to_string());
            let sanitized_user: String = user
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                        c
                    } else {
                        '_'
                    }
                })
                .collect();
            std::env::temp_dir().join(format!("com.dev.client-gui-{sanitized_user}.sock"))
        }

        fn try_activate(path: &Path) -> bool {
            let Ok(mut stream) = UnixStream::connect(path) else {
                return false;
            };
            let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
            let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
            if stream.write_all(ACTIVATE_CMD).is_err() || stream.flush().is_err() {
                return false;
            }
            let mut ack = [0u8; ACTIVATE_ACK.len()];
            stream.read_exact(&mut ack).is_ok() && ack.as_slice() == ACTIVATE_ACK
        }

        impl Guard {
            pub fn acquire_at(path: PathBuf) -> AcquireResult {
                if try_activate(&path) {
                    return AcquireResult::ActivatedExisting;
                }
                if let Some(parent) = path.parent() {
                    if let Err(err) = fs::create_dir_all(parent) {
                        eprintln!("Could not create single-instance socket directory: {err}");
                        return AcquireResult::Unavailable;
                    }
                }
                let _ = fs::remove_file(&path);
                match UnixListener::bind(&path) {
                    Ok(listener) => AcquireResult::Primary(Guard { path, listener }),
                    Err(err) if err.kind() == ErrorKind::AddrInUse => {
                        if try_activate(&path) {
                            AcquireResult::ActivatedExisting
                        } else {
                            eprintln!("Single-instance socket already in use: {err}");
                            AcquireResult::Unavailable
                        }
                    }
                    Err(err) => {
                        eprintln!("Could not bind single-instance socket: {err}");
                        AcquireResult::Unavailable
                    }
                }
            }

            pub fn spawn_listener<F: Fn() + Send + 'static>(self, on_activate: F) -> PathBuf {
                let path = self.path;
                let listener = self.listener;
                std::thread::spawn(move || {
                    for stream in listener.incoming() {
                        let Ok(mut stream) = stream else {
                            break;
                        };
                        let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
                        let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
                        let mut cmd = [0u8; ACTIVATE_CMD.len()];
                        if stream.read_exact(&mut cmd).is_ok() && cmd.as_slice() == ACTIVATE_CMD {
                            let _ = stream.write_all(ACTIVATE_ACK);
                            let _ = stream.flush();
                            on_activate();
                        }
                    }
                });
                path
            }
        }

        pub fn cleanup(path: &Path) {
            let _ = fs::remove_file(path);
        }
    }

    #[cfg(not(unix))]
    mod imp {
        use super::*;
        use std::fs;
        use std::net::{SocketAddr, TcpListener, TcpStream};

        pub struct Guard {
            path: PathBuf,
            listener: TcpListener,
        }

        pub fn default_endpoint_path() -> PathBuf {
            std::env::temp_dir().join("com.dev.client-gui.port")
        }

        fn try_activate(path: &Path) -> bool {
            let Ok(port_str) = fs::read_to_string(path) else {
                return false;
            };
            let Ok(port) = port_str.trim().parse::<u16>() else {
                return false;
            };
            let addr = SocketAddr::from(([127, 0, 0, 1], port));
            let Ok(mut stream) = TcpStream::connect_timeout(&addr, IO_TIMEOUT) else {
                return false;
            };
            let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
            let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
            if stream.write_all(ACTIVATE_CMD).is_err() || stream.flush().is_err() {
                return false;
            }
            let mut ack = [0u8; ACTIVATE_ACK.len()];
            stream.read_exact(&mut ack).is_ok() && ack.as_slice() == ACTIVATE_ACK
        }

        impl Guard {
            pub fn acquire_at(path: PathBuf) -> AcquireResult {
                if try_activate(&path) {
                    return AcquireResult::ActivatedExisting;
                }
                if let Some(parent) = path.parent() {
                    if let Err(err) = fs::create_dir_all(parent) {
                        eprintln!("Could not create single-instance port directory: {err}");
                        return AcquireResult::Unavailable;
                    }
                }
                let _ = fs::remove_file(&path);
                let listener = match TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0))) {
                    Ok(listener) => listener,
                    Err(err) => {
                        eprintln!("Could not bind single-instance listener: {err}");
                        return AcquireResult::Unavailable;
                    }
                };
                let Ok(local_addr) = listener.local_addr() else {
                    return AcquireResult::Unavailable;
                };
                if let Err(err) = fs::write(&path, local_addr.port().to_string()) {
                    eprintln!("Could not write single-instance port file: {err}");
                    return AcquireResult::Unavailable;
                }
                AcquireResult::Primary(Guard { path, listener })
            }

            pub fn spawn_listener<F: Fn() + Send + 'static>(self, on_activate: F) -> PathBuf {
                let path = self.path;
                let listener = self.listener;
                std::thread::spawn(move || {
                    for stream in listener.incoming() {
                        let Ok(mut stream) = stream else {
                            break;
                        };
                        let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
                        let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
                        let mut cmd = [0u8; ACTIVATE_CMD.len()];
                        if stream.read_exact(&mut cmd).is_ok() && cmd.as_slice() == ACTIVATE_CMD {
                            let _ = stream.write_all(ACTIVATE_ACK);
                            let _ = stream.flush();
                            on_activate();
                        }
                    }
                });
                path
            }
        }

        pub fn cleanup(path: &Path) {
            let _ = fs::remove_file(path);
        }
    }

    pub use imp::Guard;

    pub fn acquire() -> AcquireResult {
        Guard::acquire_at(imp::default_endpoint_path())
    }

    #[cfg(test)]
    pub fn acquire_at(path: PathBuf) -> AcquireResult {
        Guard::acquire_at(path)
    }

    pub fn cleanup(path: &Path) {
        imp::cleanup(path);
    }
}

// Native tray menu items live in Rust, outside the WebView's JavaScript i18n.
// Keep their handles so the EN/VI selector can update their text at runtime.
struct TrayMenuItems {
    show: MenuItem<tauri::Wry>,
    hide: MenuItem<tauri::Wry>,
    quit: MenuItem<tauri::Wry>,
}

fn tray_labels(language: &str) -> (&'static str, &'static str, &'static str) {
    match language {
        "vi" => (
            "Mở RTK UDP Transfer",
            "Ẩn xuống khay hệ thống",
            "Thoát hoàn toàn",
        ),
        _ => (
            "Open RTK UDP Transfer",
            "Hide to system tray",
            "Quit application",
        ),
    }
}

// Persist the native tray locale as well as the WebView's localStorage locale,
// so the tray starts in the previously selected language before the UI loads.
fn tray_language_path(app: &tauri::AppHandle) -> Option<PathBuf> {
    app.path()
        .app_config_dir()
        .ok()
        .map(|directory| directory.join("tray-language.txt"))
}

fn saved_tray_language(app: &tauri::AppHandle) -> &'static str {
    if tray_language_path(app)
        .and_then(|path| fs::read_to_string(path).ok())
        .is_some_and(|value| value.trim() == "vi")
    {
        "vi"
    } else {
        "en"
    }
}

#[tauri::command]
fn set_tray_language(app: tauri::AppHandle, language: String) -> Result<(), String> {
    let language = if language == "vi" { "vi" } else { "en" };
    let (show, hide, quit) = tray_labels(language);
    let items = app
        .try_state::<TrayMenuItems>()
        .ok_or_else(|| "System tray is not initialized".to_string())?;
    items
        .show
        .set_text(show)
        .map_err(|error| error.to_string())?;
    items
        .hide
        .set_text(hide)
        .map_err(|error| error.to_string())?;
    items
        .quit
        .set_text(quit)
        .map_err(|error| error.to_string())?;

    if let Some(path) = tray_language_path(&app) {
        if let Some(directory) = path.parent() {
            if let Err(error) =
                fs::create_dir_all(directory).and_then(|_| fs::write(&path, language))
            {
                // The WebView still persists the choice in localStorage and will
                // synchronize the tray again when it next launches.
                eprintln!("Could not save tray language: {error}");
            }
        }
    }
    Ok(())
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
struct SavedWindowGeometry(Mutex<Option<(tauri::PhysicalSize<u32>, bool)>>);

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn capture_window_geometry(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        if !window.is_visible().unwrap_or(true) {
            return;
        }
        let is_maximized = window.is_maximized().unwrap_or(false);
        let size = window
            .inner_size()
            .ok()
            .filter(|s| s.width >= 680 && s.height >= 560);
        if let Ok(mut guard) = app.state::<SavedWindowGeometry>().0.lock() {
            let prev_size = guard.map(|(prev, _)| prev);
            if let Some(s) = size.or(prev_size) {
                *guard = Some((s, is_maximized));
            }
        }
    }
}

fn show_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let was_hidden = !window.is_visible().unwrap_or(true);
        let _ = window.unminimize();
        let _ = window.show();

        #[cfg(not(target_os = "linux"))]
        {
            let _ = was_hidden;
            let _ = window.set_focus();
        }

        #[cfg(target_os = "linux")]
        {
            let win = window.clone();
            let app_handle = app.clone();
            tauri::async_runtime::spawn(async move {
                // Allow GTK/tao to process WindowRequest::Visible(true) and close the tray menu
                // before issuing set_focus(), otherwise tao's get_visible() check drops Focus.
                tokio::time::sleep(std::time::Duration::from_millis(60)).await;
                let _ = win.set_focus();

                if was_hidden {
                    // Workaround for Linux Wayland/GTK3 (Tauri #11856): toggling resizable
                    // forces GTK/Wayland to rebuild CSD headerbar input regions so
                    // minimize/maximize/close buttons respond after hide() -> show().
                    let _ = win.set_resizable(false);
                    tokio::time::sleep(std::time::Duration::from_millis(30)).await;
                    let _ = win.set_resizable(true);
                    let _ = win.set_minimizable(true);
                    let _ = win.set_maximizable(true);
                    let _ = win.set_closable(true);

                    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                    let saved = app_handle
                        .state::<SavedWindowGeometry>()
                        .0
                        .lock()
                        .ok()
                        .and_then(|g| *g);
                    if let Some((saved_size, was_maximized)) = saved {
                        if was_maximized {
                            let _ = win.maximize();
                        } else {
                            let _ = win.set_size(tauri::Size::Physical(saved_size));
                        }
                    }
                    let _ = win.set_focus();
                }
            });
        }
    }
}

fn hide_main_window(app: &tauri::AppHandle) {
    capture_window_geometry(app);
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
}

#[cfg(desktop)]
fn setup_tray(app: &tauri::App) -> tauri::Result<()> {
    let (show_text, hide_text, quit_text) = tray_labels(saved_tray_language(app.handle()));
    let show_item = MenuItem::with_id(app, "show", show_text, true, None::<&str>)?;
    let hide_item = MenuItem::with_id(app, "hide", hide_text, true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let quit_item = MenuItem::with_id(app, "quit", quit_text, true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show_item, &hide_item, &separator, &quit_item])?;

    // Register the live menu handles before the WebView can invoke a locale update.
    app.manage(TrayMenuItems {
        show: show_item.clone(),
        hide: hide_item.clone(),
        quit: quit_item.clone(),
    });

    let tray_id = tray_id_for_pid(std::process::id());
    app.manage(TrayId(tray_id.clone()));

    TrayIconBuilder::with_id(tray_id.as_str())
        .icon(tauri::include_image!("icons/128x128.png"))
        .tooltip("RTK UDP Transfer")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => show_main_window(app),
            "hide" => hide_main_window(app),
            "quit" => {
                if app.state::<AppQuitState>().0.swap(true, Ordering::SeqCst) {
                    return;
                }
                let app_handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    let handle_for_cleanup = app_handle.clone();
                    let _ = app_handle.run_on_main_thread(move || {
                        cleanup_tray(&handle_for_cleanup);
                    });
                    tokio::time::sleep(std::time::Duration::from_millis(80)).await;
                    app_handle.exit(0);
                });
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        })
        .build(app)?;

    Ok(())
}

#[tauri::command]
fn select_file(language: String) -> Option<String> {
    rfd::FileDialog::new()
        .set_title(if language == "vi" {
            "Chọn file để tải lên"
        } else {
            "Select a file to upload"
        })
        .pick_file()
        .map(|p| p.to_string_lossy().into_owned())
}

#[tauri::command]
fn get_file_size(file_path: String) -> Result<u64, String> {
    std::fs::metadata(&file_path)
        .map(|m| m.len())
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn create_demo_file(content: String, file_name: String) -> Result<String, String> {
    let temp_dir = std::env::temp_dir();
    let file_path = temp_dir.join(&file_name);

    let mut file = File::create(&file_path).map_err(|e| e.to_string())?;
    file.write_all(content.as_bytes())
        .map_err(|e| e.to_string())?;

    Ok(file_path.to_string_lossy().into_owned())
}

#[tauri::command]
async fn calculate_hash(file_path: String) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        let c_file_path = CString::new(file_path).map_err(|e| e.to_string())?;
        let mut out_buf = vec![0u8; 256];
        let res = client_lib::rtk_calculate_hash_id(
            c_file_path.as_ptr(),
            out_buf.as_mut_ptr() as *mut c_char,
            out_buf.len(),
        );
        if res == 0 {
            let len = out_buf
                .iter()
                .position(|&x| x == 0)
                .unwrap_or(out_buf.len());
            let hash_str = std::str::from_utf8(&out_buf[..len])
                .map_err(|e| e.to_string())?
                .to_string();
            Ok(hash_str)
        } else {
            Err(format!("Error code {}", res))
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn perform_upload(
    file_path: String,
    server_ip: String,
    udp_port: u16,
    http_port: u16,
    block_size: usize,
    password: Option<String>,
) -> Result<i32, String> {
    tokio::task::spawn_blocking(move || {
        let c_file_path = CString::new(file_path).map_err(|e| e.to_string())?;
        let c_server_ip = CString::new(server_ip).map_err(|e| e.to_string())?;

        let c_password = match password {
            Some(ref p) if !p.is_empty() => {
                Some(CString::new(p.clone()).map_err(|e| e.to_string())?)
            }
            _ => None,
        };

        let pwd_ptr = match c_password {
            Some(ref cp) => cp.as_ptr(),
            None => std::ptr::null(),
        };

        let res = client_lib::rtk_upload_file_with_password(
            c_file_path.as_ptr(),
            c_server_ip.as_ptr(),
            udp_port,
            http_port,
            block_size,
            pwd_ptr,
        );

        Ok(res)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let mut single_instance_guard = match single_instance::acquire() {
        single_instance::AcquireResult::Primary(guard) => Some(guard),
        single_instance::AcquireResult::ActivatedExisting => return,
        single_instance::AcquireResult::Unavailable => None,
    };

    let app = tauri::Builder::default()
        .manage(AppQuitState(AtomicBool::new(false)))
        .manage(SavedWindowGeometry(Mutex::new(None)))
        .plugin(tauri_plugin_opener::init())
        .setup(move |app| {
            #[cfg(desktop)]
            setup_tray(app)?;

            if let Some(guard) = single_instance_guard.take() {
                let app_handle = app.handle().clone();
                let endpoint_path = guard.spawn_listener(move || {
                    let handle = app_handle.clone();
                    let _ = app_handle.run_on_main_thread(move || {
                        show_main_window(&handle);
                    });
                });
                app.manage(SingleInstancePath(endpoint_path));
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let is_quitting = window
                    .app_handle()
                    .state::<AppQuitState>()
                    .0
                    .load(Ordering::SeqCst);
                if !is_quitting {
                    api.prevent_close();
                    capture_window_geometry(window.app_handle());
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            set_tray_language,
            select_file,
            get_file_size,
            create_demo_file,
            calculate_hash,
            perform_upload
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    app.run(|app_handle, event| match event {
        RunEvent::ExitRequested { api, .. } => {
            let is_quitting = app_handle.state::<AppQuitState>().0.load(Ordering::SeqCst);
            if !is_quitting {
                api.prevent_exit();
            }
        }
        RunEvent::Exit => {
            #[cfg(desktop)]
            cleanup_tray(app_handle);
            if let Some(path) = app_handle.try_state::<SingleInstancePath>() {
                single_instance::cleanup(&path.0);
            }
        }
        _ => {}
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(desktop)]
    #[test]
    fn tray_id_is_unique_per_pid() {
        let a = tray_id_for_pid(101);
        let b = tray_id_for_pid(202);
        assert_ne!(a, b);
        assert!(a.starts_with("rtk-udp-transfer-tray-"));
    }

    #[test]
    fn single_instance_activates_existing_and_recovers_stale_endpoint() {
        let dir = std::env::temp_dir().join(format!(
            "rtk-gui-single-instance-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let endpoint = dir.join("instance.endpoint");

        // Stale endpoint file should be cleaned up and acquired as primary.
        fs::create_dir_all(&dir).unwrap();
        fs::write(&endpoint, "99999").unwrap();

        let guard = match single_instance::acquire_at(endpoint.clone()) {
            single_instance::AcquireResult::Primary(g) => g,
            _ => panic!("expected stale endpoint to be replaced and acquired as primary"),
        };

        let (tx, rx) = std::sync::mpsc::channel();
        let active_path = guard.spawn_listener(move || {
            let _ = tx.send(());
        });

        match single_instance::acquire_at(active_path.clone()) {
            single_instance::AcquireResult::ActivatedExisting => {}
            _ => panic!("expected second instance to activate existing primary"),
        }

        rx.recv_timeout(std::time::Duration::from_secs(2))
            .expect("expected activation callback to fire");

        single_instance::cleanup(&active_path);
        let _ = fs::remove_dir_all(&dir);
    }
}
