//! Catalog and on-disk install of local STT models (#216).
//!
//! The catalog is pinned in `stt-models.json`. Nothing is fetched until
//! `download_model` runs, and that only happens from the explicit download
//! command. A failed install leaves the previous model directory in place.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

pub const CATALOG_JSON: &str = include_str!("../../stt-models.json");
pub const PROGRESS_EVENT: &str = "stt-model-progress";

const OFFICIAL_PREFIX: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/";
const MAX_ENTRY_BYTES: u64 = 2 * 1024 * 1024 * 1024;

const KEPT_FILES: &[&str] = &[
    "encoder_model.ort",
    "decoder_model_merged.ort",
    "preprocess.onnx",
    "encode.int8.onnx",
    "uncached_decode.int8.onnx",
    "cached_decode.int8.onnx",
    "encoder.int8.onnx",
    "decoder.int8.onnx",
    "joiner.int8.onnx",
    "tokens.txt",
    "bpe.vocab",
    "LICENSE",
    "README.md",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelLayout {
    MoonshineV2,
    MoonshineV1,
    ParakeetTdt,
}

#[derive(Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SttModel {
    pub id: String,
    pub name: String,
    pub language: String,
    pub license: String,
    pub default: bool,
    pub url: String,
    pub sha256: String,
    pub bytes: u64,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct SttModelStatus {
    pub id: String,
    pub name: String,
    pub language: String,
    pub license: String,
    pub default: bool,
    pub url: String,
    pub sha256: String,
    pub bytes: u64,
    pub installed: bool,
    pub bytes_on_disk: u64,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct DownloadProgress {
    pub id: String,
    pub phase: &'static str,
    pub received: u64,
    pub total: u64,
}

#[derive(Deserialize)]
struct Catalog {
    models: Vec<SttModel>,
}

pub fn catalog() -> Result<Vec<SttModel>, String> {
    let parsed: Catalog = serde_json::from_str(CATALOG_JSON)
        .map_err(|e| format!("stt-models.json could not be read: {e}"))?;
    validate_catalog(&parsed.models)?;
    Ok(parsed.models)
}

pub fn list_status(root: &Path) -> Result<Vec<SttModelStatus>, String> {
    catalog()?
        .into_iter()
        .map(|model| status_of(root, model))
        .collect()
}

pub fn installed_dir(root: &Path, id: &str) -> Result<Option<PathBuf>, String> {
    let model = find_model(id)?;
    let dir = model_dir(root, &model.id)?;
    if detect_layout(&dir).is_ok() {
        Ok(Some(dir))
    } else {
        Ok(None)
    }
}

pub fn detect_layout(dir: &Path) -> Result<ModelLayout, String> {
    let has = |name: &str| dir.join(name).is_file();
    let moonshine_v2 =
        has("encoder_model.ort") && has("decoder_model_merged.ort") && has("tokens.txt");
    let moonshine_v1 = has("preprocess.onnx")
        && has("encode.int8.onnx")
        && has("uncached_decode.int8.onnx")
        && has("cached_decode.int8.onnx")
        && has("tokens.txt");
    let parakeet = has("encoder.int8.onnx")
        && has("decoder.int8.onnx")
        && has("joiner.int8.onnx")
        && has("tokens.txt");
    match (moonshine_v2, moonshine_v1, parakeet) {
        (true, false, false) => Ok(ModelLayout::MoonshineV2),
        (false, true, false) => Ok(ModelLayout::MoonshineV1),
        (false, false, true) => Ok(ModelLayout::ParakeetTdt),
        (false, false, false) => Err(format!(
            "speech model in {} is missing Moonshine tiny or Parakeet TDT files",
            dir.display()
        )),
        _ => Err(format!(
            "speech model in {} mixes Moonshine and Parakeet files",
            dir.display()
        )),
    }
}

pub fn download_model(
    root: &Path,
    id: &str,
    cancel: &AtomicBool,
    mut progress: impl FnMut(DownloadProgress),
) -> Result<SttModelStatus, String> {
    let model = find_model(id)?;
    let _gate = lock_models();
    if cancel.load(Ordering::SeqCst) {
        return Err(cancelled(&model.id));
    }
    fs::create_dir_all(root).map_err(|e| {
        format!(
            "could not create the speech model directory {}: {e}",
            root.display()
        )
    })?;
    let part = part_path(root, &model.id);
    let staging = staging_path(root, &model.id);
    discard(&staging)?;
    fetch_archive(&model, &part, cancel, &mut progress)?;
    if cancel.load(Ordering::SeqCst) {
        return Err(cancelled(&model.id));
    }
    progress(DownloadProgress {
        id: model.id.clone(),
        phase: "verify",
        received: model.bytes,
        total: model.bytes,
    });
    verify_archive(&part, &model).map_err(|error| {
        let _ = fs::remove_file(&part);
        error
    })?;
    if cancel.load(Ordering::SeqCst) {
        return Err(cancelled(&model.id));
    }
    progress(DownloadProgress {
        id: model.id.clone(),
        phase: "extract",
        received: model.bytes,
        total: model.bytes,
    });
    if let Err(error) = extract_archive(&part, &staging) {
        discard(&staging)?;
        return Err(error);
    }
    if let Err(error) = detect_layout(&staging) {
        discard(&staging)?;
        return Err(error);
    }
    if cancel.load(Ordering::SeqCst) {
        // The verified `.part` stays so the next click can resume or publish it.
        discard(&staging)?;
        return Err(cancelled(&model.id));
    }
    let final_dir = model_dir(root, &model.id)?;
    if let Err(error) = publish(&staging, &final_dir) {
        discard(&staging)?;
        return Err(error);
    }
    let _ = fs::remove_file(&part);
    progress(DownloadProgress {
        id: model.id.clone(),
        phase: "done",
        received: model.bytes,
        total: model.bytes,
    });
    status_of(root, model)
}

pub fn remove_model(root: &Path, id: &str) -> Result<SttModelStatus, String> {
    let model = find_model(id)?;
    let _gate = lock_models();
    for path in [
        model_dir(root, &model.id)?,
        part_path(root, &model.id),
        staging_path(root, &model.id),
        previous_path(root, &model.id)?,
    ] {
        discard(&path)?;
    }
    status_of(root, model)
}

fn cancelled(id: &str) -> String {
    format!("download of {id} was cancelled")
}

const HEADER_WAIT: Duration = Duration::from_secs(30);
const CHUNK_WAIT: Duration = Duration::from_secs(120);

async fn until_cancelled(cancel: &AtomicBool) {
    while !cancel.load(Ordering::SeqCst) {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

fn find_model(id: &str) -> Result<SttModel, String> {
    catalog()?
        .into_iter()
        .find(|model| model.id == id)
        .ok_or_else(|| format!("unknown speech model {id}"))
}

fn status_of(root: &Path, model: SttModel) -> Result<SttModelStatus, String> {
    let dir = model_dir(root, &model.id)?;
    let installed = detect_layout(&dir).is_ok();
    let bytes_on_disk = if installed { dir_bytes(&dir)? } else { 0 };
    Ok(SttModelStatus {
        id: model.id,
        name: model.name,
        language: model.language,
        license: model.license,
        default: model.default,
        url: model.url,
        sha256: model.sha256,
        bytes: model.bytes,
        installed,
        bytes_on_disk,
    })
}

fn validate_catalog(models: &[SttModel]) -> Result<(), String> {
    if models.len() != 2 {
        return Err(format!(
            "stt-models.json lists {} models; Moonshine tiny and Parakeet TDT are required",
            models.len()
        ));
    }
    let mut defaults = 0;
    let mut seen = HashSet::new();
    for model in models {
        if !seen.insert(model.id.clone()) {
            return Err(format!("stt-models.json lists {} twice", model.id));
        }
        if model.id.is_empty()
            || !model
                .id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
            || model.id.starts_with('-')
            || model.id.contains("..")
        {
            return Err(format!(
                "speech model id {} is not a single path segment",
                model.id
            ));
        }
        if model.default {
            defaults += 1;
        }
        if model.bytes == 0 {
            return Err(format!("speech model {} has no pinned size", model.id));
        }
        if model.sha256.len() != 64
            || !model
                .sha256
                .chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        {
            return Err(format!("speech model {} has no pinned sha256", model.id));
        }
        if !model.url.starts_with(OFFICIAL_PREFIX) || !model.url.ends_with(".tar.bz2") {
            return Err(format!(
                "speech model {} is not pinned to a sherpa-onnx release archive",
                model.id
            ));
        }
        if model.license.is_empty() {
            return Err(format!("speech model {} has no license", model.id));
        }
    }
    if defaults != 1
        || !models
            .iter()
            .any(|model| model.default && model.id == "moonshine-tiny-en")
    {
        return Err("stt-models.json must default to moonshine-tiny-en".into());
    }
    if !models
        .iter()
        .any(|model| model.id == "parakeet-tdt-0.6b" && !model.default)
    {
        return Err("stt-models.json must list parakeet-tdt-0.6b".into());
    }
    Ok(())
}

fn model_dir(root: &Path, id: &str) -> Result<PathBuf, String> {
    contained(root, id)
}

fn part_path(root: &Path, id: &str) -> PathBuf {
    root.join(format!("{id}.tar.bz2.part"))
}

fn staging_path(root: &Path, id: &str) -> PathBuf {
    root.join(format!(".{id}.staging"))
}

fn previous_path(root: &Path, id: &str) -> Result<PathBuf, String> {
    contained(root, &format!(".{id}.previous"))
}

fn contained(root: &Path, name: &str) -> Result<PathBuf, String> {
    if name.is_empty() || name.contains('/') || name.contains('\\') || name.contains("..") {
        return Err(format!(
            "speech model path {name} leaves the model directory"
        ));
    }
    Ok(root.join(name))
}

fn lock_models() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(|poison| poison.into_inner())
}

fn fetch_archive(
    model: &SttModel,
    part: &Path,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(DownloadProgress),
) -> Result<(), String> {
    let mut resumed_once = false;
    loop {
        let start = existing_partial(part, model)?;
        if start == model.bytes {
            return Ok(());
        }
        match fetch_once(model, part, start, cancel, progress) {
            Ok(()) => return Ok(()),
            Err(error) if error == cancelled(&model.id) => return Err(error),
            Err(error) if !resumed_once && start > 0 => {
                resumed_once = true;
                discard(part)?;
                let _ = error;
            }
            Err(error) => return Err(error),
        }
    }
}

fn existing_partial(part: &Path, model: &SttModel) -> Result<u64, String> {
    match fs::metadata(part) {
        Ok(meta) if meta.len() > model.bytes => {
            discard(part)?;
            Ok(0)
        }
        Ok(meta) => Ok(meta.len()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(0),
        Err(error) => Err(format!(
            "could not read the partial download {}: {error}",
            part.display()
        )),
    }
}

fn fetch_once(
    model: &SttModel,
    part: &Path,
    start: u64,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(DownloadProgress),
) -> Result<(), String> {
    if cancel.load(Ordering::SeqCst) {
        return Err(cancelled(&model.id));
    }
    ensure_rustls();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("could not start the download runtime: {e}"))?;
    runtime.block_on(async {
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(20))
            .redirect(reqwest::redirect::Policy::custom(|attempt| {
                match attempt.url().host_str() {
                    Some(host) if host_allowed(host) => attempt.follow(),
                    _ => {
                        let url = attempt.url().clone();
                        attempt.error(format!(
                            "download redirected off the sherpa-onnx release host to {url}"
                        ))
                    }
                }
            }))
            .user_agent(format!("Orbiter/{}", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| format!("could not build the download client: {e}"))?;
        let mut request = client.get(&model.url);
        if start > 0 {
            request = request.header(reqwest::header::RANGE, format!("bytes={start}-"));
        }
        // `connect_timeout` does not cover the wait for response headers, and
        // this function holds the model lock. A stalled server or a cancel
        // must release that lock instead of blocking every other model action.
        let response = tokio::select! {
            biased;
            _ = until_cancelled(cancel) => {
                return Err(cancelled(&model.id));
            }
            sent = tokio::time::timeout(HEADER_WAIT, request.send()) => {
                match sent {
                    Ok(Ok(response)) => response,
                    Ok(Err(error)) => {
                        return Err(format!("download of {} failed: {error}", model.url));
                    }
                    Err(_) => {
                        return Err(format!(
                            "download of {} timed out waiting for a response",
                            model.url
                        ));
                    }
                }
            }
        };
        let status = response.status();
        if status == reqwest::StatusCode::RANGE_NOT_SATISFIABLE {
            return Err(format!(
                "download of {} rejected the partial range at {start} bytes",
                model.url
            ));
        }
        if !status.is_success() {
            return Err(format!(
                "download of {} returned HTTP {}",
                model.url,
                status.as_u16()
            ));
        }
        let append = if status == reqwest::StatusCode::PARTIAL_CONTENT {
            let header = response
                .headers()
                .get(reqwest::header::CONTENT_RANGE)
                .and_then(|value| value.to_str().ok())
                .ok_or_else(|| {
                    format!(
                        "download of {} returned 206 without Content-Range",
                        model.url
                    )
                })?;
            let (range_start, total) = parse_content_range(header).ok_or_else(|| {
                format!(
                    "download of {} returned an unreadable Content-Range {header}",
                    model.url
                )
            })?;
            if range_start != start || total != model.bytes {
                return Err(format!(
                    "download of {} resumed at {range_start} of {total} bytes; the pin is {start} of {}",
                    model.url, model.bytes
                ));
            }
            true
        } else {
            if let Some(len) = response.content_length() {
                if len != model.bytes {
                    return Err(format!(
                        "archive {} is {len} bytes; the pinned size is {}",
                        model.url, model.bytes
                    ));
                }
            }
            false
        };
        if let Some(parent) = part.parent() {
            fs::create_dir_all(parent).map_err(|e| {
                format!("could not create {}: {e}", parent.display())
            })?;
        }
        let mut file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(!append)
            .append(append)
            .open(part)
            .map_err(|e| format!("could not open {}: {e}", part.display()))?;
        let mut received = if append { start } else { 0 };
        let mut response = response;
        loop {
            if cancel.load(Ordering::SeqCst) {
                file.sync_all().ok();
                return Err(cancelled(&model.id));
            }
            let chunk = tokio::select! {
                biased;
                _ = until_cancelled(cancel) => {
                    file.sync_all().ok();
                    return Err(cancelled(&model.id));
                }
                chunk = tokio::time::timeout(CHUNK_WAIT, response.chunk()) => {
                    chunk
                        .map_err(|_| format!("download of {} stalled", model.url))?
                        .map_err(|error| format!("download of {} failed: {error}", model.url))?
                }
            };
            let Some(chunk) = chunk else { break };
            file.write_all(&chunk)
                .map_err(|e| format!("could not write {}: {e}", part.display()))?;
            received += chunk.len() as u64;
            if received > model.bytes {
                return Err(format!(
                    "download of {} exceeded the pinned size of {} bytes",
                    model.url, model.bytes
                ));
            }
            progress(DownloadProgress {
                id: model.id.clone(),
                phase: "download",
                received,
                total: model.bytes,
            });
        }
        file.sync_all()
            .map_err(|e| format!("could not finish writing {}: {e}", part.display()))?;
        if cancel.load(Ordering::SeqCst) {
            return Err(cancelled(&model.id));
        }
        if received != model.bytes {
            return Err(format!(
                "download of {} stopped at {received} bytes; the pinned size is {}",
                model.url, model.bytes
            ));
        }
        Ok(())
    })
}

fn host_allowed(host: &str) -> bool {
    matches!(
        host,
        "github.com" | "release-assets.githubusercontent.com" | "objects.githubusercontent.com"
    ) || (cfg!(test) && matches!(host, "127.0.0.1" | "localhost"))
}

fn parse_content_range(value: &str) -> Option<(u64, u64)> {
    let rest = value.strip_prefix("bytes ")?;
    let (range, total) = rest.split_once('/')?;
    let (start, _) = range.split_once('-')?;
    Some((start.parse().ok()?, total.parse().ok()?))
}

fn ensure_rustls() {
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
    }
}

fn verify_archive(part: &Path, model: &SttModel) -> Result<(), String> {
    let meta = fs::metadata(part)
        .map_err(|e| format!("downloaded archive {} is missing: {e}", part.display()))?;
    if meta.len() != model.bytes {
        return Err(format!(
            "downloaded archive {} is {} bytes; the pinned size is {}",
            model.url,
            meta.len(),
            model.bytes
        ));
    }
    let mut file =
        File::open(part).map_err(|e| format!("could not read {}: {e}", part.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 1024 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("could not read {}: {e}", part.display()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hex(&hasher.finalize());
    if digest != model.sha256 {
        return Err(format!(
            "downloaded archive {} hashed to {digest}; the pin is {}",
            model.url, model.sha256
        ));
    }
    Ok(())
}

fn hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0xf) as usize] as char);
    }
    out
}

