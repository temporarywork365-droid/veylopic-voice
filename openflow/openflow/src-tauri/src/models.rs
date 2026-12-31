use crate::catalog::{self, PackInfo, PackKind};
use flate2::read::GzDecoder;
use once_cell::sync::Lazy;
use parking_lot::Mutex;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
static MODEL_IO: Lazy<Mutex<()>> = Lazy::new(|| Mutex::new(()));
static PAUSE: Lazy<Mutex<Option<String>>> = Lazy::new(|| Mutex::new(None));
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter};

#[derive(Debug, Clone, Serialize)]
pub struct PackStatus {
    pub id: String,
    pub label: String,
    pub file: String,
    pub languages: Vec<String>,
    pub bytes: u64,
    pub size_label: String,
    pub kind: PackKind,
    pub installed: bool,
    pub partial_bytes: u64,
    pub sha256: String,
}

#[derive(Clone, Serialize)]
pub struct DownloadProgress {
    pub id: String,
    pub received: u64,
    pub total: u64,
    pub phase: String,
}

pub fn models_dir(app_dir: &Path) -> PathBuf {
    app_dir.join("models")
}

pub fn status_list(app_dir: &Path) -> Vec<PackStatus> {
    catalog::all_files()
        .map(|p| PackStatus {
            id: p.id.to_string(),
            label: p.label.to_string(),
            file: p.file.to_string(),
            languages: p.languages.iter().map(|s| s.to_string()).collect(),
            bytes: p.bytes,
            size_label: catalog::size_label(if p.bytes > 0 {
                p.bytes
            } else {
                file_size_guess(p)
            }),
            kind: p.kind,
            installed: is_ready(app_dir, p),
            partial_bytes: fs::metadata(models_dir(app_dir).join(p.file).with_extension("gz.part"))
                .map(|m| m.len())
                .unwrap_or(0),
            sha256: p.sha256.to_string(),
        })
        .collect()
}

fn file_size_guess(p: &PackInfo) -> u64 {
    if p.bytes > 0 {
        p.bytes
    } else {
        34_000_000
    }
}

pub fn unpacked_path(app_dir: &Path, pack: &PackInfo) -> PathBuf {
    let name = pack.file.trim_end_matches(".gz");
    models_dir(app_dir).join(name)
}

pub fn is_ready(app_dir: &Path, pack: &PackInfo) -> bool {
    fs::metadata(unpacked_path(app_dir, pack))
        .map(|m| m.is_file() && m.len() > 0)
        .unwrap_or(false)
}

pub fn installed_languages(app_dir: &Path) -> Vec<String> {
    let mut langs = Vec::new();
    for p in catalog::PACKS {
        if is_ready(app_dir, p) {
            for l in p.languages {
                if !langs.iter().any(|x| x == l) {
                    langs.push((*l).to_string());
                }
            }
            if p.languages.iter().any(|l| *l == "no") {
                for alias in ["nb", "nn"] {
                    if !langs.iter().any(|x| x == alias) {
                        langs.push(alias.to_string());
                    }
                }
            }
        }
    }
    langs
}

pub fn pause_pack(id: &str) {
    *PAUSE.lock() = Some(id.to_string());
}

pub fn download_pack(app: &AppHandle, app_dir: &Path, id: &str) -> anyhow::Result<()> {
    let pack = catalog::find_pack(id).ok_or_else(|| anyhow::anyhow!("unknown pack {id}"))?;
    let url = format!("{}/{}", catalog::HF_BASE, pack.file);
    download_pack_url(app, app_dir, pack, &url)
}

