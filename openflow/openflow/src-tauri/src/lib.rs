mod asr;
mod audio;
mod catalog;
mod cleanup;
mod dictation;
mod history;
mod insert;
mod models;
mod rewrite;
mod settings;

use dictation::{DictationDone, DictationHub};
use history::{History, HistoryItem};
use models::PackStatus;
use parking_lot::Mutex;
use settings::Settings;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WindowEvent};
use tauri_plugin_autostart::MacosLauncher;
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

struct ActiveShortcut(Mutex<Option<Shortcut>>);

pub fn run() {
    env_logger::init();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--hidden"]),
        ))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if let Some(active) = app.try_state::<ActiveShortcut>() {
                        if active.0.lock().as_ref() != Some(shortcut) {
                            return;
                        }
                    } else {
                        return;
                    }
                    match event.state() {
                        ShortcutState::Pressed => dictation::toggle_or_hold_press(app),
                        ShortcutState::Released => dictation::hold_release(app),
                    }
                })
                .build(),
        )
        .setup(|app| {
            let dir = app_data_dir(app.handle());
            std::fs::create_dir_all(&dir)?;
            let loaded = settings::load(&dir);
            // Register every IPC-managed type before either webview can load its JS.
            // Auto-created Tauri windows can issue get_settings before setup completes.
            app.manage(dir.clone());
            app.manage(Arc::new(Mutex::new(loaded.clone())));
            app.manage(History::open(&dir)?);
            app.manage(Arc::new(DictationHub::new(dir.clone())));
            app.manage(ActiveShortcut(Mutex::new(None)));

            let active = match register_hotkey(app.handle(), &loaded.hotkey) {
                Ok(shortcut) => Some(shortcut),
                Err(err) => {
                    log::warn!("Hotkey unavailable: {err}");
                    None
                }
            };
            *app.state::<ActiveShortcut>().0.lock() = active;
            apply_autostart(app.handle(), loaded.launch_at_login);
            seed_dev_models(&dir);

            // Create the overlay first, then the main workspace, using the original
            // config (geometry, URL, transparency and capabilities stay intact).
            let config = &app.config().app.windows;
            let overlay_config = config.iter().find(|w| w.label == "overlay")
                .ok_or_else(|| anyhow::anyhow!("Missing overlay window configuration"))?;
            tauri::WebviewWindowBuilder::from_config(app.handle(), overlay_config)?.build()?;
            let mut main_config = config.iter().find(|w| w.label == "main")
                .ok_or_else(|| anyhow::anyhow!("Missing main window configuration"))?.clone();
            main_config.visible = false;
            let main = tauri::WebviewWindowBuilder::from_config(app.handle(), &main_config)?.build()?;
            let handle = app.handle().clone();
            main.on_window_event(move |event| {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    if let Some(w) = handle.get_webview_window("main") {
                        let _ = w.hide();
                    }
                }
            });
            build_tray(app.handle())?;
            if !std::env::args().any(|a| a == "--hidden") {
                main.show()?;
                let _ = main.set_focus();
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            startup_ready,
            hotkey_status,
            save_settings,
            list_microphones,
            list_packs,
            download_pack,
            delete_pack,
            pause_download,
            import_pack,
            history_list,
            history_delete,
            history_clear,
            start_dictation,
            stop_dictation,
            cancel_dictation,
            export_text,
            dictate_sample,
            dictate_path,
            complete_onboarding,
            platform_info,
            copy_text,
            probe_microphone,
            open_privacy_settings
        ])
        .run(tauri::generate_context!())
        .expect("error while running Veylopic Voice");
}

fn app_data_dir(app: &AppHandle) -> PathBuf {
    app.path().app_data_dir().unwrap_or_else(|_| {
        dirs::data_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("openflow")
    })
}

