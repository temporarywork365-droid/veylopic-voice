use crate::catalog;
use crate::models;
use std::path::{Path, PathBuf};
use tinyasr::{Event, Models, Options, Session, Word};

pub struct Engine {
    app_dir: PathBuf,
    vad: Vec<u8>,
    para: Option<Vec<u8>>,
    lid: Option<tinyasr::lid::Model>,
    pack_id: Option<String>,
    models: Option<Models>,
}

impl Engine {
    pub fn new(app_dir: PathBuf) -> Self {
        Self {
            app_dir,
            vad: Vec::new(),
            para: None,
            lid: None,
            pack_id: None,
            models: None,
        }
    }

    pub fn ensure_shared(&mut self) -> anyhow::Result<()> {
        if self.vad.is_empty() {
            let vad_pack = catalog::find_pack("vad").unwrap();
            let path = models::unpacked_path(&self.app_dir, vad_pack);
            self.vad = std::fs::read(&path)
                .map_err(|_| anyhow::anyhow!("voice detection model is not installed"))?;
        }
        if self.para.is_none() {
            let para_pack = catalog::find_pack("para").unwrap();
            let path = models::unpacked_path(&self.app_dir, para_pack);
            if path.is_file() {
                self.para = Some(std::fs::read(path)?);
            }
        }
        if self.lid.is_none() {
            let lid_pack = catalog::find_pack("lid").unwrap();
            let path = models::unpacked_path(&self.app_dir, lid_pack);
            if path.is_file() {
                let bytes = std::fs::read(path)?;
                let mut lid = tinyasr::lid::Model::from_bytes(&bytes)
                    .map_err(|e| anyhow::anyhow!("language ID model: {e}"))?;
                let _ = lid.set_vad(&self.vad);
                lid.set_threads(2);
                self.lid = Some(lid);
            }
        }
        Ok(())
    }

    pub fn load_language(&mut self, lang: &str) -> anyhow::Result<String> {
        self.ensure_shared()?;
        let preferred = catalog::pack_for_language(lang)
            .ok_or_else(|| anyhow::anyhow!("no language pack for {lang}"))?;
        let pack = if models::is_ready(&self.app_dir, preferred) {
            preferred
        } else {
            let base = match lang {
                "nb" | "nn" => "no",
                other => other,
            };
            catalog::PACKS
                .iter()
                .find(|p| p.languages.contains(&base) && models::is_ready(&self.app_dir, p))
                .unwrap_or(preferred)
        };
        if !models::is_ready(&self.app_dir, pack) {
            anyhow::bail!("language pack {} is not installed", pack.label);
        }
        if self.pack_id.as_deref() != Some(pack.id) || self.models.is_none() {
            let asr_path = models::unpacked_path(&self.app_dir, pack);
            let vad_pack = catalog::find_pack("vad").unwrap();
            let vad_path = models::unpacked_path(&self.app_dir, vad_pack);
            let mut models = Models::load_file(&asr_path, &vad_path)
                .map_err(|e| anyhow::anyhow!("could not load speech model: {e}"))?;
            if let Some(para) = &self.para {
                let _ = models.set_para(Some(para));
            }
            let threads = std::thread::available_parallelism()
                .map(|n| n.get().min(4))
                .unwrap_or(2);
            models.set_threads(threads);
            self.models = Some(models);
            self.pack_id = Some(pack.id.to_string());
        }
        let models = self.models.as_ref().unwrap();
        let langs = models.langs();
        let requested = match lang {
            "nb" | "nn" => "no",
            other => other,
        };
        let chosen = langs
            .iter()
            .copied()
            .find(|c| c.eq_ignore_ascii_case(requested))
            .or_else(|| {
                let base = requested.split(['-', '_']).next().unwrap_or(requested);
                langs
                    .iter()
                    .copied()
                    .find(|c| c.split(['-', '_']).next() == Some(base) || *c == base)
            })
            .unwrap_or(langs[0]);
        Ok(chosen.to_string())
    }

    pub fn detect_language(&self, pcm: &[f32], candidates: &[String]) -> Option<(String, f32)> {
        let lid = self.lid.as_ref()?;
        if candidates.is_empty() {
            return None;
        }
        let refs: Vec<&str> = candidates.iter().map(|s| s.as_str()).collect();
        lid.detect(pcm, &refs)
    }

    pub fn models(&self) -> Option<&Models> {
        self.models.as_ref()
    }
}

