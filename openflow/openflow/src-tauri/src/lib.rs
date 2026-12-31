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

use dictation::{DictationHub, DictationDone};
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

pub fn run() {
    env_logger::init();
    tauri::Builder::default()
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, Some(vec!["--hidden"])))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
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
            app.manage(dir.clone());
            app.manage(Arc::new(Mutex::new(loaded.clone())));
            app.manage(History::open(&dir)?);
            app.manage(Arc::new(DictationHub::new(dir.clone())));

            register_hotkey(app.handle(), &loaded.hotkey)?;
            apply_autostart(app.handle(), loaded.launch_at_login);
            build_tray(app.handle())?;

            if let Some(main) = app.get_webview_window("main") {
                let handle = app.handle().clone();
                main.on_window_event(move |event| {
                    if let WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        if let Some(w) = handle.get_webview_window("main") {
                            let _ = w.hide();
                        }
                    }
                });
            }

            // First launch: seed English + Hindi packs from a local cache if present (dev / offline).
            seed_dev_models(&dir);

            if std::env::args().any(|a| a == "--hidden") {
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.hide();
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            save_settings,
            list_microphones,
            list_packs,
            download_pack,
            delete_pack,
            history_list,
            history_delete,
            history_clear,
            start_dictation,
            stop_dictation,
            dictate_sample,
            dictate_path,
            complete_onboarding,
            platform_info,
            copy_text,
            probe_microphone,
            open_privacy_settings
        ])
        .run(tauri::generate_context!())
        .expect("error while running OpenFlow");
}

fn app_data_dir(app: &AppHandle) -> PathBuf {
    app.path()
        .app_data_dir()
        .unwrap_or_else(|_| dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("openflow"))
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

fn register_hotkey(app: &AppHandle, hotkey: &str) -> anyhow::Result<()> {
    let _ = app.global_shortcut().unregister_all();
    let shortcut: Shortcut = hotkey.parse().map_err(|e| anyhow::anyhow!("invalid hotkey {hotkey}: {e}"))?;
    app.global_shortcut().register(shortcut)?;
    Ok(())
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "Open OpenFlow", true, None::<&str>)?;
    let dictate = MenuItem::with_id(app, "dictate", "Start dictation", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &dictate, &quit])?;
    let mut tray = TrayIconBuilder::new()
        .menu(&menu)
        .tooltip("OpenFlow");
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
            "dictate" => dictation::toggle_or_hold_press(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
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

#[tauri::command]
fn get_settings(state: tauri::State<Arc<Mutex<Settings>>>) -> Settings {
    state.lock().clone()
}

#[tauri::command]
fn save_settings(
    app: AppHandle,
    dir: tauri::State<PathBuf>,
    state: tauri::State<Arc<Mutex<Settings>>>,
    settings: Settings,
) -> Result<(), String> {
    settings::save(&dir, &settings).map_err(|e| e.to_string())?;
    register_hotkey(&app, &settings.hotkey).map_err(|e| e.to_string())?;
    apply_autostart(&app, settings.launch_at_login);
    *state.lock() = settings;
    let _ = app.emit("settings-changed", ());
    Ok(())
}

fn apply_autostart(app: &AppHandle, enabled: bool) {
    let manager = app.autolaunch();
    let result = if enabled { manager.enable() } else { manager.disable() };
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
async fn download_pack(app: AppHandle, dir: tauri::State<'_, PathBuf>, id: String) -> Result<(), String> {
    let dir = dir.inner().clone();
    tauri::async_runtime::spawn_blocking(move || models::download_pack(&app, &dir, &id).map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn delete_pack(dir: tauri::State<PathBuf>, id: String) -> Result<(), String> {
    models::delete_pack(&dir, &id).map_err(|e| e.to_string())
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
    tauri::async_runtime::spawn_blocking(move || dictation::start_recording(&app).map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn stop_dictation(app: AppHandle) -> Result<Option<DictationDone>, String> {
    tauri::async_runtime::spawn_blocking(move || dictation::stop_recording(&app, true).map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())?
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
        .resolve(format!("resources/samples/{file}"), tauri::path::BaseDirectory::Resource)
        .or_else(|_| {
            Ok::<_, tauri::Error>(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../resources/samples").join(file))
        })
        .map_err(|e| e.to_string())?;
    let path = if path.is_file() {
        path
    } else {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../resources/samples").join(file)
    };
    dictation::dictate_file(app, path.to_str().unwrap_or(""), true).map_err(|e| e.to_string())
}

#[tauri::command]
async fn dictate_path(app: AppHandle, path: String, insert: bool) -> Result<DictationDone, String> {
    tauri::async_runtime::spawn_blocking(move || dictation::dictate_file(&app, &path, insert).map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn complete_onboarding(
    dir: tauri::State<PathBuf>,
    state: tauri::State<Arc<Mutex<Settings>>>,
) -> Result<(), String> {
    let mut s = state.lock();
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