fn seed_dev_models(dir: &PathBuf) {
    // Optional local mirror used during development so first-run can work offline.
    let candidates = [
        PathBuf::from("/tmp/tinyasr/models"),
        PathBuf::from("models-cache"),
    ];
    for cache in candidates {
        if !cache.is_dir() {
            continue;
        }
        for id in ["vad", "lid", "para", "en-es-it-pt", "hi-mr-ur"] {
            if let Some(pack) = catalog::find_pack(id) {
                if models::is_ready(dir, pack) {
                    continue;
                }
                let gz = cache.join(pack.file);
                if gz.is_file() {
                    if let Err(err) = models::import_local_gz(dir, pack, &gz) {
                        log::warn!("seed {id}: {err}");
                    }
                }
            }
        }
    }
}

fn register_hotkey(app: &AppHandle, hotkey: &str) -> anyhow::Result<Shortcut> {
    let shortcut: Shortcut = hotkey
        .parse()
        .map_err(|e| anyhow::anyhow!("Invalid hotkey: {e}"))?;
    app.global_shortcut().register(shortcut.clone())?;
    Ok(shortcut)
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "Open Veylopic Voice", true, None::<&str>)?;
    let dictate = MenuItem::with_id(app, "dictate", "Start dictation", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &dictate, &quit])?;
    let mut tray = TrayIconBuilder::new().menu(&menu).tooltip("Veylopic Voice");
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    let _tray = tray
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => {
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.show();
                    let _ = w.set_focus();
                }
            }
            "dictate" => {
                let app = app.clone();
                std::thread::spawn(move || {
                    let recording = app
                        .state::<Arc<DictationHub>>()
                        .recording
                        .load(std::sync::atomic::Ordering::SeqCst);
                    if recording {
                        let _ = dictation::stop_recording(&app, true);
                    } else if let Err(err) = dictation::start_recording(&app) {
                        let _ = app.emit("dictation-error", err.to_string());
                    }
                });
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.show();
                    let _ = w.set_focus();
                }
            }
        })
        .build(app)?;
    Ok(())
}

