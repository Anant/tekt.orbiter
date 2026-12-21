//! Voice, STT and model-picker settings (#210, #216, #284).
//!
//! Everything is off until the user turns it on. A missing or unknown field stays off.
//! There is no silent fallback from one STT engine to another, or from one model path
//! to another: an invalid selection becomes `None`, not a substitute.

use crate::model_clients::{self, Selection};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const CONSENT_VERSION: u32 = 1;
pub const DEFAULT_LOCAL_MODEL: &str = "moonshine-tiny-en";
pub const DEFAULT_LANGUAGE: &str = "en";
const LOCAL_MODELS: &[&str] = &["moonshine-tiny-en", "parakeet-tdt-0.6b"];

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ConsentRecord {
    pub version: u32,
    /// Unix time in milliseconds when the user accepted this consent version.
    pub at: u64,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum SttEngine {
    #[default]
    None,
    Local,
    #[serde(rename = "openai")]
    OpenAi,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SttSettings {
    pub engine: SttEngine,
    pub local_model: String,
    pub language: String,
    pub confirmed_recipient: Option<String>,
}

impl Default for SttSettings {
    fn default() -> Self {
        Self {
            engine: SttEngine::None,
            local_model: DEFAULT_LOCAL_MODEL.into(),
            language: DEFAULT_LANGUAGE.into(),
            confirmed_recipient: None,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct VoiceSettings {
    pub enabled: bool,
    pub consent: Option<ConsentRecord>,
    pub dictation: bool,
    pub guide: bool,
    pub stt: SttSettings,
}

impl Default for VoiceSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            consent: None,
            dictation: false,
            guide: false,
            stt: SttSettings::default(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
pub struct ModelSettings {
    pub intent: Option<Selection>,
    pub guide: Option<Selection>,
}

fn as_object(raw: Option<&Value>) -> Option<&serde_json::Map<String, Value>> {
    raw.and_then(Value::as_object)
}

fn flag(raw: Option<&Value>) -> bool {
    raw.and_then(Value::as_bool) == Some(true)
}

fn kept_text(raw: Option<&Value>, max: usize) -> Option<String> {
    let text = raw.and_then(Value::as_str)?.trim();
    if text.is_empty() || text.len() > max {
        return None;
    }
    if text.chars().any(|c| c.is_control()) {
        return None;
    }
    Some(text.to_string())
}

pub fn sanitize_consent(raw: Option<&Value>) -> Option<ConsentRecord> {
    let obj = as_object(raw)?;
    let version = obj.get("version").and_then(Value::as_u64)?;
    let at = obj.get("at").and_then(Value::as_u64)?;
    if version == 0 || version > u32::MAX as u64 || at == 0 {
        return None;
    }
    Some(ConsentRecord {
        version: version as u32,
        at,
    })
}

pub fn sanitize_engine(raw: Option<&Value>) -> SttEngine {
    match raw.and_then(Value::as_str) {
        Some("local") => SttEngine::Local,
        Some("openai") => SttEngine::OpenAi,
        _ => SttEngine::None,
    }
}

pub fn sanitize_local_model(raw: Option<&Value>) -> String {
    match raw.and_then(Value::as_str) {
        Some(id) if LOCAL_MODELS.contains(&id) => id.to_string(),
        _ => DEFAULT_LOCAL_MODEL.into(),
    }
}

pub fn sanitize_language(raw: Option<&Value>) -> String {
    match kept_text(raw, 16) {
        Some(text)
            if text
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') =>
        {
            text
        }
        _ => DEFAULT_LANGUAGE.into(),
    }
}

pub fn sanitize_stt(raw: Option<&Value>) -> SttSettings {
    let obj = as_object(raw);
    SttSettings {
        engine: sanitize_engine(obj.and_then(|o| o.get("engine"))),
        local_model: sanitize_local_model(obj.and_then(|o| o.get("local_model"))),
        language: sanitize_language(obj.and_then(|o| o.get("language"))),
        confirmed_recipient: kept_text(obj.and_then(|o| o.get("confirmed_recipient")), 200),
    }
}

pub fn sanitize_voice(raw: Option<&Value>) -> VoiceSettings {
    let obj = as_object(raw);
    VoiceSettings {
        enabled: flag(obj.and_then(|o| o.get("enabled"))),
        consent: sanitize_consent(obj.and_then(|o| o.get("consent"))),
        dictation: flag(obj.and_then(|o| o.get("dictation"))),
        guide: flag(obj.and_then(|o| o.get("guide"))),
        stt: sanitize_stt(obj.and_then(|o| o.get("stt"))),
    }
}

/// Keep a selection only when path and billing agree. An invalid value is dropped,
/// never replaced with another path or billing source.
pub fn sanitize_selection(raw: Option<&Value>) -> Option<Selection> {
    let value = raw?.clone();
    if value.is_null() {
        return None;
    }
    let selection: Selection = serde_json::from_value(value).ok()?;
    model_clients::recipient(&selection).ok()?;
    Some(selection)
}

pub fn sanitize_models(raw: Option<&Value>) -> ModelSettings {
    let obj = as_object(raw);
    ModelSettings {
        intent: sanitize_selection(obj.and_then(|o| o.get("intent"))),
        guide: sanitize_selection(obj.and_then(|o| o.get("guide"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model_clients::{Billing, KeyVendor, ModelPath};
    use serde_json::json;

    #[test]
    fn defaults_are_off() {
        let voice = VoiceSettings::default();
        assert!(!voice.enabled);
        assert!(voice.consent.is_none());
        assert!(!voice.dictation);
        assert!(!voice.guide);
        assert_eq!(voice.stt.engine, SttEngine::None);
        assert_eq!(voice.stt.local_model, DEFAULT_LOCAL_MODEL);
        let models = ModelSettings::default();
        assert!(models.intent.is_none());
        assert!(models.guide.is_none());
    }

    #[test]
    fn unknown_and_missing_fields_stay_off() {
        let voice = sanitize_voice(Some(&json!({
            "enabled": "yes",
            "dictation": 1,
            "guide": "true",
            "stt": { "engine": "whisper", "local_model": "tiny.en", "language": "" }
        })));
        assert_eq!(voice, VoiceSettings::default());
        assert_eq!(sanitize_voice(None), VoiceSettings::default());
        assert_eq!(sanitize_models(Some(&json!({}))), ModelSettings::default());
    }

    #[test]
    fn kept_voice_fields_round_trip() {
        let voice = sanitize_voice(Some(&json!({
            "enabled": true,
            "consent": { "version": 1, "at": 1_700_000_000_000u64 },
            "dictation": true,
            "guide": false,
            "stt": {
                "engine": "local",
                "local_model": "parakeet-tdt-0.6b",
                "language": "en",
                "confirmed_recipient": "local:moonshine"
            }
        })));
        assert!(voice.enabled);
        assert_eq!(
            voice.consent,
            Some(ConsentRecord {
                version: 1,
                at: 1_700_000_000_000
            })
        );
        assert!(voice.dictation);
        assert!(!voice.guide);
        assert_eq!(voice.stt.engine, SttEngine::Local);
        assert_eq!(voice.stt.local_model, "parakeet-tdt-0.6b");
        assert_eq!(
            voice.stt.confirmed_recipient.as_deref(),
            Some("local:moonshine")
        );
    }

    #[test]
    fn openai_engine_is_kept_and_does_not_become_local() {
        let stt = sanitize_stt(Some(&json!({ "engine": "openai" })));
        assert_eq!(stt.engine, SttEngine::OpenAi);
        assert_eq!(sanitize_engine(Some(&json!("none"))), SttEngine::None);
    }

    #[test]
    fn invalid_consent_is_dropped() {
        assert!(sanitize_consent(Some(&json!({ "version": 0, "at": 1 }))).is_none());
        assert!(sanitize_consent(Some(&json!({ "version": 1, "at": 0 }))).is_none());
        assert!(sanitize_consent(Some(&json!({ "version": 1 }))).is_none());
    }

    fn own_key() -> Selection {
        Selection {
            path: ModelPath::OwnKey {
                vendor: KeyVendor::Openai,
                model: "gpt-4.1-mini".into(),
            },
            billing: Billing::OwnApiKey,
            confirmed_recipient: Some("openai:gpt-4.1-mini".into()),
        }
    }

    #[test]
    fn model_selection_is_kept_only_when_path_and_billing_agree() {
        let kept = sanitize_models(Some(&json!({
            "intent": own_key(),
            "guide": {
                "path": { "kind": "local_model", "endpoint": "http://127.0.0.1:11434", "api": "ollama", "model": "llava" },
                "billing": "local"
            }
        })));
        assert_eq!(
            kept.intent.as_ref().map(|s| &s.billing),
            Some(&Billing::OwnApiKey)
        );
        assert_eq!(
            kept.guide.as_ref().map(|s| &s.billing),
            Some(&Billing::Local)
        );

        let dropped = sanitize_models(Some(&json!({
            "intent": {
                "path": { "kind": "own_key", "vendor": "openai", "model": "gpt-4.1-mini" },
                "billing": "subscription"
            },
            "guide": {
                "path": { "kind": "signed_in_cli", "provider": "claude-code" },
                "billing": "own_api_key"
            }
        })));
        assert!(dropped.intent.is_none());
        assert!(dropped.guide.is_none());
    }

    #[test]
    fn a_non_loopback_local_model_is_dropped_not_rewritten() {
        let dropped = sanitize_selection(Some(&json!({
            "path": {
                "kind": "local_model",
                "endpoint": "http://example.com:11434",
                "api": "ollama",
                "model": "llava"
            },
            "billing": "local"
        })));
        assert!(dropped.is_none());
    }
}
