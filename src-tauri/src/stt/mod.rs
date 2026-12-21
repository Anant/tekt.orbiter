//! Speech-to-text seam for Phase 1A. `voice::Transcriber` (`&[i16]`) is the only
//! trait. This module does not add another. `select_transcriber` returns exactly
//! the engine named in settings. A missing model, a disabled `stt-local` build,
//! a missing key, or an unconfirmed recipient fails loudly and is never replaced
//! with another engine.

pub mod commands;
pub mod models;
pub mod openai;
pub mod openrouter;
pub mod sherpa;

use crate::session::CancelToken;
use crate::voice::{SttError, Transcriber};
use crate::voice_settings::{SttEngine, SttSettings, STT_OPENAI_RECIPIENT};
use std::path::Path;
use std::sync::Arc;

/// Same failure the voice host already uses when no engine is installed.
pub struct UnconfiguredStt;

impl Transcriber for UnconfiguredStt {
    fn transcribe(&self, _: &[i16], cancel: &CancelToken) -> Result<String, SttError> {
        cancel.check().map_err(|_| SttError::Cancelled)?;
        Err(SttError::Missing(
            "speech recognition is not installed yet".into(),
        ))
    }
}

/// A chosen engine that cannot run. The message says which one, and nothing else is tried.
pub struct ReportedMissing {
    message: String,
}

impl Transcriber for ReportedMissing {
    fn transcribe(&self, _: &[i16], cancel: &CancelToken) -> Result<String, SttError> {
        cancel.check().map_err(|_| SttError::Cancelled)?;
        Err(SttError::Missing(self.message.clone()))
    }
}

fn missing(message: impl Into<String>) -> Arc<dyn Transcriber> {
    Arc::new(ReportedMissing {
        message: message.into(),
    })
}

/// Pick exactly the engine named in settings. `models_root` is `<app data>/models/stt`.
/// Local never becomes OpenAI, and OpenAI never becomes local.
pub fn select_transcriber(settings: &SttSettings, models_root: &Path) -> Arc<dyn Transcriber> {
    match settings.engine {
        SttEngine::None => Arc::new(UnconfiguredStt),
        SttEngine::Local => select_local(settings, models_root),
        SttEngine::OpenAi => Arc::new(select_openai(settings)),
        SttEngine::OpenRouter => Arc::new(openrouter::OpenRouterStt::new(settings)),
    }
}

fn select_local(settings: &SttSettings, models_root: &Path) -> Arc<dyn Transcriber> {
    let id = settings.local_model.as_str();
    #[cfg(not(feature = "stt-local"))]
    {
        let _ = models_root;
        return missing(format!(
            "speech model {id} is not installed: this build does not include local speech recognition"
        ));
    }
    #[cfg(feature = "stt-local")]
    match models::installed_dir(models_root, id) {
        Ok(Some(dir)) => Arc::new(sherpa::SherpaStt::new(dir)),
        Ok(None) => missing(format!("speech model {id} is not installed")),
        Err(message) => missing(message),
    }
}

/// Hosted OpenAI. The key is read later, only from the OS keychain, and only when
/// the saved confirmation is the speech-to-text recipient. Anything else refuses
/// before the keychain and before the network.
fn select_openai(settings: &SttSettings) -> openai::OpenAiStt {
    let confirmed = if settings.confirmed_recipient.as_deref() == Some(STT_OPENAI_RECIPIENT) {
        Some(openai::RECIPIENT_ID.to_string())
    } else {
        None
    };
    let language = {
        let text = settings.language.trim();
        if text.is_empty() {
            None
        } else {
            Some(text.to_string())
        }
    };
    openai::OpenAiStt::new(language, confirmed)
}

pub fn select_hosted(settings: &SttSettings) -> Box<dyn HostedStt> {
    match settings.engine {
        SttEngine::OpenAi => Box::new(select_openai(settings)),
        SttEngine::OpenRouter => Box::new(openrouter::OpenRouterStt::new(settings)),
        SttEngine::Local | SttEngine::None => Box::new(UnconfiguredHostedStt),
    }
}

/// Test hosted speech recognition with one second of silence.
pub trait HostedStt: Send + Sync {
    fn test_call(&self) -> Result<(), String>;
}

pub struct UnconfiguredHostedStt;

impl HostedStt for UnconfiguredHostedStt {
    fn test_call(&self) -> Result<(), String> {
        Err("Not available in this build yet.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voice_settings::SttSettings;

    #[test]
    fn select_transcriber_does_not_invent_an_engine() {
        let root = std::env::temp_dir().join(format!("orbit-stt-select-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();

        let missing = select_transcriber(&SttSettings::default(), &root);
        let err = missing
            .transcribe(&[0; 16], &CancelToken::default())
            .unwrap_err();
        assert!(matches!(err, SttError::Missing(_)));

        let local = select_transcriber(
            &SttSettings {
                engine: SttEngine::Local,
                ..SttSettings::default()
            },
            &root,
        );
        let err = local
            .transcribe(&[1; 16], &CancelToken::default())
            .unwrap_err();
        match err {
            SttError::Missing(message) => {
                assert!(message.contains("moonshine-tiny-en"), "{message}");
                assert!(!message.to_lowercase().contains("openai"), "{message}");
            }
            other => panic!("local without a model was not Missing: {other:?}"),
        }

        let hosted = select_transcriber(
            &SttSettings {
                engine: SttEngine::OpenAi,
                ..SttSettings::default()
            },
            &root,
        );
        let err = hosted
            .transcribe(&[1; 16], &CancelToken::default())
            .unwrap_err();
        match err {
            SttError::Engine(message) => {
                assert!(message.contains("OpenAI"), "{message}");
                assert!(!message.to_lowercase().contains("sherpa"), "{message}");
                assert!(!message.to_lowercase().contains("moonshine"), "{message}");
            }
            other => panic!("unconfirmed OpenAI was not a clear error: {other:?}"),
        }

        let dir = root.join("moonshine-tiny-en");
        std::fs::create_dir_all(&dir).unwrap();
        for name in [
            "encoder_model.ort",
            "decoder_model_merged.ort",
            "tokens.txt",
        ] {
            std::fs::write(dir.join(name), b"not a model").unwrap();
        }
        let ready = select_transcriber(
            &SttSettings {
                engine: SttEngine::Local,
                local_model: "moonshine-tiny-en".into(),
                ..SttSettings::default()
            },
            &root,
        );
        let err = ready
            .transcribe(&[0; 8], &CancelToken::default())
            .unwrap_err();
        if sherpa::feature_enabled() {
            assert!(
                matches!(err, SttError::NoSpeech),
                "installed local silence was not NoSpeech: {err:?}"
            );
        } else {
            assert!(
                matches!(err, SttError::Missing(_)),
                "a build without stt-local substituted another engine: {err:?}"
            );
        }
        let _ = std::fs::remove_dir_all(&root);
    }
}