// Normal boot acknowledges the completed front-end handshake. In an explicit
// test launch only, write an app-data marker so CI must prove real WebView IPC,
// not merely that a background process survived. No audio or text is collected.
#[tauri::command]
fn startup_ready(window: tauri::WebviewWindow, dir: tauri::State<PathBuf>) -> Result<(), String> {
    if window.label() != "main" {
        return Err("Startup acknowledgement is restricted to the main workspace".into());
    }
    let app = window.app_handle();
    if app.try_state::<Arc<Mutex<Settings>>>().is_none()
        || app.try_state::<History>().is_none()
        || app.try_state::<Arc<DictationHub>>().is_none()
        || app.try_state::<ActiveShortcut>().is_none()
        || app.get_webview_window("overlay").is_none()
    {
        return Err("Desktop state is not initialized".into());
    }
    if std::env::args().any(|a| a == "--startup-check") {
        let marker = serde_json::json!({
            "pid": std::process::id(),
            "version": env!("CARGO_PKG_VERSION"),
            "frontendReady": true
        });
        let tmp = dir.join("startup-check.tmp");
        std::fs::write(&tmp, marker.to_string()).map_err(|e| e.to_string())?;
        std::fs::rename(tmp, dir.join("startup-check.json")).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
fn get_settings(state: tauri::State<Arc<Mutex<Settings>>>) -> serde_json::Value {
    let mut settings = state.lock().clone();
    let key_set = !settings.ai_key.is_empty();
    settings.ai_key.clear();
    let mut value = serde_json::to_value(settings).unwrap_or_default();
    value["ai_key_set"] = serde_json::Value::Bool(key_set);
    value
}

#[tauri::command]
fn hotkey_status(active: tauri::State<ActiveShortcut>) -> bool {
    active.0.lock().is_some()
}

#[tauri::command]
fn save_settings(
    app: AppHandle,
    dir: tauri::State<PathBuf>,
    state: tauri::State<Arc<Mutex<Settings>>>,
    active: tauri::State<ActiveShortcut>,
    mut settings: Settings,
) -> Result<(), String> {
    let mut old_settings = state.lock();
    if !matches!(settings.insert_mode.as_str(), "review" | "type" | "paste") {
        return Err("Invalid insertion mode".into());
    }
    if settings.ai_rewrite {
        if settings.ai_key.trim().is_empty() {
            if settings.ai_endpoint != old_settings.ai_endpoint {
                return Err("Enter a key for the new endpoint".into());
            }
            settings.ai_key = old_settings.ai_key.clone();
        }
        if settings.ai_key.trim().is_empty() {
            return Err("Enter an API key or disable AI rewrite".into());
        }
        let url = reqwest::Url::parse(settings.ai_endpoint.trim())
            .map_err(|_| "Invalid endpoint URL".to_string())?;
        let loopback = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
        if (url.scheme() != "https" && !(loopback && url.scheme() == "http"))
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
        {
            return Err("Use a plain HTTPS base URL, or loopback HTTP".into());
        }
    } else {
        settings.ai_key.clear();
    }
    let requested: Shortcut = settings
        .hotkey
        .parse()
        .map_err(|_| "Invalid hotkey. Use e.g. Control+Space or Alt+Space".to_string())?;
    let mut current = active.0.lock();
    let changed = current.as_ref() != Some(&requested);
    // Never remove the current working shortcut until the new one has registered and settings are saved.
    if changed {
        app.global_shortcut()
            .register(requested.clone())
            .map_err(|e| format!("Hotkey unavailable: {e}"))?;
    }
    if let Err(err) = settings::save(&dir, &settings) {
        if changed {
            let _ = app.global_shortcut().unregister(requested);
        }
        return Err(err.to_string());
    }
    if changed {
        if let Some(old) = current.take() {
            let _ = app.global_shortcut().unregister(old);
        }
        *current = Some(requested);
    }
    drop(current);
    apply_autostart(&app, settings.launch_at_login);
    *old_settings = settings;
    let _ = app.emit("settings-changed", ());
    Ok(())
}

fn apply_autostart(app: &AppHandle, enabled: bool) {
    let manager = app.autolaunch();
    let result = if enabled {
        manager.enable()
    } else {
        manager.disable()
    };
    if let Err(err) = result {
        log::warn!("launch at login: {err}");
    }
}

#[tauri::command]
fn list_microphones() -> Vec<String> {
    audio::Capture::list_inputs()
}

#[tauri::command]
fn list_packs(dir: tauri::State<PathBuf>) -> Vec<PackStatus> {
    models::status_list(&dir)
}

#[tauri::command]
async fn download_pack(
    app: AppHandle,
    dir: tauri::State<'_, PathBuf>,
    id: String,
) -> Result<(), String> {
    let dir = dir.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        models::download_pack(&app, &dir, &id).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn pause_download(id: String) {
    models::pause_pack(&id);
}

#[tauri::command]
async fn import_pack(
    app: AppHandle,
    dir: tauri::State<'_, PathBuf>,
    id: String,
    path: String,
) -> Result<(), String> {
    let dir = dir.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let hub = app.state::<Arc<DictationHub>>();
        let _transition = hub.transition.lock();
        if hub.busy.load(std::sync::atomic::Ordering::SeqCst) {
            return Err("Finish dictation before importing a pack".into());
        }
        let pack = catalog::find_pack(&id).ok_or_else(|| "Unknown pack".to_string())?;
        models::import_local_gz(&dir, pack, std::path::Path::new(&path))
            .map_err(|e| e.to_string())?;
        *hub.engine.lock() = asr::Engine::new(dir);
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
fn delete_pack(app: AppHandle, dir: tauri::State<PathBuf>, id: String) -> Result<(), String> {
    let hub = app.state::<Arc<DictationHub>>();
    let _transition = hub.transition.lock();
    if hub.busy.load(std::sync::atomic::Ordering::SeqCst) {
        return Err("Finish dictation before removing a pack".into());
    }
    models::delete_pack(&dir, &id).map_err(|e| e.to_string())?;
    *hub.engine.lock() = asr::Engine::new(dir.inner().clone());
    Ok(())
}

#[tauri::command]
fn history_list(history: tauri::State<History>, query: String) -> Result<Vec<HistoryItem>, String> {
    history.list(&query, 200).map_err(|e| e.to_string())
}

#[tauri::command]
fn history_delete(history: tauri::State<History>, id: String) -> Result<(), String> {
    history.delete(&id).map_err(|e| e.to_string())
}

#[tauri::command]
fn history_clear(history: tauri::State<History>) -> Result<(), String> {
    history.clear().map_err(|e| e.to_string())
}

#[tauri::command]
async fn start_dictation(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        dictation::start_recording(&app).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn stop_dictation(
    app: AppHandle,
    insert: Option<bool>,
) -> Result<Option<DictationDone>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        dictation::stop_recording(&app, insert.unwrap_or(false)).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn cancel_dictation(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        dictation::cancel_recording(&app).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
fn export_text(path: String, text: String) -> Result<(), String> {
    use std::io::Write;
    let path = std::path::Path::new(&path);
    if path
        .extension()
        .and_then(|x| x.to_str())
        .map(|s| s.eq_ignore_ascii_case("txt"))
        != Some(true)
    {
        return Err("Choose a .txt file path".into());
    }
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    file.write_all(text.as_bytes()).map_err(|e| e.to_string())
}

#[tauri::command]
async fn dictate_sample(app: AppHandle, name: String) -> Result<DictationDone, String> {
    tauri::async_runtime::spawn_blocking(move || dictate_named_sample(&app, &name))
        .await
        .map_err(|e| e.to_string())?
}

fn dictate_named_sample(app: &AppHandle, name: &str) -> Result<DictationDone, String> {
    let file = match name {
        "hindi" => "hindi.wav",
        "hinglish" => "hinglish.wav",
        _ => "english.wav",
    };
    let path = app
        .path()
        .resolve(
            format!("resources/samples/{file}"),
            tauri::path::BaseDirectory::Resource,
        )
        .or_else(|_| {
            Ok::<_, tauri::Error>(
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../resources/samples")
                    .join(file),
            )
        })
        .map_err(|e| e.to_string())?;
    let path = if path.is_file() {
        path
    } else {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../resources/samples")
            .join(file)
    };
    let language = if name == "hindi" || name == "hinglish" {
        "hi"
    } else {
        "en"
    };
    dictation::dictate_file(app, path.to_str().unwrap_or(""), Some(language), true)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn dictate_path(app: AppHandle, path: String) -> Result<DictationDone, String> {
    tauri::async_runtime::spawn_blocking(move || {
        dictation::dictate_file(&app, &path, None, false).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn complete_onboarding(
    dir: tauri::State<PathBuf>,
    state: tauri::State<Arc<Mutex<Settings>>>,
) -> Result<(), String> {
    let mut s = state.lock();
    if !models::is_ready(&dir, catalog::find_pack("vad").unwrap())
        || models::installed_languages(&dir).is_empty()
    {
        return Err("Install voice detection and a language pack first".into());
    }
    s.onboarding_done = true;
    settings::save(&dir, &s).map_err(|e| e.to_string())
}

#[tauri::command]
fn platform_info() -> serde_json::Value {
    serde_json::json!({
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "tinyasr_rev": catalog::TINYASR_REV,
        "tinyasr_models_rev": catalog::HF_REV,
    })
}

#[tauri::command]
fn copy_text(text: String) -> Result<(), String> {
    insert::copy_text(&text).map_err(|e| e.to_string())
}

#[tauri::command]
fn probe_microphone(microphone: Option<String>) -> Result<String, String> {
    let names = audio::Capture::list_inputs();
    if names.is_empty() {
        return Err("No microphone found. Connect a mic and try again.".into());
    }
    let capture = audio::Capture::start(microphone.as_deref(), |_chunk, _rms| {})
        .map_err(|e| e.to_string())?;
    std::thread::sleep(std::time::Duration::from_millis(280));
    capture.stop();
    let chosen = microphone
        .filter(|name| names.iter().any(|n| n == name))
        .or_else(|| names.first().cloned())
        .unwrap_or_else(|| "default input".into());
    Ok(format!("Microphone ready: {chosen}"))
}

#[tauri::command]
fn open_privacy_settings(kind: String) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let url = match kind.as_str() {
            "accessibility" => {
                "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"
            }
            _ => "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone",
        };
        std::process::Command::new("open")
            .arg(url)
            .spawn()
            .map_err(|e| e.to_string())?;
        return Ok(());
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = kind;
        Ok(())
    }
}
