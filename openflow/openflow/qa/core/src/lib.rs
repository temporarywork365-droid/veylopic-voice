// Compile and test the real backend source modules independently of desktop shell.
// Sole stub is Tauri's progress emitter: desktop hotkey/insertion/audio are NOT tested here.
extern crate self as tauri;
pub struct AppHandle;
pub trait Emitter {
    fn emit<S: serde::Serialize + Clone>(&self, _event: &str, _value: S) -> Result<(), ()>;
}
impl Emitter for AppHandle {
    fn emit<S: serde::Serialize + Clone>(&self, _event: &str, _value: S) -> Result<(), ()> {
        Ok(())
    }
}
#[path = "../../../src-tauri/src/asr.rs"]
pub mod asr;
#[path = "../../../src-tauri/src/catalog.rs"]
pub mod catalog;
#[path = "../../../src-tauri/src/cleanup.rs"]
pub mod cleanup;
#[path = "../../../src-tauri/src/history.rs"]
pub mod history;
#[path = "../../../src-tauri/src/models.rs"]
pub mod models;
#[path = "../../../src-tauri/src/rewrite.rs"]
pub mod rewrite;
#[path = "../../../src-tauri/src/settings.rs"]
pub mod settings;
#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};
    fn path(name: &str) -> PathBuf {
        let p =
            std::env::temp_dir().join(format!("openflow-core-qa-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&p).unwrap();
        p
    }
    #[test]
    fn key_never_persisted() {
        let dir = path("key");
        let mut s = settings::Settings::default();
        s.ai_key = "synthetic-secret-not-real".into();
        s.ai_rewrite = true;
        settings::save(&dir, &s).unwrap();
        let disk = std::fs::read_to_string(settings::settings_path(&dir)).unwrap();
        assert!(!disk.contains("synthetic-secret-not-real"));
        assert!(!settings::load(&dir).ai_rewrite);
    }
    #[test]
    fn old_settings_migrate() {
        let dir = path("old");
        std::fs::write(
            settings::settings_path(&dir),
            r#"{"hotkey":"Alt+Space","ai_key":"legacy-test-key","ai_rewrite":true}"#,
        )
        .unwrap();
        let s = settings::load(&dir);
        assert_eq!(s.hotkey, "Alt+Space");
        assert!(s.history_enabled);
        assert!(s.ai_key.is_empty());
        assert!(!s.ai_rewrite);
        assert!(!std::fs::read_to_string(settings::settings_path(&dir))
            .unwrap()
            .contains("legacy-test-key"));
    }
    #[test]
    fn auto_input_is_session_only_and_legacy_mode_resets() {
        let dir = path("input-mode");
        let mut s = settings::Settings::default();
        assert_eq!(s.insert_mode, "review");
        s.insert_mode = "type".into();
        settings::save(&dir, &s).unwrap();
        assert_eq!(settings::load(&dir).insert_mode, "review");
        assert_eq!(s.insert_mode, "type");
        std::fs::write(settings::settings_path(&dir), r#"{"insert_mode":"paste","hotkey":"Alt+Space"}"#).unwrap();
        let migrated = settings::load(&dir);
        assert_eq!(migrated.insert_mode, "review");
        assert_eq!(migrated.hotkey, "Alt+Space");
    }
    #[test]
    fn history_roundtrip_and_delete() {
        let dir = path("hist");
        let h = history::History::open(&dir).unwrap();
        h.clear().unwrap();
        let item = history::HistoryItem {
            id: "qa".into(),
            created_at: "2026-12-31T00:00:00Z".into(),
            text: "यह Hindi text है".into(),
            raw_text: "raw".into(),
            language: "hi".into(),
            duration_ms: 1234,
        };
        h.insert(&item).unwrap();
        assert_eq!(h.list("Hindi", 200).unwrap()[0].text, item.text);
        h.delete("qa").unwrap();
        assert!(h.list("", 200).unwrap().is_empty());
    }
    #[test]
    fn rewrite_off_never_needs_network() {
        let s = settings::Settings::default();
        assert_eq!(rewrite::maybe_rewrite("A local draft", &s), "A local draft");
    }
    #[test]
    fn invalid_model_rejected() {
        let dir = path("bad");
        let f = dir.join("bad.gz");
        std::fs::write(&f, b"fake").unwrap();
        let pack = catalog::find_pack("vad").unwrap();
        assert!(models::import_local_gz(&dir, pack, &f).is_err());
        assert!(!models::is_ready(&dir, pack));
    }
    #[test]
    fn invalid_resample_not_panics() {
        assert!(asr::resample(&[0.0], 0, 16_000).is_empty());
        assert!(asr::resample(&[0.0], 16_000, 0).is_empty());
    }
    #[test]
    fn resumed_download_verifies_complete_content() {
        use sha2::{Digest, Sha256};
        use std::io::{Read, Write};
        let dir = path("resume");
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        let raw = b"OpenFlow model QA fixture; not an actual speech model.";
        gz.write_all(raw).unwrap();
        let bytes = gz.finish().unwrap();
        let cut = bytes.len() / 2;
        let hash = hex::encode(Sha256::digest(&bytes));
        let pack = catalog::PackInfo {
            id: "fixture",
            file: "fixture.tzf.gz",
            sha256: Box::leak(hash.into_boxed_str()),
            bytes: bytes.len() as u64,
            languages: &[],
            label: "Test",
            kind: catalog::PackKind::Asr,
        };
        std::fs::create_dir_all(models::models_dir(&dir)).unwrap();
        let partial = models::models_dir(&dir)
            .join(pack.file)
            .with_extension("gz.part");
        std::fs::write(&partial, &bytes[..cut]).unwrap();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let total = bytes.len();
        let server = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            socket
                .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                .unwrap();
            let mut req = Vec::new();
            let mut buf = [0; 1024];
            while !req.ends_with(b"\r\n\r\n") {
                let n = socket.read(&mut buf).unwrap();
                if n == 0 {
                    break;
                }
                req.extend_from_slice(&buf[..n]);
            }
            assert!(String::from_utf8_lossy(&req)
                .to_ascii_lowercase()
                .contains(&format!("range: bytes={cut}-")));
            write!(socket,"HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nConnection: close\r\n\r\n",total-cut,cut,total-1,total).unwrap();
            socket.write_all(&bytes[cut..]).unwrap();
        });
        models::download_pack_url(&AppHandle, &dir, &pack, &format!("http://{address}/model"))
            .unwrap();
        server.join().unwrap();
        assert_eq!(
            std::fs::read(models::unpacked_path(&dir, &pack)).unwrap(),
            raw
        );
        assert!(!partial.exists());
    }

    #[test]
    fn native_model_samples() {
        // The optional fixtures are pinned official weights, not bundled with source.
        let weights = std::env::var("OPENFLOW_TEST_WEIGHTS")
            .expect("Set OPENFLOW_TEST_WEIGHTS to the verified .gz fixture folder");
        let weights = Path::new(&weights);
        let dir = path("asr");
        for id in ["vad", "para", "en-ru-uk", "hi-mr-ur"] {
            let pack = catalog::find_pack(id).unwrap();
            models::import_local_gz(&dir, pack, &weights.join(pack.file)).unwrap();
            assert!(models::is_ready(&dir, pack));
        }
        let mut engine = asr::Engine::new(dir);
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources/samples");
        for (sample, lang, expected) in [
            ("english", "en", "Americans"),
            ("hindi", "hi", "आर्थिक"),
            ("hinglish", "hi", "LibreOffice"),
        ] {
            let selected = engine.load_language(lang).unwrap();
            let pcm = asr::read_wav_16k(&root.join(format!("{sample}.wav"))).unwrap();
            let txt = asr::transcribe_full(engine.models().unwrap(), &selected, &pcm, &[]).unwrap();
            println!("{sample} ({selected}): {txt}");
            assert!(
                txt.to_lowercase().contains(&expected.to_lowercase()),
                "{txt}"
            );
            if lang == "hi" {
                let mut tail = pcm.clone();
                tail.extend(vec![0.; 48000]);
                let tail =
                    asr::transcribe_full(engine.models().unwrap(), &selected, &tail, &[]).unwrap();
                assert_eq!(tail, txt, "silence tail changed transcript");
            }
            let silence =
                asr::transcribe_full(engine.models().unwrap(), &selected, &vec![0.; 48000], &[])
                    .unwrap();
            assert!(
                silence.trim().is_empty(),
                "unexpected silence transcript: {silence}"
            );
        }
    }
}