pub(crate) fn download_pack_url(
    app: &AppHandle,
    app_dir: &Path,
    pack: &PackInfo,
    url: &str,
) -> anyhow::Result<()> {
    let id = pack.id;
    let _io = MODEL_IO
        .try_lock()
        .ok_or_else(|| anyhow::anyhow!("Another model operation is in progress"))?;
    *PAUSE.lock() = None;
    fs::create_dir_all(models_dir(app_dir))?;
    if is_ready(app_dir, pack) {
        emit(app, id, 1, 1, "ready");
        return Ok(());
    }
    let client = reqwest::blocking::Client::builder()
        .user_agent("VeylopicVoice/0.2")
        .timeout(std::time::Duration::from_secs(300))
        .build()?;
    let gz_path = models_dir(app_dir).join(pack.file);
    let tmp = gz_path.with_extension("gz.part");
    let mut received = fs::metadata(&tmp).map(|m| m.len()).unwrap_or(0);
    if received > pack.bytes {
        received = 0;
    }
    let mut hasher = Sha256::new();
    if received == pack.bytes && received > 0 {
        let bytes = fs::read(&tmp)?;
        if hex::encode(Sha256::digest(&bytes)) == pack.sha256 {
            emit(app, id, received, pack.bytes, "unpack");
            gunzip_bytes(&bytes, &unpacked_path(app_dir, pack))?;
            let _ = fs::remove_file(&tmp);
            emit(app, id, 1, 1, "ready");
            return Ok(());
        }
        received = 0;
    }
    let mut request = client.get(url);
    if received > 0 {
        request = request.header(reqwest::header::RANGE, format!("bytes={received}-"));
    }
    let mut resp = request.send()?.error_for_status()?;
    if received > 0 {
        let matches = resp.status() == reqwest::StatusCode::PARTIAL_CONTENT
            && resp
                .headers()
                .get(reqwest::header::CONTENT_RANGE)
                .and_then(|h| h.to_str().ok())
                .map(|h| {
                    h.starts_with(&format!("bytes {received}-"))
                        && h.ends_with(&format!("/{}", pack.bytes))
                })
                .unwrap_or(false);
        if !matches {
            received = 0;
            resp = client.get(url).send()?.error_for_status()?;
        }
    }
    if received == 0 && resp.status() != reqwest::StatusCode::OK {
        anyhow::bail!("Unexpected response when starting download");
    }
    if received > 0 {
        let mut prefix = File::open(&tmp)?;
        let mut buf = [0u8; 64 * 1024];
        loop {
            let n = prefix.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
    }
    let mut file = OpenOptions::new()
        .create(true)
        .write(true)
        .append(received > 0)
        .truncate(received == 0)
        .open(&tmp)?;
    emit(app, id, received, pack.bytes, "download");
    let mut buf = [0u8; 64 * 1024];
    loop {
        if PAUSE.lock().as_deref() == Some(id) {
            file.flush()?;
            emit(app, id, received, pack.bytes, "paused");
            anyhow::bail!("Download paused; resume any time");
        }
        let n = resp.read(&mut buf)?;
        if n == 0 {
            break;
        }
        if received + n as u64 > pack.bytes {
            anyhow::bail!("Download exceeded expected size");
        }
        file.write_all(&buf[..n])?;
        hasher.update(&buf[..n]);
        received += n as u64;
        emit(app, id, received, pack.bytes, "download");
    }
    file.flush()?;
    drop(file);
    if received != pack.bytes {
        anyhow::bail!("Download incomplete; resume to continue");
    }
    let digest = hex::encode(hasher.finalize());
    if digest != pack.sha256 {
        let _ = fs::remove_file(&tmp);
        anyhow::bail!("checksum mismatch for {}", pack.file);
    }
    emit(app, id, received, pack.bytes, "unpack");
    gunzip_to(&tmp, &unpacked_path(app_dir, pack))?;
    let _ = fs::remove_file(&tmp);
    emit(app, id, 1, 1, "ready");
    Ok(())
}

pub fn import_local_gz(app_dir: &Path, pack: &PackInfo, gz_path: &Path) -> anyhow::Result<()> {
    let _io = MODEL_IO
        .try_lock()
        .ok_or_else(|| anyhow::anyhow!("Another model operation is in progress"))?;
    fs::create_dir_all(models_dir(app_dir))?;
    if fs::metadata(gz_path)?.len() != pack.bytes {
        anyhow::bail!("File size does not match {}", pack.file);
    }
    let bytes = fs::read(gz_path)?;
    if hex::encode(Sha256::digest(&bytes)) != pack.sha256 {
        anyhow::bail!("checksum mismatch importing {}", pack.file);
    }
    if !is_ready(app_dir, pack) {
        gunzip_bytes(&bytes, &unpacked_path(app_dir, pack))?;
    }
    Ok(())
}

fn gunzip_to(src: &Path, dest: &Path) -> anyhow::Result<()> {
    let bytes = fs::read(src)?;
    gunzip_bytes(&bytes, dest)
}

fn gunzip_bytes(bytes: &[u8], dest: &Path) -> anyhow::Result<()> {
    let mut decoder = GzDecoder::new(bytes);
    let mut out = Vec::new();
    decoder.read_to_end(&mut out)?;
    let tmp = dest.with_extension("part");
    fs::write(&tmp, out)?;
    fs::rename(tmp, dest)?;
    Ok(())
}

fn emit(app: &AppHandle, id: &str, received: u64, total: u64, phase: &str) {
    let _ = app.emit(
        "download-progress",
        DownloadProgress {
            id: id.to_string(),
            received,
            total,
            phase: phase.to_string(),
        },
    );
}

pub fn delete_pack(app_dir: &Path, id: &str) -> anyhow::Result<()> {
    let _io = MODEL_IO
        .try_lock()
        .ok_or_else(|| anyhow::anyhow!("Another model operation is in progress"))?;
    let pack = catalog::find_pack(id).ok_or_else(|| anyhow::anyhow!("unknown pack {id}"))?;
    let path = unpacked_path(app_dir, pack);
    if path.exists() {
        fs::remove_file(path)?;
    }
    Ok(())
}