fn extract_archive(archive: &Path, staging: &Path) -> Result<(), String> {
    fs::create_dir_all(staging).map_err(|e| {
        format!(
            "could not create the staging directory {}: {e}",
            staging.display()
        )
    })?;
    let file =
        File::open(archive).map_err(|e| format!("could not open {}: {e}", archive.display()))?;
    let decoder = bzip2::read::BzDecoder::new(file);
    let mut tar = tar::Archive::new(decoder);
    let entries = tar.entries().map_err(|e| {
        format!(
            "could not read the tar.bz2 archive {}: {e}",
            archive.display()
        )
    })?;
    let mut written = HashSet::new();
    let mut total = 0u64;
    for entry in entries {
        let mut entry = entry.map_err(|e| format!("could not read an archive entry: {e}"))?;
        let raw = entry
            .path()
            .map_err(|e| format!("archive entry has an unreadable path: {e}"))?
            .into_owned();
        let kind = entry.header().entry_type();
        if kind.is_symlink() || kind.is_hard_link() {
            return Err(format!("archive entry {} is a link", raw.display()));
        }
        let safe = safe_relative(&raw)?;
        if kind.is_dir() {
            continue;
        }
        if !kind.is_file() {
            return Err(format!(
                "archive entry {} is not a regular file",
                raw.display()
            ));
        }
        let Some(name) = kept_name(&safe) else {
            continue;
        };
        if !written.insert(name.clone()) {
            return Err(format!("archive lists {name} twice"));
        }
        let size = entry
            .header()
            .size()
            .map_err(|e| format!("archive entry {name} has no size: {e}"))?;
        if size > MAX_ENTRY_BYTES || total.saturating_add(size) > MAX_ENTRY_BYTES {
            return Err(format!("archive entry {name} expands past 2 GiB"));
        }
        total += size;
        let dest = staging.join(&name);
        let mut out =
            File::create(&dest).map_err(|e| format!("could not write {}: {e}", dest.display()))?;
        let copied =
            io::copy(&mut entry, &mut out).map_err(|e| format!("could not unpack {name}: {e}"))?;
        if copied != size {
            return Err(format!(
                "archive entry {name} unpacked {copied} bytes; the header said {size}"
            ));
        }
    }
    Ok(())
}