pub fn words_to_text(words: &[Word]) -> String {
    let mut s = String::new();
    for w in words {
        if w.text == "\n" || w.text == "\n\n" {
            s.push_str(&w.text);
            continue;
        }
        if !s.is_empty() && !w.join && !s.ends_with('\n') {
            s.push(' ');
        }
        s.push_str(&w.text);
    }
    s.trim().to_string()
}

pub fn apply_events(committed: &mut Vec<Word>, preview: &mut String, events: Vec<Event>) {
    for ev in events {
        match ev {
            Event::Commit(words) => committed.extend(words),
            Event::Replace(words) => *committed = words,
            Event::Partial { open, tail } => {
                let mut words = committed.clone();
                words.extend(open);
                words.extend(tail);
                *preview = words_to_text(&words);
            }
            Event::Eou { .. } => {}
        }
    }
    if preview.is_empty() {
        *preview = words_to_text(committed);
    }
}

pub fn start_session<'a>(
    models: &'a Models,
    lang: &str,
    dictionary: &[String],
) -> anyhow::Result<Session<'a>> {
    let mut session =
        Session::new(models, lang, Options::default()).map_err(|e| anyhow::anyhow!(e))?;
    if !dictionary.is_empty() {
        let phrases: Vec<&str> = dictionary.iter().map(|s| s.as_str()).collect();
        // score <= 0 selects TinyASR's default context boost.
        session.set_context_phrases(&phrases, 0.0);
    }
    Ok(session)
}

/// Accurate full-context pass over a finished recording (TinyASR Transcription, beam 4).
pub fn transcribe_full(
    models: &Models,
    lang: &str,
    pcm: &[f32],
    dictionary: &[String],
) -> anyhow::Result<String> {
    let mut pass = tinyasr::Transcription::new(models, lang, tinyasr::DEFAULT_BEAM)
        .map_err(|e| anyhow::anyhow!(e))?;
    if !dictionary.is_empty() {
        let phrases: Vec<&str> = dictionary.iter().map(|s| s.as_str()).collect();
        pass.set_context_phrases(&phrases, 0.0);
    }
    pass.push(pcm);
    pass.finish();
    let mut words = Vec::new();
    for piece in pass {
        words.extend(piece);
    }
    Ok(words_to_text(&words))
}

pub fn read_wav_16k(path: &Path) -> anyhow::Result<Vec<f32>> {
    if std::fs::metadata(path)?.len() > 128 * 1024 * 1024 {
        anyhow::bail!("WAV file exceeds 128 MiB");
    }
    let mut reader = hound::WavReader::open(path)?;
    let spec = reader.spec();
    if spec.sample_rate == 0
        || spec.sample_rate > 192_000
        || spec.channels == 0
        || spec.channels > 8
        || spec.bits_per_sample == 0
        || reader.duration() as u64 > spec.sample_rate as u64 * 600
    {
        anyhow::bail!("WAV must be valid and at most 10 minutes long");
    }
    let samples: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Int => {
            let max = (1i64 << (spec.bits_per_sample - 1)) as f32;
            reader
                .samples::<i32>()
                .map(|s| s.map(|v| v as f32 / max))
                .collect::<Result<Vec<_>, _>>()?
        }
        hound::SampleFormat::Float => reader
            .samples::<f32>()
            .map(|s| {
                s.map(|v| {
                    if v.is_finite() {
                        v.clamp(-1.0, 1.0)
                    } else {
                        0.0
                    }
                })
            })
            .collect::<Result<Vec<_>, _>>()?,
    };
    let ch = spec.channels.max(1) as usize;
    let mono: Vec<f32> = if ch == 1 {
        samples
    } else {
        samples
            .chunks(ch)
            .map(|c| c.iter().sum::<f32>() / ch as f32)
            .collect()
    };
    Ok(resample(&mono, spec.sample_rate, 16_000))
}

pub fn resample(input: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to || input.is_empty() {
        return input.to_vec();
    }
    if from == 0 || to == 0 {
        return Vec::new();
    }
    let ratio = from as f64 / to as f64;
    let n = ((input.len() as f64) / ratio).floor() as usize;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let src = i as f64 * ratio;
        let i0 = src.floor() as usize;
        let i1 = (i0 + 1).min(input.len() - 1);
        let t = (src - i0 as f64) as f32;
        out.push(input[i0] * (1.0 - t) + input[i1] * t);
    }
    out
}
