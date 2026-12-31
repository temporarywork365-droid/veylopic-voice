use arboard::Clipboard;
use enigo::{Direction, Enigo, Key, Keyboard, Settings};
use once_cell::sync::Lazy;
use parking_lot::Mutex;
use std::thread;
use std::time::Duration;

/// Linux clipboard contents disappear when the `Clipboard` handle is dropped
/// unless a clipboard manager takes ownership. Keep one handle for the process.
static CLIPBOARD: Lazy<Mutex<Option<Clipboard>>> = Lazy::new(|| Mutex::new(None));

fn with_clipboard<T>(f: impl FnOnce(&mut Clipboard) -> anyhow::Result<T>) -> anyhow::Result<T> {
    let mut slot = CLIPBOARD.lock();
    if slot.is_none() {
        *slot = Some(Clipboard::new()?);
    }
    f(slot.as_mut().expect("clipboard"))
}

pub fn copy_text(text: &str) -> anyhow::Result<()> {
    with_clipboard(|clipboard| {
        clipboard.set_text(text.to_string())?;
        Ok(())
    })
}

pub fn insert_text(text: &str, mode: &str) -> anyhow::Result<()> {
    if text.trim().is_empty() {
        return Ok(());
    }
    if mode == "type" {
        return type_text(text);
    }
    match paste_with_restore(text) {
        Ok(()) => Ok(()),
        Err(err) => {
            log::warn!("paste failed ({err}); falling back to typing");
            type_text(text)
        }
    }
}

fn paste_with_restore(text: &str) -> anyhow::Result<()> {
    let previous = with_clipboard(|clipboard| Ok(clipboard.get_text().ok()))?;
    with_clipboard(|clipboard| {
        clipboard.set_text(text.to_string())?;
        Ok(())
    })?;
    thread::sleep(Duration::from_millis(60));
    send_paste()?;
    thread::sleep(Duration::from_millis(220));
    if let Some(prev) = previous {
        with_clipboard(|clipboard| {
            clipboard.set_text(prev)?;
            Ok(())
        })?;
    }
    Ok(())
}

fn send_paste() -> anyhow::Result<()> {
    let mut enigo = Enigo::new(&Settings::default()).map_err(|e| anyhow::anyhow!("{e}"))?;
    // The push-to-talk hotkey may still be logically down when paste runs.
    let _ = enigo.key(Key::Control, Direction::Release);
    let _ = enigo.key(Key::Shift, Direction::Release);
    let _ = enigo.key(Key::Alt, Direction::Release);
    let _ = enigo.key(Key::Meta, Direction::Release);
    thread::sleep(Duration::from_millis(30));
    #[cfg(target_os = "macos")]
    let modifier = Key::Meta;
    #[cfg(not(target_os = "macos"))]
    let modifier = Key::Control;
    enigo.key(modifier, Direction::Press).map_err(|e| anyhow::anyhow!("{e}"))?;
    enigo.key(Key::Unicode('v'), Direction::Click).map_err(|e| anyhow::anyhow!("{e}"))?;
    enigo.key(modifier, Direction::Release).map_err(|e| anyhow::anyhow!("{e}"))?;
    Ok(())
}

fn type_text(text: &str) -> anyhow::Result<()> {
    let mut enigo = Enigo::new(&Settings::default()).map_err(|e| anyhow::anyhow!("{e}"))?;
    enigo.text(text).map_err(|e| anyhow::anyhow!("{e}"))?;
    Ok(())
}
