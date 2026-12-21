//! Speech-to-text seam for Phase 1A. `voice::Transcriber` (`&[i16]`) is the only
//! trait. This module does not add another. `select_transcriber` currently returns
//! the missing/unconfigured engine: a chosen engine that is not ready fails loudly
//! and is never replaced with another engine.

pub mod commands;
pub mod models;
pub mod openai;
pub mod sherpa;

use crate::session::CancelToken;
use crate::voice::{SttError, Transcriber};
use crate::voice_settings::{SttEngine, SttSettings};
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

/// Pick exactly the engine named in settings. L0 has no engine wired, so every
/// choice, including `None`, returns the unconfigured transcriber. It does not
/// fall through from local to hosted or the reverse.
pub fn select_transcriber(settings: &SttSettings) -> Arc<dyn Transcriber> {
    match settings.engine {
        SttEngine::None | SttEngine::Local | SttEngine::OpenAi => Arc::new(UnconfiguredStt),
    }
}

/// Seam for the hosted STT test call (`model_test` / OpenAI `gpt-transcribe`).
/// Lane C3 implements the request. L0 refuses rather than calling a provider.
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
        let missing = select_transcriber(&SttSettings::default());
        let err = missing
            .transcribe(&[0; 16], &CancelToken::default())
            .unwrap_err();
        assert!(matches!(err, SttError::Missing(_)));

        let local = select_transcriber(&SttSettings {
            engine: SttEngine::Local,
            ..SttSettings::default()
        });
        assert!(matches!(
            local.transcribe(&[0; 16], &CancelToken::default()),
            Err(SttError::Missing(_))
        ));

        let hosted = select_transcriber(&SttSettings {
            engine: SttEngine::OpenAi,
            ..SttSettings::default()
        });
        assert!(matches!(
            hosted.transcribe(&[0; 16], &CancelToken::default()),
            Err(SttError::Missing(_))
        ));
    }
}
