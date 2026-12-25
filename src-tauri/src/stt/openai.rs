//! Hosted OpenAI `gpt-transcribe`. Audio stays in memory, the user's own key is
//! read from the OS keychain (`orbiter.model-key` / `openai`), and a missing
//! key, an unconfirmed recipient, or any failure stops. Nothing falls back to
//! local speech recognition or another model. `*_API_KEY` environment variables
//! are never read.

use super::HostedStt;
use crate::model_clients::{self, Http, HttpReply, KeyStore, KeyVendor, MultipartPart};
use crate::session::CancelToken;
use crate::voice::deadline::{recorded, transcribe_timeout};
use crate::voice::{SttError, Transcriber};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::Duration;

/// Fixed transcription endpoint. There is no base-URL override.
pub const ENDPOINT: &str = "https://api.openai.com/v1/audio/transcriptions";
/// The only model this path sends. `whisper-1` and `gpt-4o-*-transcribe` are not used.
pub const MODEL: &str = "gpt-transcribe";
/// `model_clients` own-key recipient id for this host and model. A call is refused
/// until settings store exactly this value.
pub const RECIPIENT_ID: &str = "key:openai:api.openai.com:gpt-transcribe";

const SAMPLE_RATE: u32 = 16_000;
const MAX_SECONDS: u64 = crate::voice_host::LOCK_MAX.as_secs();
const MAX_SAMPLES: usize = SAMPLE_RATE as usize * MAX_SECONDS as usize;
pub(super) const MAX_REPLY_BYTES: usize = 256 * 1024;
const HEADER_BYTES: usize = 44;
/// What every other model request is given, and all that Settings' test call ever needs.
const LEAST_LIMIT: Duration = Duration::from_millis(model_clients::MAX_TIMEOUT_MS + 1_000);

/// Hosted OpenAI speech recognition. `language` is an optional ISO-639-1 hint.
/// `confirmed_recipient` must be [`RECIPIENT_ID`] or nothing is sent.
pub struct OpenAiStt {
    guard: super::UploadGuard,
    http: Arc<dyn Http>,
    keys: Arc<dyn KeyStore>,
    language: Option<String>,
    confirmed_recipient: Option<String>,
}

impl OpenAiStt {
    /// Production edges: reqwest, and the `openai` entry in the OS keychain.
    pub fn new(
        language: Option<String>,
        confirmed_recipient: Option<String>,
        guard: super::UploadGuard,
    ) -> Self {
        Self::with_edges(
            Arc::new(model_clients::ReqwestHttp),
            Arc::new(model_clients::OsKeychain),
            language,
            confirmed_recipient,
            guard,
        )
    }

    pub fn with_edges(
        http: Arc<dyn Http>,
        keys: Arc<dyn KeyStore>,
        language: Option<String>,
        confirmed_recipient: Option<String>,
        guard: super::UploadGuard,
    ) -> Self {
        Self {
            http,
            keys,
            language,
            confirmed_recipient,
            guard,
        }
    }

    fn ensure_confirmed(&self) -> Result<(), SttError> {
        if self.confirmed_recipient.as_deref() == Some(RECIPIENT_ID) {
            return Ok(());
        }
        Err(SttError::Engine(
            "Confirm that Orbiter may send this audio to OpenAI (api.openai.com, gpt-transcribe) before the first call.".into(),
        ))
    }

    fn load_key(&self) -> Result<String, SttError> {
        match self.keys.get(KeyVendor::Openai) {
            Ok(Some(key)) if !key.trim().is_empty() => Ok(key),
            Ok(_) => Err(SttError::Engine(
                "No OpenAI API key is stored in this computer's keychain. Add your key in Settings.".into(),
            )),
            Err(err) => {
                let detail = sanitize(&err, None);
                let message = if detail.is_empty() {
                    "The OS keychain could not be read, so nothing was sent.".to_string()
                } else {
                    format!("The OS keychain could not be read, so nothing was sent: {detail}")
                };
                Err(SttError::Engine(message))
            }
        }
    }
}

