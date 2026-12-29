//! Voice, STT and model-picker settings (#210, #216, #284).
//!
//! Everything is off until the user turns it on. A missing or unknown field stays off.
//! There is no silent fallback from one STT engine to another, or from one model path
//! to another: an invalid selection becomes `None`, not a substitute.

use crate::model_clients::{self, KeyVendor, ModelPath, Selection};
use crate::os::capture::normalize_app_id;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::{SystemTime, UNIX_EPOCH};

pub const CONSENT_VERSION: u32 = 1;
pub const DEFAULT_LOCAL_MODEL: &str = "moonshine-tiny-en";
pub const DEFAULT_LANGUAGE: &str = "en";
pub const VOICE_SETTINGS_KEY: &str = "voice";
pub const MODEL_SETTINGS_KEY: &str = "models";
/// Hosted STT recipient the user must confirm before a test or a live OpenAI call.
pub const STT_OPENAI_RECIPIENT: &str = "stt:openai:api.openai.com";
const MAX_GUIDE_EXCLUDED: usize = 100;
const LOCAL_MODELS: &[&str] = &["moonshine-tiny-en", "parakeet-tdt-0.6b"];
const SECRET_FIELDS: &[&str] = &[
    "api_key",
    "apikey",
    "apiKey",
    "key",
    "token",
    "secret",
    "password",
    "OPENAI_API_KEY",
    "ANTHROPIC_API_KEY",
    "OPENROUTER_API_KEY",
];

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
    #[serde(rename = "openrouter")]
    OpenRouter,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SttSettings {
    pub engine: SttEngine,
    #[serde(default = "default_router_model")]
    pub openrouter_model: String,
    pub local_model: String,
    pub language: String,
    pub confirmed_recipient: Option<String>,
}

pub const ROUTER_MODELS: &[&str] = &[
    "openai/gpt-transcribe",
    "elevenlabs/scribe-v3",
    "x-ai/grok-stt-2.0",
    "google/gemini-3.5-transcribe",
    "deepgram/nova-3",
];
fn default_router_model() -> String {
    ROUTER_MODELS[0].into()
}

impl SttSettings {
    pub fn router_recipient(&self) -> String {
        format!("stt:openrouter:openrouter.ai:{}", self.openrouter_model)
    }
}

impl Default for SttSettings {
    fn default() -> Self {
        Self {
            engine: SttEngine::None,
            openrouter_model: default_router_model(),
            local_model: DEFAULT_LOCAL_MODEL.into(),
            language: DEFAULT_LANGUAGE.into(),
            confirmed_recipient: None,
        }
    }
}

/// The input the user picked. The name is kept so it can be named while it is unplugged.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Microphone {
    pub id: String,
    pub name: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct VoiceSettings {
    pub enabled: bool,
    pub consent: Option<ConsentRecord>,
    pub dictation: bool,
    pub guide: bool,
    /// Apps the user never lets Guide look at. The built-in list applies whatever is here.
    #[serde(default)]
    pub guide_excluded: Vec<String>,
    /// `None` is the system default.
    #[serde(default)]
    pub microphone: Option<Microphone>,
    pub stt: SttSettings,
}

impl Default for VoiceSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            consent: None,
            dictation: false,
            guide: false,
            guide_excluded: Vec::new(),
            microphone: None,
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
        Some("openrouter") => SttEngine::OpenRouter,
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
    let model = obj.and_then(|o| o.get("openrouter_model"));
    let valid = model.is_none_or(|v| v.as_str().is_some_and(|id| ROUTER_MODELS.contains(&id)));
    let mut stt = SttSettings {
        openrouter_model: model
            .and_then(Value::as_str)
            .filter(|_| valid)
            .unwrap_or(ROUTER_MODELS[0])
            .into(),
        engine: sanitize_engine(obj.and_then(|o| o.get("engine"))),
        local_model: sanitize_local_model(obj.and_then(|o| o.get("local_model"))),
        language: sanitize_language(obj.and_then(|o| o.get("language"))),
        confirmed_recipient: kept_text(obj.and_then(|o| o.get("confirmed_recipient")), 200),
    };
    if stt.engine == SttEngine::OpenRouter
        && (!valid || stt.confirmed_recipient.as_ref() != Some(&stt.router_recipient()))
    {
        stt.confirmed_recipient = None;
    }
    stt
}

