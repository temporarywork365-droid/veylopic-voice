use crate::asr::{self, Engine};
use crate::audio::Capture;
use crate::cleanup::{self, CleanupOptions};
use crate::history::{History, HistoryItem};
use crate::insert;
use crate::models;
use crate::rewrite;
use crate::settings::{DictationMode, Settings};
use chrono::Utc;
use parking_lot::Mutex;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Instant;
use tauri::{AppHandle, Emitter, Manager};
use uuid::Uuid;

#[derive(Clone, Serialize)]
pub struct OverlayState {
    pub visible: bool,
    pub recording: bool,
    pub level: f32,
    pub preview: String,
    pub status: String,
}

#[derive(Clone, Serialize)]
pub struct DictationDone {
    pub text: String,
    pub language: String,
    pub duration_ms: u64,
    pub latency_ms: u64,
}

pub struct DictationHub {
    pub recording: AtomicBool,
    pub capture: Mutex<Option<Capture>>,
    pub pcm: Mutex<Vec<f32>>,
    pub started: Mutex<Option<Instant>>,
    pub preview: Mutex<Option<JoinHandle<()>>>,
    pub engine: Mutex<Engine>,
}

impl DictationHub {
    pub fn new(app_dir: PathBuf) -> Self {
        Self {
            recording: AtomicBool::new(false),
            capture: Mutex::new(None),
            pcm: Mutex::new(Vec::new()),
            started: Mutex::new(None),
            preview: Mutex::new(None),
            engine: Mutex::new(Engine::new(app_dir)),
        }
    }
}

pub fn start_recording(app: &AppHandle) -> anyhow::Result<()> {
    let hub = app.state::<Arc<DictationHub>>();
    if hub.recording.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    hub.pcm.lock().clear();
    *hub.started.lock() = Some(Instant::now());
    let settings = app.state::<Arc<Mutex<Settings>>>().lock().clone();
    show_overlay(app, true, true, 0.0, "", "Listening");

    let app_handle = app.clone();
    let hub_pcm = app.state::<Arc<DictationHub>>().inner().clone();
    let capture = match Capture::start(settings.microphone.as_deref(), move |chunk, rms| {
        hub_pcm.pcm.lock().extend_from_slice(&chunk);
        let preview_level = (rms * 8.0).clamp(0.0, 1.0);
        let _ = app_handle.emit("overlay-level", preview_level);
        let _ = chunk;
    }) {
        Ok(capture) => capture,
        Err(err) => {
            hub.recording.store(false, Ordering::SeqCst);
            show_overlay(app, false, false, 0.0, "", "");
            return Err(err);
        }
    };
    *hub.capture.lock() = Some(capture);

    let app2 = app.clone();
    let join = std::thread::spawn(move || live_preview_loop(app2));
    *hub.preview.lock() = Some(join);
    Ok(())
}

fn live_preview_loop(app: AppHandle) {
    let hub = app.state::<Arc<DictationHub>>().inner().clone();
    let settings = app.state::<Arc<Mutex<Settings>>>().lock().clone();
    let mut lang = settings.fallback_language.clone();
    if settings.language != "auto" {
        lang = settings.language.clone();
    }
    let dictionary = settings.dictionary.clone();
    let mut engine = hub.engine.lock();
    let chosen = match engine.load_language(&lang) {
        Ok(code) => code,
        Err(_) => return,
    };
    let Some(models) = engine.models() else { return };
    let mut consumed = 0usize;
    let mut committed = Vec::new();
    let mut preview = String::new();
    let mut session = match asr::start_session(models, &chosen, &dictionary) {
        Ok(s) => s,
        Err(_) => return,
    };

    while hub.recording.load(Ordering::SeqCst) {
        std::thread::sleep(std::time::Duration::from_millis(80));
        let pcm = hub.pcm.lock().clone();
        if pcm.len() > consumed {
            let chunk = pcm[consumed..].to_vec();
            consumed = pcm.len();
            asr::apply_events(&mut committed, &mut preview, session.push(&chunk));
            let _ = app.emit(
                "overlay",
                OverlayState {
                    visible: true,
                    recording: true,
                    level: 0.0,
                    preview: preview.clone(),
                    status: "Listening".into(),
                },
            );
        }
    }
}