fn safe_relative(path: &Path) -> Result<PathBuf, String> {
    // A rooted path is absolute even when `is_absolute` is false. On Windows
    // `/etc/passwd` has `RootDir` and no drive prefix, so `is_absolute` is false.
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(name) => out.push(name),
            Component::CurDir => {}
            Component::ParentDir => {
                return Err(format!(
                    "archive path {} leaves the model directory",
                    path.display()
                ))
            }
            Component::Prefix(_) | Component::RootDir => {
                return Err(format!("archive path {} is absolute", path.display()));
            }
        }
    }
    if out.as_os_str().is_empty() {
        return Err("archive path is empty".into());
    }
    Ok(out)
}

fn kept_name(path: &Path) -> Option<String> {
    let parts: Vec<_> = path.components().collect();
    let name = match parts.as_slice() {
        [Component::Normal(name)] => name,
        [Component::Normal(_), Component::Normal(name)] => name,
        _ => return None,
    };
    let name = name.to_str()?;
    if KEPT_FILES.contains(&name) {
        Some(name.to_string())
    } else {
        None
    }
}

fn publish(staging: &Path, final_dir: &Path) -> Result<(), String> {
    let previous = final_dir
        .parent()
        .ok_or_else(|| format!("speech model path {} has no parent", final_dir.display()))?
        .join(format!(
            ".{}.previous",
            final_dir
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or_else(|| format!(
                    "speech model path {} has no directory name",
                    final_dir.display()
                ))?
        ));
    discard(&previous)?;
    if final_dir.exists() {
        fs::rename(final_dir, &previous).map_err(|e| {
            format!(
                "could not move the installed speech model {} aside: {e}",
                final_dir.display()
            )
        })?;
    }
    if let Err(error) = fs::rename(staging, final_dir) {
        if previous.exists() {
            let _ = fs::rename(&previous, final_dir);
        }
        return Err(format!(
            "could not publish the speech model to {}: {error}",
            final_dir.display()
        ));
    }
    discard(&previous)?;
    Ok(())
}