impl Transcriber for OpenAiStt {
    fn transcribe(&self, samples: &[i16], cancel: &CancelToken) -> Result<String, SttError> {
        if cancel.is_cancelled() {
            return Err(SttError::Cancelled);
        }
        self.ensure_confirmed()?;
        let language = language_hint(self.language.as_deref())?;
        let wav = encode_wav(samples)?;
        if cancel.is_cancelled() {
            return Err(SttError::Cancelled);
        }
        let key = self.load_key()?;
        if cancel.is_cancelled() {
            return Err(SttError::Cancelled);
        }
        let parts = transcription_parts(wav, language.as_deref());
        // The session stops waiting after the same time and cancels the request. A shorter limit
        // here would give up on a long recording while the session was still waiting for it.
        let limit = transcribe_timeout(recorded(samples.len())).max(LEAST_LIMIT);
        let headers = vec![("authorization", format!("Bearer {key}"))];
        let reply = {
            let http = self.http.clone();
            post_cancellable(
                self.guard.clone(),
                async move { http.post_multipart(ENDPOINT, headers, parts, limit).await },
                cancel,
            )
        }
        .map_err(|err| match err {
            PostFail::PermissionChanged => {
                SttError::Engine("Audio sharing permission changed. Nothing was sent.".into())
            }
            PostFail::Cancelled => SttError::Cancelled,
            PostFail::Transport(message) => {
                SttError::Engine(transport_message(&message, Some(&key)))
            }
            PostFail::Runtime(message) => SttError::Engine(runtime_message(&message, Some(&key))),
        })?;
        if cancel.is_cancelled() {
            return Err(SttError::Cancelled);
        }
        parse_transcript(&reply, Some(&key))
    }
}

impl HostedStt for OpenAiStt {
    /// One second of silence through the same path as a real utterance. An empty
    /// transcript is success: the seam checks that OpenAI accepted the call.
    fn test_call(&self) -> Result<(), String> {
        let silence = vec![0i16; SAMPLE_RATE as usize];
        match self.transcribe(&silence, &CancelToken::new()) {
            Ok(_) | Err(SttError::NoSpeech) => Ok(()),
            Err(err) => Err(public_error(&err)),
        }
    }
}

/// Unconfirmed, so a test call stops before the keychain and before the network.
pub fn hosted() -> OpenAiStt {
    OpenAiStt::new(None, None, Arc::new(|| false))
}

pub fn test_call() -> Result<(), String> {
    hosted().test_call()
}

pub(super) fn language_hint(raw: Option<&str>) -> Result<Option<String>, SttError> {
    let Some(text) = raw.map(str::trim).filter(|text| !text.is_empty()) else {
        return Ok(None);
    };
    let ok = text.len() <= 16
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if !ok {
        return Err(SttError::Engine(
            "The speech language hint is not a language code, so nothing was sent.".into(),
        ));
    }
    Ok(Some(text.to_string()))
}

/// 16 kHz mono PCM as a WAV file. Built in a `Vec`; nothing is written to disk.
pub(super) fn encode_wav(samples: &[i16]) -> Result<Vec<u8>, SttError> {
    if samples.is_empty() {
        return Err(SttError::NoSpeech);
    }
    if samples.len() > MAX_SAMPLES {
        return Err(SttError::Engine(format!(
            "Hosted speech recognition accepts at most {MAX_SECONDS} seconds of audio."
        )));
    }
    let data_len = samples.len() * 2;
    let mut wav = Vec::with_capacity(HEADER_BYTES + data_len);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_len as u32).to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    wav.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(data_len as u32).to_le_bytes());
    for sample in samples {
        wav.extend_from_slice(&sample.to_le_bytes());
    }
    Ok(wav)
}

fn transcription_parts(wav: Vec<u8>, language: Option<&str>) -> Vec<MultipartPart> {
    let mut parts = vec![
        MultipartPart {
            name: "file".into(),
            filename: Some("audio.wav".into()),
            mime: Some("audio/wav".into()),
            bytes: wav,
        },
        MultipartPart {
            name: "model".into(),
            filename: None,
            mime: None,
            bytes: MODEL.as_bytes().to_vec(),
        },
        MultipartPart {
            name: "response_format".into(),
            filename: None,
            mime: None,
            bytes: b"json".to_vec(),
        },
    ];
    // gpt-transcribe takes `languages`, not the singular `language` field.
    if let Some(language) = language {
        parts.push(MultipartPart {
            name: "languages[]".into(),
            filename: None,
            mime: None,
            bytes: language.as_bytes().to_vec(),
        });
    }
    parts
}

pub(super) enum PostFail {
    PermissionChanged,
    Cancelled,
    Transport(String),
    Runtime(String),
}