pub fn stop_recording(app: &AppHandle, insert: bool) -> anyhow::Result<Option<DictationDone>> {
    let hub = app.state::<Arc<DictationHub>>();
    if !hub.recording.swap(false, Ordering::SeqCst) {
        return Ok(None);
    }
    if let Some(cap) = hub.capture.lock().take() {
        cap.stop();
    }
    if let Some(join) = hub.preview.lock().take() {
        let _ = join.join();
    }
    let pcm = hub.pcm.lock().clone();
    let started = hub.started.lock().unwrap_or_else(Instant::now);
    finish_pcm(app, &pcm, started, insert)
}

pub fn dictate_pcm(app: &AppHandle, pcm: &[f32], insert: bool) -> anyhow::Result<DictationDone> {
    show_overlay(app, true, true, 0.5, "", "Transcribing");
    let started = Instant::now();
    finish_pcm(app, pcm, started, insert)?.ok_or_else(|| anyhow::anyhow!("empty dictation"))
}

pub fn dictate_file(app: &AppHandle, path: &str, insert_text: bool) -> anyhow::Result<DictationDone> {
    let pcm = asr::read_wav_16k(PathBuf::from(path).as_path())?;
    dictate_pcm(app, &pcm, insert_text)
}

fn finish_pcm(
    app: &AppHandle,
    pcm: &[f32],
    started: Instant,
    do_insert: bool,
) -> anyhow::Result<Option<DictationDone>> {
    let t_release = Instant::now();
    show_overlay(app, true, false, 0.15, "", "Transcribing");
    if pcm.len() < 1600 {
        show_overlay(app, false, false, 0.0, "", "");
        return Ok(None);
    }
    let settings = app.state::<Arc<Mutex<Settings>>>().lock().clone();
    let app_dir = app.state::<PathBuf>().inner().clone();
    let hub = app.state::<Arc<DictationHub>>();
    let mut engine = hub.engine.lock();
    engine.ensure_shared()?;

    let mut lang = if settings.language == "auto" {
        let candidates = models::installed_languages(&app_dir);
        engine
            .detect_language(pcm, &candidates)
            .map(|(l, _)| l)
            .unwrap_or_else(|| settings.fallback_language.clone())
    } else {
        settings.language.clone()
    };
    if lang == "auto" {
        lang = settings.fallback_language.clone();
    }

    let chosen = engine.load_language(&lang)?;
    let dictionary = settings.dictionary.clone();
    let raw = {
        let models = engine.models().unwrap();
        let t_pass = Instant::now();
        // Live preview already used the streaming session. The text that lands
        // at the cursor comes from TinyASR's accurate full-context second pass.
        let second = asr::transcribe_full(models, &chosen, pcm, &dictionary);
        log::info!("second_pass_ms={}", t_pass.elapsed().as_millis());
        match second {
            Ok(text) if !text.trim().is_empty() => text,
            Ok(_) | Err(_) => {
                if let Err(err) = &second {
                    log::warn!("second pass failed, using streaming transcript: {err}");
                }
                let mut session = asr::start_session(models, &chosen, &dictionary)?;
                let mut committed = Vec::new();
                let mut preview = String::new();
                for chunk in pcm.chunks(1600) {
                    asr::apply_events(&mut committed, &mut preview, session.push(chunk));
                }
                asr::apply_events(&mut committed, &mut preview, session.finish());
                asr::words_to_text(&committed)
            }
        }
    };
    drop(engine);

    let opts = CleanupOptions {
        remove_fillers: settings.remove_fillers,
        spoken_corrections: settings.spoken_corrections,
        format_rules: settings.format_rules,
        replacements: settings.replacements.clone(),
    };
    let mut text = cleanup::clean(&raw, &opts);
    text = rewrite::maybe_rewrite(&text, &settings);

    if do_insert && !text.is_empty() {
        // The overlay must not keep keyboard focus, or paste lands in the pill
        // instead of the app the user was typing in.
        show_overlay(app, false, false, 0.0, "", "");
        std::thread::sleep(std::time::Duration::from_millis(80));
        if let Err(err) = insert::insert_text(&text, &settings.insert_mode) {
            log::error!("insert failed: {err}");
            let _ = app.emit("dictation-error", format!("Could not insert text: {err}"));
        }
    }

    let duration_ms = started.elapsed().as_millis() as u64;
    let latency_ms = t_release.elapsed().as_millis() as u64;
    if !text.is_empty() {
        let item = HistoryItem {
            id: Uuid::new_v4().to_string(),
            created_at: Utc::now().to_rfc3339(),
            text: text.clone(),
            raw_text: raw,
            language: chosen.clone(),
            duration_ms: duration_ms as i64,
        };
        let _ = app.state::<History>().insert(&item);
        let _ = app.emit("history-changed", ());
    }

    log::info!("dictation latency_ms={latency_ms} duration_ms={duration_ms} chars={}", text.chars().count());
    let done = DictationDone {
        text: text.clone(),
        language: chosen,
        duration_ms,
        latency_ms,
    };
    let _ = app.emit("dictation-done", done.clone());
    show_overlay(app, true, false, 0.0, &text, "Inserted");
    let app2 = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(1400));
        show_overlay(&app2, false, false, 0.0, "", "");
    });
    Ok(Some(done))
}