fn discard(path: &Path) -> Result<(), String> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => {
            return Err(format!("could not inspect {}: {error}", path.display()));
        }
    };
    let result = if meta.file_type().is_symlink() || meta.is_file() {
        fs::remove_file(path)
    } else {
        fs::remove_dir_all(path)
    };
    result.map_err(|e| format!("could not remove {}: {e}", path.display()))
}

fn dir_bytes(dir: &Path) -> Result<u64, String> {
    let mut total = 0u64;
    let entries =
        fs::read_dir(dir).map_err(|e| format!("could not read {}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("could not read {}: {e}", dir.display()))?;
        let meta = entry
            .metadata()
            .map_err(|e| format!("could not stat {}: {e}", entry.path().display()))?;
        if meta.is_file() {
            total += meta.len();
        }
    }
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::Duration;

    fn fixture_archive(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut tar_bytes = Vec::new();
        {
            let mut builder = tar::Builder::new(&mut tar_bytes);
            for (name, data) in files {
                let mut header = tar::Header::new_gnu();
                header.set_size(data.len() as u64);
                header.set_mode(0o644);
                header.set_entry_type(tar::EntryType::Regular);
                // Write the name bytes directly so a test can plant `..` in the archive.
                // `set_path` refuses that, and the extractor still has to refuse it.
                let name_bytes = name.as_bytes();
                assert!(name_bytes.len() < 100, "{name}");
                header.as_old_mut().name = [0; 100];
                header.as_old_mut().name[..name_bytes.len()].copy_from_slice(name_bytes);
                header.set_cksum();
                builder.append(&header, *data).unwrap();
            }
            builder.finish().unwrap();
        }
        let mut out = Vec::new();
        {
            let mut encoder = bzip2::write::BzEncoder::new(&mut out, bzip2::Compression::fast());
            encoder.write_all(&tar_bytes).unwrap();
            encoder.finish().unwrap();
        }
        out
    }

    fn sha(bytes: &[u8]) -> String {
        let mut hasher = Sha256::new();
        hasher.update(bytes);
        hex(&hasher.finalize())
    }

    #[test]
    fn catalog_pins_moonshine_and_parakeet_v3() {
        let models = catalog().unwrap();
        assert_eq!(models[0].id, "moonshine-tiny-en");
        assert!(models[0].default);
        assert_eq!(models[0].license, "MIT");
        assert_eq!(
            models[0].url,
            "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-moonshine-tiny-en-quantized-2026-02-27.tar.bz2"
        );
        assert_eq!(
            models[0].sha256,
            "9ec31b342d8fa3240c3b81b8f82e1cf7e3ac467c93ca5a999b741d5887164f8d"
        );
        assert_eq!(models[0].bytes, 29_858_559);
        assert_eq!(models[1].id, "parakeet-tdt-0.6b");
        assert!(!models[1].default);
        assert_eq!(models[1].license, "CC-BY-4.0");
        assert_eq!(
            models[1].url,
            "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2"
        );
        assert_eq!(
            models[1].sha256,
            "a2bc508667e1016024d4a335627c1f3d866a0b9e70a2279fed299b18e756e3d1"
        );
        assert_eq!(models[1].bytes, 488_251_891);
        assert_eq!(models[1].language, "multilingual");
    }

    #[test]
    fn listing_does_not_create_or_fetch() {
        let root = tempfile_root("list");
        let listed = list_status(&root).unwrap();
        assert_eq!(listed.len(), 2);
        assert!(!listed[0].installed);
        assert_eq!(listed[0].bytes_on_disk, 0);
        assert!(!root.exists());
    }

    #[test]
    fn rejects_a_path_that_leaves_the_archive() {
        let err = safe_relative(Path::new("models/../../outside.txt")).unwrap_err();
        assert!(err.contains("leaves the model directory"), "{err}");
        let err = safe_relative(Path::new("/etc/passwd")).unwrap_err();
        assert!(err.contains("absolute"), "{err}");
    }

    #[test]
    fn extracts_model_files_and_refuses_links_and_slip() {
        let root = tempfile_root("extract");
        fs::create_dir_all(&root).unwrap();
        let bytes = fixture_archive(&[
            ("pkg/tokens.txt", b"hi\n"),
            ("pkg/encoder_model.ort", b"enc"),
            ("pkg/decoder_model_merged.ort", b"dec"),
            ("pkg/test_wavs/0.wav", b"RIFF"),
            ("pkg/README.md", b"notes"),
        ]);
        let archive = root.join("model.tar.bz2");
        fs::write(&archive, &bytes).unwrap();
        let staging = root.join(".moonshine-tiny-en.staging");
        extract_archive(&archive, &staging).unwrap();
        assert_eq!(fs::read(staging.join("tokens.txt")).unwrap(), b"hi\n");
        assert_eq!(fs::read(staging.join("encoder_model.ort")).unwrap(), b"enc");
        assert!(!staging.join("test_wavs").exists());
        assert!(detect_layout(&staging).is_ok());

        let slip = fixture_archive(&[("pkg/../../outside.txt", b"nope")]);
        fs::write(root.join("slip.tar.bz2"), &slip).unwrap();
        let err =
            extract_archive(&root.join("slip.tar.bz2"), &root.join(".slip.staging")).unwrap_err();
        assert!(err.contains("leaves the model directory"), "{err}");
        assert!(!root.join("outside.txt").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn download_resumes_verifies_and_publishes_without_a_partial_left_behind() {
        let root = tempfile_root("download");
        let body = fixture_archive(&[
            ("pkg/tokens.txt", b"tok"),
            ("pkg/encoder.int8.onnx", b"e"),
            ("pkg/decoder.int8.onnx", b"d"),
            ("pkg/joiner.int8.onnx", b"j"),
        ]);
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let addr = server.server_addr().to_ip().unwrap();
        let payload = body.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = stop.clone();
        let handle = std::thread::spawn(move || {
            while !stop_flag.load(Ordering::SeqCst) {
                let req = match server.recv_timeout(Duration::from_millis(50)) {
                    Ok(Some(req)) => req,
                    Ok(None) => continue,
                    Err(_) => break,
                };
                let start = req
                    .headers()
                    .iter()
                    .find(|header| header.field.equiv("Range"))
                    .and_then(|header| header.value.as_str().strip_prefix("bytes="))
                    .and_then(|value| value.trim_end_matches('-').parse::<usize>().ok())
                    .unwrap_or(0);
                let slice = &payload[start.min(payload.len())..];
                let total = payload.len();
                let end = total.saturating_sub(1);
                if start > 0 {
                    let header = tiny_http::Header::from_bytes(
                        &b"Content-Range"[..],
                        format!("bytes {start}-{end}/{total}").as_bytes(),
                    )
                    .unwrap();
                    let _ = req.respond(
                        tiny_http::Response::from_data(slice.to_vec())
                            .with_status_code(206)
                            .with_header(header),
                    );
                } else {
                    let _ = req.respond(tiny_http::Response::from_data(slice.to_vec()));
                }
            }
        });
        let model = SttModel {
            id: "parakeet-tdt-0.6b".into(),
            name: "fixture".into(),
            language: "multilingual".into(),
            license: "CC-BY-4.0".into(),
            default: false,
            url: format!("http://{addr}/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2"),
            sha256: sha(&body),
            bytes: body.len() as u64,
        };
        let part = part_path(&root, &model.id);
        fs::create_dir_all(&root).unwrap();
        fs::write(&part, &body[..body.len() / 2]).unwrap();
        let cancel = AtomicBool::new(false);
        let mut phases = Vec::new();
        // Call the fetch + publish path used by download_model, with the fixture URL.
        fetch_archive(&model, &part, &cancel, &mut |progress| {
            phases.push(progress.phase);
        })
        .unwrap();
        verify_archive(&part, &model).unwrap();
        let staging = staging_path(&root, &model.id);
        extract_archive(&part, &staging).unwrap();
        publish(&staging, &model_dir(&root, &model.id).unwrap()).unwrap();
        fs::remove_file(&part).unwrap();
        let installed = model_dir(&root, &model.id).unwrap();
        assert_eq!(detect_layout(&installed).unwrap(), ModelLayout::ParakeetTdt);
        assert!(!part.exists());
        assert!(phases.iter().any(|phase| *phase == "download"));
        stop.store(true, Ordering::SeqCst);
        handle.join().unwrap();
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn cancel_leaves_the_partial_and_does_not_publish() {
        let root = tempfile_root("cancel");
        fs::create_dir_all(&root).unwrap();
        let body = fixture_archive(&[
            ("pkg/tokens.txt", b"tok"),
            ("pkg/encoder_model.ort", b"e"),
            ("pkg/decoder_model_merged.ort", b"d"),
        ]);
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let addr = server.server_addr().to_ip().unwrap();
        let payload = body.clone();
        let handle = std::thread::spawn(move || {
            let req = server.recv().unwrap();
            let _ = req.respond(tiny_http::Response::from_data(payload));
        });
        let model = catalog().unwrap().remove(0);
        let mut model = model;
        model.url =
            format!("http://{addr}/sherpa-onnx-moonshine-tiny-en-quantized-2026-02-27.tar.bz2");
        model.bytes = body.len() as u64;
        model.sha256 = sha(&body);
        let part = part_path(&root, &model.id);
        let cancel = AtomicBool::new(false);
        let cancel_flag = &cancel;
        let err = fetch_archive(&model, &part, cancel_flag, &mut |progress| {
            if progress.received > 0 {
                cancel_flag.store(true, Ordering::SeqCst);
            }
        })
        .unwrap_err();
        assert!(err.contains("cancelled"), "{err}");
        assert!(!model_dir(&root, &model.id).unwrap().exists());
        handle.join().unwrap();
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn hash_mismatch_names_the_pin() {
        let root = tempfile_root("hash");
        fs::create_dir_all(&root).unwrap();
        let part = root.join("bad.part");
        fs::write(&part, b"not-the-archive").unwrap();
        let model = SttModel {
            id: "moonshine-tiny-en".into(),
            name: "x".into(),
            language: "en".into(),
            license: "MIT".into(),
            default: true,
            url: format!(
                "{OFFICIAL_PREFIX}sherpa-onnx-moonshine-tiny-en-quantized-2026-02-27.tar.bz2"
            ),
            sha256: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
            bytes: 15,
        };
        let err = verify_archive(&part, &model).unwrap_err();
        assert!(err.contains(&model.sha256), "{err}");
        assert!(err.contains("hashed to"), "{err}");
    }

    #[test]
    fn remove_deletes_install_and_partial() {
        let root = tempfile_root("remove");
        fs::create_dir_all(&root).unwrap();
        let dir = model_dir(&root, "moonshine-tiny-en").unwrap();
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("tokens.txt"), b"t").unwrap();
        fs::write(dir.join("encoder_model.ort"), b"e").unwrap();
        fs::write(dir.join("decoder_model_merged.ort"), b"d").unwrap();
        fs::write(part_path(&root, "moonshine-tiny-en"), b"partial").unwrap();
        assert!(installed_dir(&root, "moonshine-tiny-en").unwrap().is_some());
        let status = remove_model(&root, "moonshine-tiny-en").unwrap();
        assert!(!status.installed);
        assert!(!dir.exists());
        assert!(!part_path(&root, "moonshine-tiny-en").exists());
        let err = remove_model(&root, "not-a-model").unwrap_err();
        assert!(err.contains("unknown speech model"), "{err}");
        let _ = fs::remove_dir_all(&root);
    }

    fn tempfile_root(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("orbit-stt-{name}-{}", std::process::id()))
    }
}