pub(super) fn post_cancellable(
    guard: super::UploadGuard,
    request: impl std::future::Future<Output = Result<HttpReply, String>> + Send + 'static,
    cancel: &CancelToken,
) -> Result<HttpReply, PostFail> {
    if cancel.is_cancelled() {
        return Err(PostFail::Cancelled);
    }
    let cancel_bg = cancel.clone();
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("orbiter-hosted-stt".into())
        .spawn(move || {
            let result = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Err(err) => Err(PostFail::Runtime(format!(
                    "Hosted speech recognition could not start: {err}"
                ))),
                Ok(runtime) => runtime.block_on(async move {
                    if !guard() {
                        return Err(PostFail::PermissionChanged);
                    }
                    tokio::select! {
                        biased;
                        _ = until_cancelled(&cancel_bg) => Err(PostFail::Cancelled),
                        reply = request => {
                            reply.map_err(PostFail::Transport)
                        }
                    }
                }),
            };
            let _ = tx.send(result);
        })
        .map_err(|err| {
            PostFail::Runtime(format!("Hosted speech recognition could not start: {err}"))
        })?;

    loop {
        if cancel.is_cancelled() {
            return Err(PostFail::Cancelled);
        }
        match rx.recv_timeout(Duration::from_millis(20)) {
            Ok(result) => return result,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err(PostFail::Runtime(
                    "Hosted speech recognition stopped before the provider answered.".into(),
                ));
            }
        }
    }
}

async fn until_cancelled(cancel: &CancelToken) {
    while !cancel.is_cancelled() {
        tokio::time::sleep(Duration::from_millis(15)).await;
    }
}

fn parse_transcript(reply: &HttpReply, secret: Option<&str>) -> Result<String, SttError> {
    if reply.body.len() > MAX_REPLY_BYTES {
        return Err(SttError::Engine(
            "OpenAI speech recognition returned a response that was too large.".into(),
        ));
    }
    let value: serde_json::Value = match serde_json::from_slice(&reply.body) {
        Ok(value) => value,
        Err(_) if (200..300).contains(&reply.status) => {
            return Err(SttError::Engine(
                "OpenAI speech recognition answered without a readable transcript.".into(),
            ));
        }
        Err(_) => {
            return Err(SttError::Engine(format!(
                "OpenAI speech recognition failed (HTTP {}).",
                reply.status
            )));
        }
    };
    if !(200..300).contains(&reply.status) {
        let detail = value
            .pointer("/error/message")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let detail = sanitize(detail, secret);
        let message = if detail.is_empty() {
            format!("OpenAI speech recognition failed (HTTP {}).", reply.status)
        } else {
            format!(
                "OpenAI speech recognition failed (HTTP {}): {detail}",
                reply.status
            )
        };
        return Err(SttError::Engine(message));
    }
    // A missing or non-string `text` is an unreadable reply, not silence.
    // `test_call` treats `NoSpeech` as a successful round trip.
    let Some(text) = value.get("text").and_then(|v| v.as_str()) else {
        return Err(SttError::Engine(
            "OpenAI speech recognition answered without a readable transcript.".into(),
        ));
    };
    let text = text.trim();
    if text.is_empty() {
        return Err(SttError::NoSpeech);
    }
    Ok(text.to_string())
}

fn transport_message(detail: &str, secret: Option<&str>) -> String {
    let detail = sanitize(detail, secret);
    if detail.is_empty() {
        "OpenAI speech recognition could not be reached.".into()
    } else {
        format!("OpenAI speech recognition could not be reached: {detail}")
    }
}

fn runtime_message(detail: &str, secret: Option<&str>) -> String {
    let detail = sanitize(detail, secret);
    if detail.is_empty() {
        "Hosted speech recognition could not start.".into()
    } else {
        detail
    }
}

pub(super) fn public_error(err: &SttError) -> String {
    match err {
        SttError::Cancelled => "The transcription was cancelled.".into(),
        SttError::NoSpeech => "No speech was recognised.".into(),
        SttError::Missing(message) | SttError::Engine(message) => {
            let clean = sanitize(message, None);
            if clean.is_empty() {
                "Hosted speech recognition failed.".into()
            } else {
                clean
            }
        }
    }
}

