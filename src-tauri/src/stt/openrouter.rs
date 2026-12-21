//! OpenRouter transcription uses only the saved key and confirmed model.
use super::{
    openai::{
        encode_wav, language_hint, post_cancellable, public_error, PostFail, MAX_REPLY_BYTES,
    },
    HostedStt,
};
use crate::{
    model_clients::{self, Http, KeyStore, KeyVendor},
    session::CancelToken,
    voice::{SttError, Transcriber},
    voice_settings::{SttEngine, SttSettings, ROUTER_MODELS},
};
use base64::{engine::general_purpose::STANDARD, Engine};
use std::sync::Arc;

const ENDPOINT: &str = "https://openrouter.ai/api/v1/audio/transcriptions";

pub struct OpenRouterStt {
    pub(crate) guard: super::UploadGuard,
    pub(crate) settings: SttSettings,
    pub(crate) http: Arc<dyn Http>,
    pub(crate) keys: Arc<dyn KeyStore>,
}

impl OpenRouterStt {
    pub fn new(settings: &SttSettings, guard: super::UploadGuard) -> Self {
        Self {
            settings: settings.clone(),
            guard,
            http: Arc::new(model_clients::ReqwestHttp),
            keys: Arc::new(model_clients::OsKeychain),
        }
    }
}

impl Transcriber for OpenRouterStt {
    fn transcribe(&self, samples: &[i16], cancel: &CancelToken) -> Result<String, SttError> {
        cancel.check().map_err(|_| SttError::Cancelled)?;
        let stt = &self.settings;
        if stt.engine != SttEngine::OpenRouter
            || !ROUTER_MODELS.contains(&stt.openrouter_model.as_str())
        {
            return Err(SttError::Engine(
                "Unsupported OpenRouter speech recognition model.".into(),
            ));
        }
        if stt.confirmed_recipient.as_ref() != Some(&stt.router_recipient()) {
            return Err(SttError::Engine(format!(
                "Confirm audio sharing with OpenRouter (openrouter.ai -> {}) first.",
                stt.openrouter_model
            )));
        }
        let language = language_hint(Some(&stt.language))?;
        let mut body = serde_json::json!({
            "model": stt.openrouter_model,
            "input_audio": {"data": STANDARD.encode(encode_wav(samples)?), "format": "wav"}
        });
        if let Some(language) = language {
            body["language"] = language.into();
        }
        cancel.check().map_err(|_| SttError::Cancelled)?;
        let key = self
            .keys
            .get(KeyVendor::Openrouter)
            .map_err(|_| SttError::Engine("Could not read the OS keychain.".into()))?
            .filter(|key| !key.trim().is_empty())
            .ok_or_else(|| SttError::Engine("Add your OpenRouter key in AI Models.".into()))?;
        let http = self.http.clone();
        let headers = vec![("authorization", format!("Bearer {key}"))];
        let reply = post_cancellable(
            self.guard.clone(),
            async move { http.post_json(ENDPOINT, headers, body).await },
            cancel,
        )
        .map_err(|err| match err {
            PostFail::PermissionChanged => {
                SttError::Engine("Audio sharing permission changed. Nothing was sent.".into())
            }
            PostFail::Cancelled => SttError::Cancelled,
            PostFail::Transport(_) => {
                SttError::Engine("Could not reach OpenRouter or the request timed out.".into())
            }
            PostFail::Runtime(_) => {
                SttError::Engine("Could not start OpenRouter transcription.".into())
            }
        })?;
        cancel.check().map_err(|_| SttError::Cancelled)?;
        let reason = match reply.status {
            200..=299 => None,
            401 | 403 => Some("authentication failed"),
            402 => Some("insufficient credits"),
            429 => Some("quota or rate limit reached"),
            500..=599 => Some("service unavailable"),
            _ => Some("request rejected"),
        };
        if let Some(reason) = reason {
            return Err(SttError::Engine(format!(
                "OpenRouter {reason} (HTTP {}).",
                reply.status
            )));
        }
        if reply.body.len() > MAX_REPLY_BYTES {
            return Err(SttError::Engine("OpenRouter response too large.".into()));
        }
        #[derive(serde::Deserialize)]
        struct Transcript {
            text: String,
        }
        let transcript: Transcript = serde_json::from_slice(&reply.body)
            .map_err(|_| SttError::Engine("Invalid OpenRouter transcription response.".into()))?;
        match transcript.text.trim() {
            "" => Err(SttError::NoSpeech),
            text => Ok(text.into()),
        }
    }
}

impl HostedStt for OpenRouterStt {
    fn test_call(&self) -> Result<(), String> {
        match self.transcribe(&model_clients::stt_test_silence(), &CancelToken::default()) {
            Ok(_) | Err(SttError::NoSpeech) => Ok(()),
            Err(err) => Err(public_error(&err)),
        }
    }
}