/// Every entry has to name an app. A rule that matches nothing would look like protection.
fn guide_excluded(raw: Option<&Value>) -> Result<Vec<String>, String> {
    let Some(raw) = raw else {
        return Ok(Vec::new());
    };
    let entries = raw
        .as_array()
        .ok_or("The apps Guide and Drive never touch are not a list.")?;
    if entries.len() > MAX_GUIDE_EXCLUDED {
        return Err(format!(
            "Guide and Drive can keep up to {MAX_GUIDE_EXCLUDED} apps they never touch."
        ));
    }
    let mut kept: Vec<String> = Vec::new();
    for entry in entries {
        let name = kept_text(Some(entry), 260)
            .filter(|name| !normalize_app_id(name).is_empty())
            .ok_or("Write the app's name, such as outlook.exe.")?;
        if !kept
            .iter()
            .any(|known| normalize_app_id(known) == normalize_app_id(&name))
        {
            kept.push(name);
        }
    }
    Ok(kept)
}

fn sanitize_microphone(raw: Option<&Value>) -> Option<Microphone> {
    let obj = as_object(raw)?;
    let id = kept_text(obj.get("id"), 512)?;
    let name = kept_text(obj.get("name"), 512).unwrap_or_else(|| id.clone());
    Some(Microphone { id, name })
}

pub fn sanitize_voice(raw: Option<&Value>) -> VoiceSettings {
    let obj = as_object(raw);
    let excluded = guide_excluded(obj.and_then(|o| o.get("guide_excluded")));
    VoiceSettings {
        enabled: flag(obj.and_then(|o| o.get("enabled"))),
        consent: sanitize_consent(obj.and_then(|o| o.get("consent"))),
        dictation: flag(obj.and_then(|o| o.get("dictation"))),
        // A list that cannot be read turns Guide off. It does not become an empty list.
        guide: excluded.is_ok() && flag(obj.and_then(|o| o.get("guide"))),
        guide_excluded: excluded.unwrap_or_default(),
        microphone: sanitize_microphone(obj.and_then(|o| o.get("microphone"))),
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

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|since| since.as_millis() as u64)
        .unwrap_or(0)
}

pub fn consent_is_current(consent: &Option<ConsentRecord>) -> bool {
    consent
        .as_ref()
        .is_some_and(|c| c.version == CONSENT_VERSION && c.at > 0)
}

/// What opens the microphone. Guide is not here: it has its own switch, and it asks before every
/// picture (principle 8).
fn features_need_consent(voice: &VoiceSettings) -> bool {
    voice.enabled || voice.dictation || voice.stt.engine != SttEngine::None
}

/// Guide is vision only. A signed-in CLI cannot take a screen, and we do not substitute
/// another path when that selection is refused.
pub fn refuse_guide_cli(selection: &Selection) -> Result<(), String> {
    if matches!(selection.path, ModelPath::SignedInCli { .. }) {
        return Err(
            "Guide does not use a signed-in CLI. Choose a local vision model or your own API key."
                .into(),
        );
    }
    Ok(())
}

