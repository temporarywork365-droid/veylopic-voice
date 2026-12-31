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
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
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
    pub status: String,
    pub raw_text: String,
}

pub struct DictationHub {
    pub recording: AtomicBool,
    pub busy: AtomicBool,
    pub generation: AtomicU64,
    pub transition: Mutex<()>,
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
            busy: AtomicBool::new(false),
            generation: AtomicU64::new(0),
            transition: Mutex::new(()),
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
    let _transition = hub.transition.lock();
    let settings = app.state::<Arc<Mutex<Settings>>>().lock().clone();
    let dir = app.state::<PathBuf>();
    let langs = models::installed_languages(&dir);
    if !models::is_ready(&dir, crate::catalog::find_pack("vad").unwrap())
        || langs.is_empty()
        || (settings.language == "auto"
            && !models::is_ready(&dir, crate::catalog::find_pack("lid").unwrap()))
        || (settings.language != "auto" && !langs.contains(&settings.language))
    {
        anyhow::bail!("Install voice detection and the selected language pack before recording");
    }
    if hub
        .busy
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        anyhow::bail!("Another dictation is active or processing");
    }
    hub.generation.fetch_add(1, Ordering::SeqCst);
    hub.recording.store(true, Ordering::SeqCst);
    hub.pcm.lock().clear();
    *hub.started.lock() = Some(Instant::now());
    show_overlay(app, true, true, 0.0, "", "Listening");

    let app_handle = app.clone();
    let hub_pcm = app.state::<Arc<DictationHub>>().inner().clone();
    let capture = match Capture::start(settings.microphone.as_deref(), move |chunk, rms| {
        let mut pcm = hub_pcm.pcm.lock();
        let remaining = (16_000usize * 600).saturating_sub(pcm.len());
        pcm.extend_from_slice(&chunk[..chunk.len().min(remaining)]);
        drop(pcm);
        let preview_level = (rms * 8.0).clamp(0.0, 1.0);
        let _ = app_handle.emit("overlay-level", preview_level);
        let _ = chunk;
    }) {
        Ok(capture) => capture,
        Err(err) => {
            hub.recording.store(false, Ordering::SeqCst);
            hub.busy.store(false, Ordering::SeqCst);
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
    if settings.language == "auto" {
        let dir = app.state::<PathBuf>();
        let langs = models::installed_languages(&dir);
        if !langs.contains(&lang) {
            if let Some(first) = langs.first() {
                lang = first.clone();
            }
        }
    }
    let dictionary = settings.dictionary.clone();
    let mut engine = hub.engine.lock();
    let chosen = match engine.load_language(&lang) {
        Ok(code) => code,
        Err(_) => return,
    };
    let Some(models) = engine.models() else {
        return;
    };
    let mut consumed = 0usize;
    let mut committed = Vec::new();
    let mut preview = String::new();
    let mut session = match asr::start_session(models, &chosen, &dictionary) {
        Ok(s) => s,
        Err(_) => return,
    };

    while hub.recording.load(Ordering::SeqCst) {
        std::thread::sleep(std::time::Duration::from_millis(80));
        let chunk = {
            let pcm = hub.pcm.lock();
            let chunk = pcm[consumed.min(pcm.len())..].to_vec();
            consumed = pcm.len();
            chunk
        };
        if !chunk.is_empty() {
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

fn stop_capture(hub: &DictationHub) {
    if let Some(cap) = hub.capture.lock().take() {
        cap.stop();
    }
    if let Some(join) = hub.preview.lock().take() {
        let _ = join.join();
    }
}

pub fn cancel_recording(app: &AppHandle) -> anyhow::Result<()> {
    let hub = app.state::<Arc<DictationHub>>();
    let _transition = hub.transition.lock();
    if !hub.recording.swap(false, Ordering::SeqCst) {
        anyhow::bail!("No active recording to cancel");
    }
    stop_capture(&hub);
    hub.pcm.lock().clear();
    hub.busy.store(false, Ordering::SeqCst);
    hub.generation.fetch_add(1, Ordering::SeqCst);
    show_overlay(app, false, false, 0.0, "", "Cancelled");
    let _ = app.emit("dictation-cancelled", ());
    Ok(())
}

pub fn stop_recording(app: &AppHandle, insert: bool) -> anyhow::Result<Option<DictationDone>> {
    let hub = app.state::<Arc<DictationHub>>();
    let transition = hub.transition.lock();
    if !hub.recording.swap(false, Ordering::SeqCst) {
        return Ok(None);
    }
    stop_capture(&hub);
    let pcm = std::mem::take(&mut *hub.pcm.lock());
    let started = hub.started.lock().take().unwrap_or_else(Instant::now);
    drop(transition);
    let result = finish_pcm(app, &pcm, started, insert, None, true, true);
    hub.busy.store(false, Ordering::SeqCst);
    if let Err(err) = &result {
        show_overlay(app, false, false, 0.0, "", "Error");
        let _ = app.emit("dictation-error", err.to_string());
    }
    result
}

pub fn dictate_file(
    app: &AppHandle,
    path: &str,
    language: Option<&str>,
    sample: bool,
) -> anyhow::Result<DictationDone> {
    let hub = app.state::<Arc<DictationHub>>();
    if hub
        .busy
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        anyhow::bail!("Another dictation is active or processing");
    }
    hub.generation.fetch_add(1, Ordering::SeqCst);
    let result = (|| {
        let pcm = asr::read_wav_16k(PathBuf::from(path).as_path())?;
        finish_pcm(app, &pcm, Instant::now(), false, language, false, !sample)?
            .ok_or_else(|| anyhow::anyhow!("No speech detected"))
    })();
    hub.busy.store(false, Ordering::SeqCst);
    if let Err(err) = &result {
        show_overlay(app, false, false, 0.0, "", "Error");
        let _ = app.emit("dictation-error", err.to_string());
    }
    result
}

fn finish_pcm(
    app: &AppHandle,
    pcm: &[f32],
    started: Instant,
    do_insert: bool,
    force_language: Option<&str>,
    allow_rewrite: bool,
    save_history: bool,
) -> anyhow::Result<Option<DictationDone>> {
    let t_release = Instant::now();
    show_overlay(app, true, false, 0.15, "", "Transcribing");
    if pcm.len() < 1600 {
        show_overlay(app, false, false, 0.0, "", "No speech");
        let _ = app.emit("dictation-cancelled", ());
        return Ok(None);
    }
    let settings = app.state::<Arc<Mutex<Settings>>>().lock().clone();
    let app_dir = app.state::<PathBuf>().inner().clone();
    let hub = app.state::<Arc<DictationHub>>();
    let mut engine = hub.engine.lock();
    engine.ensure_shared()?;

    let mut lang = if let Some(language) = force_language {
        language.to_string()
    } else if settings.language == "auto" {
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
    if force_language.is_none() && settings.language == "auto" {
        let installed = models::installed_languages(&app_dir);
        if !installed.contains(&lang) {
            if let Some(first) = installed.first() {
                lang = first.clone();
            }
        }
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
    if allow_rewrite {
        text = rewrite::maybe_rewrite(&text, &settings);
    }
    let mut status = if text.is_empty() {
        "No speech".to_string()
    } else {
        "Ready to review".to_string()
    };

    if do_insert && !text.is_empty() && matches!(settings.insert_mode.as_str(), "type" | "paste")
        && app.state::<Arc<Mutex<Settings>>>().lock().insert_mode == settings.insert_mode
    {
        // The overlay must not keep keyboard focus, or paste lands in the pill
        // instead of the app the user was typing in.
        show_overlay(app, false, false, 0.0, "", "");
        std::thread::sleep(std::time::Duration::from_millis(80));
        if let Err(err) = insert::insert_text(&text, &settings.insert_mode) {
            log::error!("insert failed: {err}");
            status = "Insertion failed; copy manually".into();
            let _ = app.emit("dictation-error", format!("Could not insert text: {err}"));
        } else {
            status = "Input sent".into();
        }
    }

    let _ = started;
    let duration_ms = (pcm.len() as u64 * 1000) / 16_000;
    let latency_ms = t_release.elapsed().as_millis() as u64;
    if save_history && settings.history_enabled && !text.is_empty() {
        let item = HistoryItem {
            id: Uuid::new_v4().to_string(),
            created_at: Utc::now().to_rfc3339(),
            text: text.clone(),
            raw_text: raw.clone(),
            language: chosen.clone(),
            duration_ms: duration_ms as i64,
        };
        let _ = app.state::<History>().insert(&item);
        let _ = app.emit("history-changed", ());
    }

    log::info!(
        "dictation latency_ms={latency_ms} duration_ms={duration_ms} chars={}",
        text.chars().count()
    );
    let done = DictationDone {
        text: text.clone(),
        language: chosen,
        duration_ms,
        latency_ms,
        status: status.clone(),
        raw_text: raw,
    };
    let _ = app.emit("dictation-done", done.clone());
    show_overlay(app, true, false, 0.0, &text, &status);
    let generation = hub.generation.load(Ordering::SeqCst);
    let app2 = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(1400));
        let hub = app2.state::<Arc<DictationHub>>();
        if hub.generation.load(Ordering::SeqCst) == generation && !hub.busy.load(Ordering::SeqCst) {
            show_overlay(&app2, false, false, 0.0, "", "");
        }
    });
    Ok(Some(done))
}

pub fn show_overlay(
    app: &AppHandle,
    visible: bool,
    recording: bool,
    level: f32,
    preview: &str,
    status: &str,
) {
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
    let recording = app
        .state::<Arc<DictationHub>>()
        .recording
        .load(Ordering::SeqCst);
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
    if mode == DictationMode::Hold
        && app
            .state::<Arc<DictationHub>>()
            .recording
            .load(Ordering::SeqCst)
    {
        let app = app.clone();
        std::thread::spawn(move || {
            let _ = stop_recording(&app, true);
        });
    }
}