/// Drops key material, bearer tokens, and header names. What remains is plain text.
fn sanitize(detail: &str, secret: Option<&str>) -> String {
    let mut text = detail.replace(['\r', '\n', '\0'], " ");
    if let Some(secret) = secret.map(str::trim).filter(|secret| !secret.is_empty()) {
        while text.contains(secret) {
            text = text.replace(secret, " ");
        }
    }
    let mut kept = Vec::new();
    for word in text.split_whitespace() {
        let lower = word.to_ascii_lowercase();
        let tokenish = word.len() > 24
            && word
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '=' | '/'));
        if lower.contains("authorization")
            || lower.contains("api-key")
            || lower.contains("api_key")
            || lower.starts_with("bearer")
            || lower.starts_with("sk-")
            || tokenish
        {
            continue;
        }
        let trimmed = word.trim_matches(|c: char| matches!(c, '"' | '\'' | ',' | ';' | '(' | ')'));
        if trimmed.is_empty() {
            continue;
        }
        kept.push(trimmed);
    }
    let collapsed = kept.join(" ");
    let lower = collapsed.to_ascii_lowercase();
    if lower.contains("bearer")
        || lower.contains("authorization")
        || lower.contains("api-key")
        || lower.contains("api_key")
        || lower.contains("sk-")
    {
        return String::new();
    }
    collapsed.chars().take(180).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model_clients::{HttpReply, KeyVendor, MultipartPart};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Condvar, Mutex};
    use std::time::Instant;

    const SECRET: &str = "sk-test-orbiter-do-not-leak";
    const ENV_SECRET: &str = "sk-env-orbiter-must-not-be-sent";

    struct Sent {
        url: String,
        headers: Vec<(&'static str, String)>,
        parts: Vec<MultipartPart>,
        limit: Duration,
    }

    #[derive(Clone)]
    enum Script {
        Json {
            status: u16,
            body: Vec<u8>,
        },
        Fail(String),
        /// An upload and reply that take this long, without the test waiting for them.
        Takes(Duration),
        Hang,
    }

    struct MockHttp {
        sent: Mutex<Vec<Sent>>,
        json_posts: AtomicUsize,
        script: Mutex<Script>,
        hang_started: Arc<(Mutex<bool>, Condvar)>,
        dropped_early: Arc<AtomicBool>,
    }

    struct EarlyDrop(Arc<AtomicBool>, Arc<AtomicBool>);

    impl Drop for EarlyDrop {
        fn drop(&mut self) {
            if !self.1.load(Ordering::SeqCst) {
                self.0.store(true, Ordering::SeqCst);
            }
        }
    }

    impl MockHttp {
        fn new(script: Script) -> Arc<Self> {
            Arc::new(Self {
                sent: Mutex::new(Vec::new()),
                json_posts: AtomicUsize::new(0),
                script: Mutex::new(script),
                hang_started: Arc::new((Mutex::new(false), Condvar::new())),
                dropped_early: Arc::new(AtomicBool::new(false)),
            })
        }

        fn sent(&self) -> Vec<Sent> {
            self.sent.lock().expect("sent").drain(..).collect()
        }
    }

    impl Http for MockHttp {
        fn post_json<'a>(
            &'a self,
            _url: &'a str,
            _headers: Vec<(&'static str, String)>,
            _body: serde_json::Value,
        ) -> model_clients::BoxFuture<'a, Result<HttpReply, String>> {
            self.json_posts.fetch_add(1, Ordering::SeqCst);
            Box::pin(async { Err("json post is not transcription".into()) })
        }

        fn post_multipart<'a>(
            &'a self,
            url: &'a str,
            headers: Vec<(&'static str, String)>,
            parts: Vec<MultipartPart>,
            limit: Duration,
        ) -> model_clients::BoxFuture<'a, Result<HttpReply, String>> {
            self.sent.lock().expect("sent").push(Sent {
                url: url.to_string(),
                headers,
                parts,
                limit,
            });
            let script = self.script.lock().expect("script").clone();
            let started = self.hang_started.clone();
            let dropped = self.dropped_early.clone();
            Box::pin(async move {
                match script {
                    Script::Json { status, body } => Ok(HttpReply { status, body }),
                    Script::Fail(message) => Err(message),
                    Script::Takes(time) if time > limit => Err("operation timed out".into()),
                    Script::Takes(_) => Ok(HttpReply {
                        status: 200,
                        body: br#"{"text":"all of it"}"#.to_vec(),
                    }),
                    Script::Hang => {
                        {
                            let (flag, wake) = &*started;
                            *flag.lock().expect("hang") = true;
                            wake.notify_all();
                        }
                        let finished = Arc::new(AtomicBool::new(false));
                        let _guard = EarlyDrop(dropped, finished.clone());
                        tokio::time::sleep(Duration::from_secs(5)).await;
                        finished.store(true, Ordering::SeqCst);
                        Err("request was not cancelled".into())
                    }
                }
            })
        }
    }

    struct MockKeys {
        value: Mutex<Result<Option<String>, String>>,
        reads: AtomicUsize,
        vendors: Mutex<Vec<KeyVendor>>,
    }

    impl MockKeys {
        fn new(value: Result<Option<String>, String>) -> Arc<Self> {
            Arc::new(Self {
                value: Mutex::new(value),
                reads: AtomicUsize::new(0),
                vendors: Mutex::new(Vec::new()),
            })
        }
    }

    impl KeyStore for MockKeys {
        fn get(&self, vendor: KeyVendor) -> Result<Option<String>, String> {
            self.reads.fetch_add(1, Ordering::SeqCst);
            self.vendors.lock().expect("vendors").push(vendor);
            self.value.lock().expect("key").clone()
        }
    }

    fn json_ok(text: &str) -> Script {
        Script::Json {
            status: 200,
            body: serde_json::json!({ "text": text }).to_string().into_bytes(),
        }
    }

    fn ready(
        http: Arc<MockHttp>,
        keys: Arc<MockKeys>,
        language: Option<&str>,
        confirmed: bool,
    ) -> OpenAiStt {
        OpenAiStt::with_edges(
            http,
            keys,
            language.map(str::to_string),
            confirmed.then(|| RECIPIENT_ID.to_string()),
            Arc::new(|| true),
        )
    }

    fn part<'a>(sent: &'a Sent, name: &str) -> &'a MultipartPart {
        sent.parts
            .iter()
            .find(|part| part.name == name)
            .unwrap_or_else(|| panic!("missing part {name}"))
    }

    fn part_text(sent: &Sent, name: &str) -> String {
        String::from_utf8(part(sent, name).bytes.clone()).expect("utf8 part")
    }

    fn engine(err: SttError) -> String {
        match err {
            SttError::Engine(message) => message,
            other => panic!("expected engine error, got {other:?}"),
        }
    }

    fn assert_no_secret(message: &str) {
        let lower = message.to_ascii_lowercase();
        assert!(!message.contains(SECRET), "secret leaked");
        assert!(!message.contains(ENV_SECRET), "env secret leaked");
        assert!(!lower.contains("bearer"), "bearer leaked");
        assert!(!lower.contains("authorization"), "header leaked");
        assert!(!lower.contains("sk-"), "key prefix leaked");
    }

    fn assert_model(sent: &Sent) {
        assert_eq!(sent.url, ENDPOINT);
        assert_eq!(part_text(sent, "model"), MODEL);
        assert_eq!(MODEL, "gpt-transcribe");
        assert_eq!(part_text(sent, "response_format"), "json");
        for part in &sent.parts {
            let text = String::from_utf8_lossy(&part.bytes);
            assert!(
                !text.contains("whisper") && !text.contains("gpt-4o"),
                "forbidden model in {}",
                part.name
            );
            assert_ne!(part.name, "language");
        }
        let auth: Vec<_> = sent
            .headers
            .iter()
            .filter(|(name, _)| *name == "authorization")
            .collect();
        assert_eq!(auth.len(), 1);
        assert_eq!(auth[0].1, format!("Bearer {SECRET}"));
        assert!(!auth[0].1.contains(ENV_SECRET));
    }

    #[test]
    fn wav_header_and_payload_are_16khz_mono_pcm() {
        std::env::set_var("OPENAI_API_KEY", ENV_SECRET);
        let http = MockHttp::new(json_ok("find the robot"));
        let keys = MockKeys::new(Ok(Some(SECRET.into())));
        let stt = ready(http.clone(), keys.clone(), Some("en"), true);
        let samples = [0i16, 1, -1, 32767, -32768];
        let text = stt
            .transcribe(&samples, &CancelToken::new())
            .expect("transcript");
        std::env::remove_var("OPENAI_API_KEY");

        assert_eq!(text, "find the robot");
        assert_eq!(http.json_posts.load(Ordering::SeqCst), 0);
        assert_eq!(keys.reads.load(Ordering::SeqCst), 1);
        assert_eq!(
            keys.vendors.lock().expect("vendors").as_slice(),
            &[KeyVendor::Openai]
        );
        let sent = http.sent();
        assert_eq!(sent.len(), 1);
        assert_model(&sent[0]);
        assert_eq!(part_text(&sent[0], "languages[]"), "en");
        let file = part(&sent[0], "file");
        assert_eq!(file.filename.as_deref(), Some("audio.wav"));
        assert_eq!(file.mime.as_deref(), Some("audio/wav"));
        let wav = &file.bytes;
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[12..16], b"fmt ");
        assert_eq!(u32_le(wav, 16), 16);
        assert_eq!(u16_le(wav, 20), 1);
        assert_eq!(u16_le(wav, 22), 1);
        assert_eq!(u32_le(wav, 24), 16_000);
        assert_eq!(u32_le(wav, 28), 32_000);
        assert_eq!(u16_le(wav, 32), 2);
        assert_eq!(u16_le(wav, 34), 16);
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(u32_le(wav, 40), 10);
        assert_eq!(u32_le(wav, 4), 36 + 10);
        assert_eq!(
            &wav[44..],
            &[0, 0, 1, 0, 0xff, 0xff, 0xff, 0x7f, 0x00, 0x80]
        );
    }

    #[test]
    fn language_hint_is_omitted_when_unset() {
        let http = MockHttp::new(json_ok("hello"));
        let keys = MockKeys::new(Ok(Some(SECRET.into())));
        let stt = ready(http.clone(), keys, None, true);
        stt.transcribe(&[7, 8], &CancelToken::new()).unwrap();
        let sent = http.sent();
        assert!(sent[0].parts.iter().all(|part| part.name != "languages[]"));
        assert_eq!(part_text(&sent[0], "model"), "gpt-transcribe");
    }

    #[test]
    fn withdrawn_sharing_prevents_openai_multipart_upload() {
        let http = MockHttp::new(json_ok("unused"));
        let keys = MockKeys::new(Ok(Some(SECRET.into())));
        let mut stt = ready(http.clone(), keys, None, true);
        stt.guard = Arc::new(|| false);
        let error = stt.transcribe(&[1, 2], &CancelToken::new()).unwrap_err();
        assert!(engine(error).contains("permission changed"));
        assert!(http.sent().is_empty());
    }

    #[test]
    fn locked_capture_limit_rejects_only_over_120_seconds() {
        let http = MockHttp::new(json_ok("too long"));
        let keys = MockKeys::new(Ok(Some(SECRET.into())));
        let stt = ready(http.clone(), keys.clone(), Some("en"), true);
        let exactly = vec![0i16; SAMPLE_RATE as usize * 120];
        assert_eq!(
            stt.transcribe(&exactly, &CancelToken::new())
                .expect("120 seconds is allowed"),
            "too long"
        );
        assert_eq!(http.sent().len(), 1);

        let over = vec![0i16; SAMPLE_RATE as usize * 120 + 1];
        let err = stt.transcribe(&over, &CancelToken::new()).unwrap_err();
        assert_eq!(
            engine(err),
            "Hosted speech recognition accepts at most 120 seconds of audio."
        );
        assert!(http.sent().is_empty());
        assert_eq!(keys.reads.load(Ordering::SeqCst), 1);
        assert_eq!(http.json_posts.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn unconfirmed_recipient_sends_nothing() {
        for confirmed in [
            None,
            Some("local:moonshine"),
            Some("key:openai:api.openai.com:whisper-1"),
            Some("key:openai:api.openai.com:gpt-4o-transcribe"),
        ] {
            let http = MockHttp::new(json_ok("nope"));
            let keys = MockKeys::new(Ok(Some(SECRET.into())));
            let stt = OpenAiStt::with_edges(
                http.clone(),
                keys.clone(),
                Some("en".into()),
                confirmed.map(str::to_string),
                Arc::new(|| true),
            );
            let err = stt.transcribe(&[1, 2, 3], &CancelToken::new()).unwrap_err();
            let message = engine(err);
            assert!(message.contains("Confirm"));
            assert!(message.contains("gpt-transcribe"));
            assert_no_secret(&message);
            assert!(http.sent().is_empty());
            assert_eq!(keys.reads.load(Ordering::SeqCst), 0);
            assert_eq!(http.json_posts.load(Ordering::SeqCst), 0);
        }
    }

    #[test]
    fn missing_key_stops_without_http_even_if_env_is_set() {
        std::env::set_var("OPENAI_API_KEY", ENV_SECRET);
        std::env::set_var("ANTHROPIC_API_KEY", ENV_SECRET);
        let http = MockHttp::new(json_ok("should not run"));
        let keys = MockKeys::new(Ok(None));
        let stt = ready(http.clone(), keys.clone(), Some("en"), true);
        let message = engine(stt.transcribe(&[1, 2], &CancelToken::new()).unwrap_err());
        std::env::remove_var("OPENAI_API_KEY");
        std::env::remove_var("ANTHROPIC_API_KEY");

        assert!(message.contains("No OpenAI API key"));
        assert!(message.contains("keychain"));
        assert_no_secret(&message);
        assert!(http.sent().is_empty());
        assert_eq!(http.json_posts.load(Ordering::SeqCst), 0);
        assert_eq!(keys.reads.load(Ordering::SeqCst), 1);
        assert_eq!(
            keys.vendors.lock().expect("vendors").as_slice(),
            &[KeyVendor::Openai]
        );
    }

    #[test]
    fn blank_key_is_the_same_as_a_missing_key() {
        let http = MockHttp::new(json_ok("nope"));
        let keys = MockKeys::new(Ok(Some("   ".into())));
        let stt = ready(http.clone(), keys, None, true);
        let message = engine(stt.transcribe(&[1], &CancelToken::new()).unwrap_err());
        assert!(message.contains("No OpenAI API key"));
        assert!(http.sent().is_empty());
    }

    #[test]
    fn keychain_error_is_sanitized_and_does_not_send() {
        let http = MockHttp::new(json_ok("nope"));
        let keys = MockKeys::new(Err(format!(
            "keychain locked authorization: Bearer {SECRET}"
        )));
        let stt = ready(http.clone(), keys, None, true);
        let message = engine(stt.transcribe(&[1, 2], &CancelToken::new()).unwrap_err());
        assert!(message.contains("keychain"));
        assert_no_secret(&message);
        assert!(http.sent().is_empty());
    }

    #[test]
    fn http_error_is_sanitized_and_does_not_retry() {
        let body = serde_json::json!({
            "error": {
                "message": format!("Incorrect API key {SECRET} authorization: Bearer {SECRET}")
            }
        })
        .to_string()
        .into_bytes();
        let http = MockHttp::new(Script::Json { status: 401, body });
        let keys = MockKeys::new(Ok(Some(SECRET.into())));
        let stt = ready(http.clone(), keys, Some("en"), true);
        let message = engine(stt.transcribe(&[3, 4], &CancelToken::new()).unwrap_err());
        assert!(message.contains("HTTP 401"));
        assert!(message.contains("Incorrect API key"));
        assert_no_secret(&message);
        assert_eq!(http.sent().len(), 1);
        assert_eq!(http.json_posts.load(Ordering::SeqCst), 0);

        let http = MockHttp::new(Script::Fail(format!(
            "connection reset authorization: Bearer {SECRET} {ENV_SECRET}"
        )));
        let keys = MockKeys::new(Ok(Some(SECRET.into())));
        let stt = ready(http.clone(), keys, None, true);
        let message = engine(stt.transcribe(&[3, 4], &CancelToken::new()).unwrap_err());
        assert!(message.contains("could not be reached"));
        assert!(message.contains("connection reset"));
        assert_no_secret(&message);
        assert_eq!(http.sent().len(), 1);
    }

    #[test]
    fn cancel_before_start_reads_no_key_and_sends_nothing() {
        let http = MockHttp::new(json_ok("late"));
        let keys = MockKeys::new(Ok(Some(SECRET.into())));
        let stt = ready(http.clone(), keys.clone(), Some("en"), true);
        let cancel = CancelToken::new();
        cancel.cancel();
        let err = stt.transcribe(&[1, 2, 3, 4], &cancel).unwrap_err();
        assert!(matches!(err, SttError::Cancelled));
        assert!(http.sent().is_empty());
        assert_eq!(keys.reads.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn cancel_during_request_drops_the_call() {
        let http = MockHttp::new(Script::Hang);
        let keys = MockKeys::new(Ok(Some(SECRET.into())));
        let stt = ready(http.clone(), keys, None, true);
        let cancel = CancelToken::new();
        let cancel_worker = cancel.clone();
        let worker = std::thread::spawn(move || stt.transcribe(&[9, 9, 9, 9], &cancel_worker));
        let (flag, wake) = &*http.hang_started;
        let guard = flag.lock().expect("hang");
        let (guard, _) = wake
            .wait_timeout_while(guard, Duration::from_secs(2), |started| !*started)
            .expect("wait");
        assert!(*guard, "request never started");
        drop(guard);
        let started = Instant::now();
        cancel.cancel();
        let err = worker.join().expect("worker");
        assert!(started.elapsed() < Duration::from_secs(1));
        assert!(matches!(err, Err(SttError::Cancelled)));
        let deadline = Instant::now() + Duration::from_secs(2);
        while !http.dropped_early.load(Ordering::SeqCst) {
            assert!(Instant::now() < deadline, "request future was not dropped");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(http.sent().len(), 1);
        assert_eq!(http.json_posts.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn a_long_recording_may_upload_for_longer_than_other_requests() {
        let upload = |seconds: usize, takes: u64| {
            let http = MockHttp::new(Script::Takes(Duration::from_secs(takes)));
            let stt = ready(
                http.clone(),
                MockKeys::new(Ok(Some(SECRET.into()))),
                None,
                true,
            );
            let samples = vec![0i16; SAMPLE_RATE as usize * seconds];
            let text = stt.transcribe(&samples, &CancelToken::new());
            (text, http.sent()[0].limit)
        };
        assert_eq!(
            upload(60, 25),
            (Ok("all of it".into()), Duration::from_secs(68))
        );
        // Still bounded: past what the session waits for, it is given up on.
        assert!(matches!(upload(60, 69).0, Err(SttError::Engine(_))));
        assert!(matches!(upload(2, 25).0, Err(SttError::Engine(_))));
    }

    #[test]
    fn the_test_call_keeps_the_short_limit() {
        let http = MockHttp::new(Script::Takes(Duration::from_secs(25)));
        let stt = ready(
            http.clone(),
            MockKeys::new(Ok(Some(SECRET.into()))),
            None,
            true,
        );
        assert!(stt.test_call().is_err());
        assert_eq!(http.sent()[0].limit, Duration::from_secs(21));
    }

    #[test]
    fn hosted_stt_test_call_sends_one_second_of_silence() {
        let http = MockHttp::new(Script::Json {
            status: 200,
            body: br#"{"text":""}"#.to_vec(),
        });
        let keys = MockKeys::new(Ok(Some(SECRET.into())));
        let stt = ready(http.clone(), keys, Some("fr"), true);
        stt.test_call().expect("silence seam");
        let sent = http.sent();
        assert_eq!(sent.len(), 1);
        assert_model(&sent[0]);
        assert_eq!(part_text(&sent[0], "languages[]"), "fr");
        let wav = &part(&sent[0], "file").bytes;
        assert_eq!(wav.len(), HEADER_BYTES + SAMPLE_RATE as usize * 2);
        assert!(wav[HEADER_BYTES..].iter().all(|byte| *byte == 0));
        assert_eq!(u32_le(wav, 24), SAMPLE_RATE);
        assert_eq!(u16_le(wav, 22), 1);
    }

    #[test]
    fn production_test_call_refuses_until_the_recipient_is_confirmed() {
        let message = test_call().expect_err("unconfirmed");
        assert!(message.contains("Confirm"));
        assert!(message.contains("gpt-transcribe"));
        assert_no_secret(&message);
    }

    #[test]
    fn unconfigured_hosted_stub_still_refuses() {
        let message = super::super::UnconfiguredHostedStt.test_call().unwrap_err();
        assert_eq!(message, "Not available in this build yet.");
    }

    #[test]
    fn hosted_test_call_reports_a_plain_error() {
        let http = MockHttp::new(json_ok("unused"));
        let keys = MockKeys::new(Ok(None));
        let stt = ready(http.clone(), keys, None, true);
        let message = stt.test_call().unwrap_err();
        assert!(message.contains("No OpenAI API key"));
        assert_no_secret(&message);
        assert!(http.sent().is_empty());

        let unconfirmed = OpenAiStt::with_edges(
            MockHttp::new(json_ok("unused")),
            MockKeys::new(Ok(Some(SECRET.into()))),
            None,
            None,
            Arc::new(|| true),
        );
        let message = unconfirmed.test_call().unwrap_err();
        assert!(message.contains("Confirm"));
        assert_no_secret(&message);
    }

    #[test]
    fn invalid_language_and_non_json_do_not_fall_back() {
        let http = MockHttp::new(json_ok("nope"));
        let keys = MockKeys::new(Ok(Some(SECRET.into())));
        let stt = ready(http.clone(), keys, Some("en;drop"), true);
        let message = engine(stt.transcribe(&[1], &CancelToken::new()).unwrap_err());
        assert!(message.contains("language"));
        assert!(http.sent().is_empty());

        let http = MockHttp::new(Script::Json {
            status: 200,
            body: b"not-json".to_vec(),
        });
        let keys = MockKeys::new(Ok(Some(SECRET.into())));
        let stt = ready(http.clone(), keys, None, true);
        let message = engine(stt.transcribe(&[1, 2], &CancelToken::new()).unwrap_err());
        assert!(message.contains("readable transcript"));
        assert_no_secret(&message);
        assert_eq!(http.sent().len(), 1);
        assert_eq!(http.json_posts.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn whitespace_transcript_is_no_speech() {
        let http = MockHttp::new(json_ok("   "));
        let keys = MockKeys::new(Ok(Some(SECRET.into())));
        let stt = ready(http, keys, None, true);
        let err = stt.transcribe(&[1], &CancelToken::new()).unwrap_err();
        assert!(matches!(err, SttError::NoSpeech));
    }

    #[test]
    fn missing_or_non_string_text_is_not_silence() {
        for body in [b"{}".as_slice(), br#"{"text":null}"#] {
            let http = MockHttp::new(Script::Json {
                status: 200,
                body: body.to_vec(),
            });
            let keys = MockKeys::new(Ok(Some(SECRET.into())));
            let stt = ready(http.clone(), keys, None, true);
            let message = engine(stt.transcribe(&[1, 2], &CancelToken::new()).unwrap_err());
            assert!(message.contains("readable transcript"));
            assert_eq!(http.json_posts.load(Ordering::SeqCst), 0);

            let seam = ready(
                MockHttp::new(Script::Json {
                    status: 200,
                    body: body.to_vec(),
                }),
                MockKeys::new(Ok(Some(SECRET.into()))),
                None,
                true,
            );
            let message = seam.test_call().unwrap_err();
            assert!(message.contains("readable transcript"));
            assert_no_secret(&message);
        }
    }

    fn u16_le(bytes: &[u8], at: usize) -> u16 {
        u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap())
    }

    fn u32_le(bytes: &[u8], at: usize) -> u32 {
        u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
    }
}