fn walk_secrets(value: &Value) -> Result<(), String> {
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                if SECRET_FIELDS
                    .iter()
                    .any(|name| key.eq_ignore_ascii_case(name))
                {
                    return Err(format!(
                        "API keys are not stored in settings ({key}). Put the key in the OS keychain."
                    ));
                }
                walk_secrets(child)?;
            }
            Ok(())
        }
        Value::Array(items) => {
            for item in items {
                walk_secrets(item)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

pub fn reject_secrets(raw: &Value) -> Result<(), String> {
    walk_secrets(raw)
}

fn read_setting(conn: &Connection, key: &str) -> Result<Option<Value>, String> {
    crate::store::migrate(conn)?;
    let raw: Option<String> = conn
        .query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| {
            row.get(0)
        })
        .optional()
        .map_err(|e| e.to_string())?;
    Ok(raw.and_then(|raw| serde_json::from_str(&raw).ok()))
}

fn write_setting(conn: &Connection, key: &str, value: &Value) -> Result<(), String> {
    crate::store::migrate(conn)?;
    conn.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value.to_string()],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn keep_matching_confirmation(selection: &mut Option<Selection>) {
    let Some(sel) = selection.as_mut() else {
        return;
    };
    match model_clients::recipient(sel) {
        Ok(recipient) if sel.confirmed_recipient.as_deref() == Some(recipient.id.as_str()) => {}
        _ => sel.confirmed_recipient = None,
    }
}

pub fn load_voice(conn: &Connection) -> Result<VoiceSettings, String> {
    let mut voice = sanitize_voice(read_setting(conn, VOICE_SETTINGS_KEY)?.as_ref());
    if !consent_is_current(&voice.consent) {
        voice.consent = None;
    }
    if voice.stt.engine == SttEngine::OpenAi
        && voice.stt.confirmed_recipient.as_deref() != Some(STT_OPENAI_RECIPIENT)
    {
        voice.stt.confirmed_recipient = None;
    }
    Ok(voice)
}

/// The user's excluded apps, or why the stored list cannot be used. `load_voice` answers a bad list
/// with an empty one and Guide off, which is no answer for Drive: it has no switch to turn off.
pub fn excluded_apps(conn: &Connection) -> Result<Vec<String>, String> {
    let stored = read_setting(conn, VOICE_SETTINGS_KEY)?;
    guide_excluded(as_object(stored.as_ref()).and_then(|voice| voice.get("guide_excluded")))
}

pub fn load_models(conn: &Connection) -> Result<ModelSettings, String> {
    let mut models = sanitize_models(read_setting(conn, MODEL_SETTINGS_KEY)?.as_ref());
    keep_matching_confirmation(&mut models.intent);
    keep_matching_confirmation(&mut models.guide);
    Ok(models)
}

/// Persist voice settings. Consent is copied from the stored native record; the window
/// cannot grant it by writing a consent object. API keys are refused, never stored.
pub fn save_voice(conn: &Connection, raw: &Value) -> Result<VoiceSettings, String> {
    reject_secrets(raw)?;
    if let Some(model) = raw.pointer("/stt/openrouter_model") {
        if !model.as_str().is_some_and(|id| ROUTER_MODELS.contains(&id)) {
            return Err("Unsupported OpenRouter speech recognition model.".into());
        }
    }
    let current = load_voice(conn)?;
    let mut next = sanitize_voice(Some(raw));
    next.consent = current.consent.clone();
    // A window that does not send the list has not seen it, and must not empty it.
    next.guide_excluded = match raw.get("guide_excluded") {
        Some(list) => guide_excluded(Some(list))?,
        None => current.guide_excluded.clone(),
    };
    next.microphone = match raw.get("microphone") {
        Some(Value::Null) => None,
        Some(picked) => {
            Some(sanitize_microphone(Some(picked)).ok_or("That microphone could not be saved.")?)
        }
        None => current.microphone.clone(),
    };
    if features_need_consent(&next) && !consent_is_current(&next.consent) {
        return Err("Voice needs your consent before it can be turned on.".into());
    }
    if next.stt.engine == SttEngine::OpenAi
        && next.stt.confirmed_recipient.as_deref() != Some(STT_OPENAI_RECIPIENT)
    {
        next.stt.confirmed_recipient = None;
    }
    if let Some(models) = raw.get("models") {
        save_models(conn, models)?;
    }
    let value = serde_json::to_value(&next).map_err(|e| e.to_string())?;
    write_setting(conn, VOICE_SETTINGS_KEY, &value)?;
    Ok(next)
}

pub fn save_models(conn: &Connection, raw: &Value) -> Result<ModelSettings, String> {
    reject_secrets(raw)?;
    if let Some(guide) = raw.get("guide") {
        if let Some(selection) = sanitize_selection(Some(guide)) {
            refuse_guide_cli(&selection)?;
        } else if guide
            .get("path")
            .and_then(|path| path.get("kind"))
            .and_then(Value::as_str)
            == Some("signed_in_cli")
        {
            return Err(
                "Guide does not use a signed-in CLI. Choose a local vision model or your own API key."
                    .into(),
            );
        }
    }
    let mut models = sanitize_models(Some(raw));
    keep_matching_confirmation(&mut models.intent);
    keep_matching_confirmation(&mut models.guide);
    if let Some(guide) = &models.guide {
        refuse_guide_cli(guide)?;
    }
    let value = serde_json::to_value(&models).map_err(|e| e.to_string())?;
    write_setting(conn, MODEL_SETTINGS_KEY, &value)?;
    Ok(models)
}

/// The microphone switch. Allowing records consent and turns voice on, still with no
/// speech engine until the user picks one. Refusing clears consent and every feature that listens.
pub fn persist_microphone_choice(conn: &Connection, granted: bool) -> Result<(), String> {
    if !granted {
        set_consent(conn, false, now_ms())?;
        return Ok(());
    }
    set_consent(conn, true, now_ms())?;
    let mut voice = load_voice(conn)?;
    voice.enabled = true;
    let value = serde_json::to_value(&voice).map_err(|e| e.to_string())?;
    save_voice(conn, &value)?;
    Ok(())
}

/// The only path that may write a consent record. Granting does not turn voice on.
pub fn set_consent(conn: &Connection, granted: bool, at: u64) -> Result<VoiceSettings, String> {
    let mut voice = load_voice(conn)?;
    if granted {
        if at == 0 {
            return Err("Consent needs a timestamp.".into());
        }
        voice.consent = Some(ConsentRecord {
            version: CONSENT_VERSION,
            at,
        });
    } else {
        voice.consent = None;
        voice.enabled = false;
        voice.dictation = false;
        voice.stt.engine = SttEngine::None;
        voice.stt.confirmed_recipient = None;
    }
    let value = serde_json::to_value(&voice).map_err(|e| e.to_string())?;
    write_setting(conn, VOICE_SETTINGS_KEY, &value)?;
    Ok(voice)
}

fn selection_uses_vendor(selection: &Selection, vendor: KeyVendor) -> bool {
    matches!(&selection.path, ModelPath::OwnKey { vendor: chosen, .. } if *chosen == vendor)
        || selection.confirmed_recipient.as_deref().is_some_and(|id| {
            id.strip_prefix("key:")
                .and_then(|s| s.split_once(":"))
                .is_some_and(|(slot, _)| slot == vendor.id())
        })
}

/// Removing a key drops every confirmation that depended on it. The selection itself stays,
/// so the next call asks again instead of treating the old yes as still valid.
pub fn clear_confirmed_recipients(conn: &Connection, vendor: KeyVendor) -> Result<(), String> {
    let mut models = load_models(conn)?;
    let mut voice = load_voice(conn)?;
    let mut models_changed = false;
    for slot in [&mut models.intent, &mut models.guide] {
        if let Some(selection) = slot.as_mut() {
            if selection_uses_vendor(selection, vendor) && selection.confirmed_recipient.is_some() {
                selection.confirmed_recipient = None;
                models_changed = true;
            }
        }
    }
    let mut voice_changed = false;
    if (vendor == KeyVendor::Openrouter
        && (voice.stt.engine == SttEngine::OpenRouter
            || voice
                .stt
                .confirmed_recipient
                .as_deref()
                .is_some_and(|id| id.starts_with("stt:openrouter:"))))
        || (vendor == KeyVendor::Openai
            && (voice.stt.engine == SttEngine::OpenAi
                || voice.stt.confirmed_recipient.as_deref() == Some(STT_OPENAI_RECIPIENT)))
    {
        voice_changed = voice.stt.confirmed_recipient.take().is_some();
    }
    if models_changed {
        let value = serde_json::to_value(&models).map_err(|e| e.to_string())?;
        write_setting(conn, MODEL_SETTINGS_KEY, &value)?;
    }
    if voice_changed {
        let value = serde_json::to_value(&voice).map_err(|e| e.to_string())?;
        write_setting(conn, VOICE_SETTINGS_KEY, &value)?;
    }
    Ok(())
}

/// Delete the key, then clear confirmations that named that vendor. A failed delete
/// leaves confirmations alone, because the key was not removed.
pub fn forget_vendor_key(
    conn: &Connection,
    vendor: KeyVendor,
    delete: impl FnOnce(KeyVendor) -> Result<(), String>,
) -> Result<(), String> {
    delete(vendor)?;
    clear_confirmed_recipients(conn, vendor)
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

    fn memory() -> rusqlite::Connection {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE workspace (id INTEGER PRIMARY KEY, json TEXT NOT NULL);")
            .unwrap();
        crate::store::migrate(&conn).unwrap();
        conn
    }

    #[test]
    fn enabling_voice_without_native_consent_is_refused() {
        let conn = memory();
        let err = save_voice(
            &conn,
            &json!({
                "enabled": true,
                "consent": { "version": 1, "at": 1_700_000_000_000u64 },
                "dictation": true,
                "stt": { "engine": "openai" }
            }),
        )
        .unwrap_err();
        assert!(err.contains("consent"), "{err}");
        assert_eq!(load_voice(&conn).unwrap(), VoiceSettings::default());
    }

    /// Principle 8: the microphone's consent is not Guide's.
    #[test]
    fn guide_turns_on_and_stays_on_without_the_microphone() {
        let conn = memory();
        assert!(save_voice(&conn, &json!({ "guide": true })).unwrap().guide);
        let err = save_voice(&conn, &json!({ "guide": true, "dictation": true })).unwrap_err();
        assert!(err.contains("consent"), "{err}");
        for granted in [false, true, false] {
            assert!(set_consent(&conn, granted, 1).unwrap().guide);
            persist_microphone_choice(&conn, granted).unwrap();
            assert!(load_voice(&conn).unwrap().guide);
        }
        assert!(!save_voice(&conn, &json!({ "guide": false })).unwrap().guide);
    }

    #[test]
    fn the_apps_guide_never_looks_at_are_kept_checked_and_never_lost() {
        let conn = memory();
        let apps = json!([" outlook.exe ", r"C:\Office\OUTLOOK.EXE", "Bank"]);
        let saved = save_voice(&conn, &json!({ "guide": true, "guide_excluded": apps })).unwrap();
        assert_eq!(saved.guide_excluded, ["outlook.exe", "Bank"]);
        // A window that does not send the list, and a revoked microphone, both leave it alone.
        save_voice(&conn, &json!({ "guide": true })).unwrap();
        set_consent(&conn, false, 1).unwrap();
        assert_eq!(
            load_voice(&conn).unwrap().guide_excluded,
            ["outlook.exe", "Bank"]
        );
        for bad in [
            json!("outlook.exe"),
            json!([" "]),
            json!(["C:\\"]),
            json!([7]),
            json!(vec!["x"; MAX_GUIDE_EXCLUDED + 1]),
        ] {
            assert!(save_voice(&conn, &json!({ "guide_excluded": bad })).is_err());
            // Stored by something else, it turns Guide off rather than excluding nothing.
            assert!(!sanitize_voice(Some(&json!({ "guide": true, "guide_excluded": bad }))).guide);
            // Drive is told, so it does not start on the built-in list alone.
            let other = memory();
            let stored = json!({ "guide_excluded": bad });
            write_setting(&other, VOICE_SETTINGS_KEY, &stored).unwrap();
            assert!(excluded_apps(&other).is_err());
        }
        assert_eq!(excluded_apps(&conn).unwrap(), ["outlook.exe", "Bank"]);
        assert!(excluded_apps(&memory()).unwrap().is_empty());
        assert_eq!(load_voice(&conn).unwrap().guide_excluded.len(), 2);
        save_voice(&conn, &json!({ "guide_excluded": [] })).unwrap();
        assert!(load_voice(&conn).unwrap().guide_excluded.is_empty());
    }

    #[test]
    fn a_picked_microphone_needs_no_consent_and_is_kept_until_another_is_picked() {
        let conn = memory();
        let usb = json!({ "id": "wasapi:{0.0.1}.{usb}", "name": "USB microphone" });
        let saved = save_voice(&conn, &json!({ "microphone": usb })).unwrap();
        assert!(saved.consent.is_none() && !saved.enabled);
        // A window that has not seen the choice, and a revoked consent, both leave it alone.
        save_voice(&conn, &json!({ "dictation": false })).unwrap();
        set_consent(&conn, false, 1).unwrap();
        assert_eq!(
            serde_json::to_value(load_voice(&conn).unwrap().microphone).unwrap(),
            usb
        );
        for bad in [json!("usb"), json!({}), json!({ "id": " " }), json!(7)] {
            assert!(save_voice(&conn, &json!({ "microphone": bad })).is_err());
        }
        assert!(load_voice(&conn).unwrap().microphone.is_some());
        save_voice(&conn, &json!({ "microphone": null })).unwrap();
        assert!(load_voice(&conn).unwrap().microphone.is_none());
    }

    #[test]
    fn consent_is_granted_only_by_set_consent_and_does_not_turn_voice_on() {
        let conn = memory();
        let granted = set_consent(&conn, true, 1_700_000_000_000).unwrap();
        assert!(consent_is_current(&granted.consent));
        assert!(!granted.enabled);
        let saved = save_voice(
            &conn,
            &json!({
                "enabled": true,
                "consent": { "version": 99, "at": 1 },
                "dictation": true,
                "stt": { "engine": "local", "local_model": "moonshine-tiny-en", "language": "en" }
            }),
        )
        .unwrap();
        assert_eq!(saved.consent.unwrap().version, CONSENT_VERSION);
        assert!(saved.enabled);
        assert_eq!(saved.stt.engine, SttEngine::Local);
        let revoked = set_consent(&conn, false, 1).unwrap();
        assert!(revoked.consent.is_none());
        assert!(!revoked.enabled);
        assert!(!revoked.dictation);
        assert_eq!(revoked.stt.engine, SttEngine::None);
    }

    #[test]
    fn api_keys_are_refused_from_settings_and_env_is_not_read() {
        let conn = memory();
        std::env::set_var("OPENAI_API_KEY", "sk-from-environment");
        std::env::set_var("ANTHROPIC_API_KEY", "sk-ant-from-environment");
        std::env::set_var("OPENROUTER_API_KEY", "sk-or-from-environment");
        let err = save_voice(
            &conn,
            &json!({
                "enabled": false,
                "api_key": "sk-pasted",
                "OPENAI_API_KEY": "sk-from-environment"
            }),
        )
        .unwrap_err();
        std::env::remove_var("OPENAI_API_KEY");
        std::env::remove_var("ANTHROPIC_API_KEY");
        std::env::remove_var("OPENROUTER_API_KEY");
        assert!(err.contains("keychain"), "{err}");
        let stored: Option<String> = conn
            .query_row(
                "SELECT value FROM settings WHERE key = 'voice'",
                [],
                |row| row.get(0),
            )
            .optional()
            .unwrap();
        assert!(stored.is_none());
    }

    #[test]
    fn guide_signed_in_cli_is_refused_and_not_rewritten() {
        let conn = memory();
        let err = save_models(
            &conn,
            &json!({
                "intent": own_key(),
                "guide": {
                    "path": { "kind": "signed_in_cli", "provider": "claude-code" },
                    "billing": "subscription"
                }
            }),
        )
        .unwrap_err();
        assert!(err.contains("signed-in CLI"), "{err}");
        assert!(load_models(&conn).unwrap().guide.is_none());
        assert!(load_models(&conn).unwrap().intent.is_none());
    }

    fn confirmed_own_key(vendor: KeyVendor, model: &str) -> Selection {
        let mut selection = Selection {
            path: ModelPath::OwnKey {
                vendor,
                model: model.into(),
            },
            billing: Billing::OwnApiKey,
            confirmed_recipient: None,
        };
        selection.confirmed_recipient = Some(model_clients::recipient(&selection).unwrap().id);
        selection
    }

    #[test]
    fn deleting_a_key_clears_only_that_vendors_confirmations() {
        let conn = memory();
        let openai = confirmed_own_key(KeyVendor::Openai, "gpt-4.1-mini");
        let anthropic = confirmed_own_key(KeyVendor::Anthropic, "claude-haiku");
        save_models(
            &conn,
            &serde_json::to_value(ModelSettings {
                intent: Some(openai),
                guide: Some(anthropic.clone()),
            })
            .unwrap(),
        )
        .unwrap();
        set_consent(&conn, true, 1).unwrap();
        save_voice(
            &conn,
            &json!({
                "enabled": true,
                "stt": {
                    "engine": "openai",
                    "confirmed_recipient": STT_OPENAI_RECIPIENT
                }
            }),
        )
        .unwrap();
        let mut deleted = Vec::new();
        forget_vendor_key(&conn, KeyVendor::Openai, |vendor| {
            deleted.push(vendor);
            Ok(())
        })
        .unwrap();
        assert_eq!(deleted, vec![KeyVendor::Openai]);
        let models = load_models(&conn).unwrap();
        assert!(models.intent.unwrap().confirmed_recipient.is_none());
        assert_eq!(
            models.guide.unwrap().confirmed_recipient,
            anthropic.confirmed_recipient
        );
        assert!(load_voice(&conn).unwrap().stt.confirmed_recipient.is_none());
        let err = forget_vendor_key(&conn, KeyVendor::Anthropic, |_| {
            Err("The OS keychain refused the delete: locked".into())
        })
        .unwrap_err();
        assert!(err.contains("keychain"), "{err}");
        assert!(load_models(&conn)
            .unwrap()
            .guide
            .unwrap()
            .confirmed_recipient
            .is_some());
    }

    #[test]
    fn a_window_save_does_not_replace_voice_or_models() {
        let conn = memory();
        set_consent(&conn, true, 5).unwrap();
        save_voice(
            &conn,
            &json!({
                "enabled": true,
                "dictation": true,
                "stt": { "engine": "local", "local_model": "parakeet-tdt-0.6b" }
            }),
        )
        .unwrap();
        save_models(&conn, &json!({ "intent": null, "guide": null })).unwrap();
        crate::store::save_window(
            &conn,
            &json!({
                "items": [],
                "settings": {
                    "robot": false,
                    "voice": { "enabled": false, "stt": { "engine": "openai" } },
                    "models": {
                        "intent": {
                            "path": { "kind": "own_key", "vendor": "openai", "model": "gpt-4o" },
                            "billing": "own_api_key"
                        }
                    }
                }
            }),
            &[],
        )
        .unwrap();
        let voice = load_voice(&conn).unwrap();
        assert!(voice.enabled);
        assert!(voice.dictation);
        assert_eq!(voice.stt.engine, SttEngine::Local);
        assert_eq!(voice.stt.local_model, "parakeet-tdt-0.6b");
        assert!(load_models(&conn).unwrap().intent.is_none());
        let settings = crate::store::load_settings(&conn).unwrap();
        assert_eq!(settings["robot"], false);
    }

    #[test]
    fn allowing_the_microphone_turns_voice_on_without_picking_an_engine() {
        let conn = memory();
        persist_microphone_choice(&conn, true).unwrap();
        let voice = load_voice(&conn).unwrap();
        assert!(voice.enabled);
        assert!(consent_is_current(&voice.consent));
        assert_eq!(voice.stt.engine, SttEngine::None);
        assert!(!voice.dictation);
        persist_microphone_choice(&conn, false).unwrap();
        let voice = load_voice(&conn).unwrap();
        assert!(!voice.enabled);
        assert!(voice.consent.is_none());
        assert_eq!(voice.stt.engine, SttEngine::None);
    }

    #[test]
    fn router_speech_requires_consent_valid_model_and_vendor_specific_confirmation() {
        let conn = memory();
        let mut raw = json!({"stt":{"engine":"openrouter","confirmed_recipient":"stt:openrouter:openrouter.ai:openai/gpt-transcribe"}});
        assert!(save_voice(&conn, &raw).is_err());
        set_consent(&conn, true, 1).unwrap();
        let saved = save_voice(&conn, &raw).unwrap();
        assert_eq!(saved.stt.openrouter_model, "openai/gpt-transcribe");
        clear_confirmed_recipients(&conn, KeyVendor::Openai).unwrap();
        assert!(load_voice(&conn).unwrap().stt.confirmed_recipient.is_some());
        clear_confirmed_recipients(&conn, KeyVendor::Openrouter).unwrap();
        assert!(load_voice(&conn).unwrap().stt.confirmed_recipient.is_none());
        raw["stt"]["openrouter_model"] = json!("elevenlabs/scribe-v3");
        assert!(save_voice(&conn, &raw)
            .unwrap()
            .stt
            .confirmed_recipient
            .is_none());
        for id in ["openai/gpt-transcribe:online", "bad id", "openai/whisper-1"] {
            raw["stt"]["openrouter_model"] = json!(id);
            assert!(save_voice(&conn, &raw).is_err());
        }
    }

    #[test]
    fn new_vendor_confirmations_are_scoped_to_exact_keychain_slots() {
        for (vendor, host) in [
            (KeyVendor::OpenaiResponses, "api.openai.com"),
            (KeyVendor::DeepseekChat, "api.deepseek.com"),
        ] {
            let id = format!("key:{}:{host}:example", vendor.id());
            let mut selection = sanitize_selection(Some(&json!({
                "path":{"kind":"own_key","vendor":vendor.id(),"model":"example"},
                "billing":"own_api_key","confirmed_recipient":id
            })));
            keep_matching_confirmation(&mut selection);
            let sel = selection.as_mut().unwrap();
            assert_eq!(sel.confirmed_recipient.as_ref(), Some(&id));
            assert!(selection_uses_vendor(sel, vendor));
            assert!(!selection_uses_vendor(sel, KeyVendor::Openai));
            sel.confirmed_recipient = Some("key:openai:api.openai.com:example".into());
            keep_matching_confirmation(&mut selection);
            assert!(selection.unwrap().confirmed_recipient.is_none());
        }
    }
}