pub fn show_overlay(app: &AppHandle, visible: bool, recording: bool, level: f32, preview: &str, status: &str) {
    if let Some(win) = app.get_webview_window("overlay") {
        if visible {
            position_overlay(&win);
            let _ = win.set_focusable(false);
            let _ = win.set_always_on_top(true);
            let _ = win.show();
        } else {
            let _ = win.hide();
        }
    }
    let _ = app.emit(
        "overlay",
        OverlayState {
            visible,
            recording,
            level,
            preview: preview.to_string(),
            status: status.to_string(),
        },
    );
}

fn position_overlay(win: &tauri::WebviewWindow) {
    let _ = win.set_size(tauri::LogicalSize::new(460.0, 108.0));
    if let Ok(Some(monitor)) = win.primary_monitor() {
        let size = monitor.size();
        let scale = monitor.scale_factor();
        let w = 460.0;
        let h = 108.0;
        let screen_w = size.width as f64 / scale;
        let screen_h = size.height as f64 / scale;
        let x = ((screen_w - w) / 2.0).max(12.0);
        let y = (screen_h - h - 56.0).max(12.0);
        let _ = win.set_position(tauri::LogicalPosition::new(x, y));
    }
}

pub fn toggle_or_hold_press(app: &AppHandle) {
    let mode = app.state::<Arc<Mutex<Settings>>>().lock().mode;
    let recording = app.state::<Arc<DictationHub>>().recording.load(Ordering::SeqCst);
    match mode {
        DictationMode::Hold => {
            if !recording {
                if let Err(err) = start_recording(app) {
                    let _ = app.emit("dictation-error", err.to_string());
                }
            }
        }
        DictationMode::Toggle => {
            if recording {
                let app = app.clone();
                std::thread::spawn(move || {
                    let _ = stop_recording(&app, true);
                });
            } else if let Err(err) = start_recording(app) {
                let _ = app.emit("dictation-error", err.to_string());
            }
        }
    }
}

pub fn hold_release(app: &AppHandle) {
    let mode = app.state::<Arc<Mutex<Settings>>>().lock().mode;
    if mode == DictationMode::Hold && app.state::<Arc<DictationHub>>().recording.load(Ordering::SeqCst) {
        let app = app.clone();
        std::thread::spawn(move || {
            let _ = stop_recording(&app, true);
        });
    }
}
