use crate::cleanup::Replacement;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub hotkey: String,
    pub mode: DictationMode,
    pub microphone: Option<String>,
    pub language: String,
    pub fallback_language: String,
    pub theme: String,
    pub remove_fillers: bool,
    pub spoken_corrections: bool,
    pub format_rules: bool,
    pub ai_rewrite: bool,
    pub ai_endpoint: String,
    pub ai_model: String,
    pub ai_key: String,
    pub ai_tone: String,
    pub launch_at_login: bool,
    pub onboarding_done: bool,
    pub insert_mode: String,
    pub history_enabled: bool,
    pub dictionary: Vec<String>,
    pub replacements: Vec<Replacement>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum DictationMode {
    Hold,
    Toggle,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            hotkey: "Control+Space".into(),
            mode: DictationMode::Hold,
            microphone: None,
            language: "auto".into(),
            fallback_language: "en".into(),
            theme: "system".into(),
            remove_fillers: true,
            spoken_corrections: true,
            format_rules: true,
            ai_rewrite: false,
            ai_endpoint: "https://api.openai.com/v1".into(),
            ai_model: "gpt-4o-mini".into(),
            ai_key: String::new(),
            ai_tone: "casual".into(),
            launch_at_login: false,
            onboarding_done: false,
            insert_mode: "review".into(),
            history_enabled: true,
            dictionary: Vec::new(),
            replacements: Vec::new(),
        }
    }
}

pub fn settings_path(dir: &Path) -> PathBuf {
    dir.join("settings.json")
}

pub fn load(dir: &Path) -> Settings {
    let path = settings_path(dir);
    let mut settings: Settings = fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    // Existing v0.1 keys were plaintext. Never retain one on disk in v0.2.
    if !settings.ai_key.is_empty() || settings.ai_rewrite || settings.insert_mode != "review" {
        settings.insert_mode = "review".into();
        settings.ai_key.clear();
        settings.ai_rewrite = false;
        if let Err(err) = save(dir, &settings) {
            log::warn!("Could not sanitize legacy settings: {err}");
        }
    }
    settings
}

pub fn save(dir: &Path, settings: &Settings) -> anyhow::Result<()> {
    fs::create_dir_all(dir)?;
    let path = settings_path(dir);
    let tmp = path.with_extension("json.tmp");
    let mut persisted = settings.clone();
    persisted.ai_key.clear();
    persisted.insert_mode = "review".into(); // explicit opt-in required each session
    persisted.ai_rewrite = false; // each session requires renewed opt-in
    fs::write(&tmp, serde_json::to_string_pretty(&persisted)?)?;
    fs::rename(tmp, path)?;
    Ok(())
}
