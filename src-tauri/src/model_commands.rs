//! Voice, model-picker and disclosure commands.
//!
//! Keys stay in the OS keychain. Settings never hold them, and `*_API_KEY` environment
//! variables are never read. A missing path, key or confirmation stops and says so;
//! nothing is retried on another engine, provider or billing source.

use crate::disclosure::{self, DisclosureLine};
use crate::model_clients::{
    self, check_guide, complete_multimodal, complete_text, list_model_catalog, list_ollama_models,
    synthetic_guide_screen, CancelToken, Edges, KeyVendor, ListedModel, ModelError, ModelErrorDto,
    MultimodalRequest, OsKeychain, ReqwestHttp, Selection, SystemCli, TextRequest, TEST_MAX_TOKENS,
};
use crate::stt::{select_hosted, HostedStt};
use crate::voice::cpal_audio::{self, CpalAudio, ListedInput};
use crate::voice_settings::{self, ModelSettings, SttEngine, VoiceSettings, STT_OPENAI_RECIPIENT};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use tauri::{Manager, State};

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct Unsupported {
    pub code: &'static str,
    pub message: &'static str,
}

pub fn unsupported() -> Unsupported {
    Unsupported {
        code: "unsupported",
        message: "Not available in this build yet.",
    }
}

fn real_edges() -> Edges<'static> {
    Edges {
        keys: &OsKeychain,
        http: &ReqwestHttp,
        cli: &SystemCli,
    }
}

pub(crate) fn load_pair(db: &crate::Database) -> Result<(VoiceSettings, ModelSettings), String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    Ok((
        voice_settings::load_voice(&conn)?,
        voice_settings::load_models(&conn)?,
    ))
}

#[tauri::command]
pub fn voice_settings_get(db: State<crate::Database>) -> Result<VoiceSettings, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    voice_settings::load_voice(&conn)
}

#[tauri::command]
pub fn voice_settings_save(
    settings: Value,
    db: State<crate::Database>,
    app: tauri::AppHandle,
) -> Result<VoiceSettings, String> {
    let saved = {
        let conn = db.0.lock().map_err(|e| e.to_string())?;
        voice_settings::save_voice(&conn, &settings)?
    };
    crate::voice_host::refresh_from_store(&app);
    Ok(saved)
}

#[tauri::command]
pub fn voice_consent_set(
    granted: bool,
    db: State<crate::Database>,
    app: tauri::AppHandle,
) -> Result<VoiceSettings, String> {
    let saved = {
        let conn = db.0.lock().map_err(|e| e.to_string())?;
        voice_settings::set_consent(&conn, granted, voice_settings::now_ms())?
    };
    crate::voice_host::refresh_from_store(&app);
    if !granted {
        if let Some(host) = app.try_state::<crate::voice_host::VoiceHost>() {
            host.set_consent(crate::voice::consent::MicConsent::Denied);
            host.disarm_kill_switch();
        }
    }
    Ok(saved)
}

/// The microphones Settings can offer. Listing opens none of them (principle 8).
#[tauri::command]
pub async fn microphones() -> Result<Vec<ListedInput>, String> {
    tauri::async_runtime::spawn_blocking(CpalAudio::pickable)
        .await
        .map_err(|e| format!("The microphones could not be listed: {e}"))?
        .map_err(|e| cpal_audio::message(&e))
}

#[derive(Serialize, Debug)]
pub struct KeyVerification {
    pub vendor: KeyVendor,
    pub verified: bool,
    pub model_count: usize,
    pub message: &'static str,
}

async fn verify_key(edges: &Edges<'_>, vendor: KeyVendor) -> KeyVerification {
    // Return only fixed messages. Transport and keychain errors may include secrets.
    let (verified, model_count, message) =
        match model_clients::verified_model_count(edges, vendor).await {
            Ok(count) => (true, count, "Verified"),
            Err(ModelError::NoKey(_)) => (false, 0, "No key saved for this provider."),
            Err(ModelError::InvalidKey) => (false, 0, "Invalid key or insufficient permissions."),
            Err(ModelError::Keychain(_)) => (false, 0, "Could not read the OS keychain."),
            Err(ModelError::BadResponse(_)) => (false, 0, "Invalid model list from provider."),
            Err(_) => (
                false,
                0,
                "Could not retrieve the model list. Try again later.",
            ),
        };
    KeyVerification {
        vendor,
        verified,
        model_count,
        message,
    }
}

#[tauri::command]
pub async fn model_verify_key(vendor: KeyVendor) -> KeyVerification {
    verify_key(&real_edges(), vendor).await
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct ModelList {
    pub vendor: String,
    pub key_present: bool,
    pub models: Vec<String>,
    /// Present only for ids whose catalog metadata named vision support.
    pub vision: BTreeMap<String, bool>,
    pub intent: Option<Selection>,
    pub guide: Option<Selection>,
}

fn catalog_list(
    vendor: &str,
    listed: Vec<ListedModel>,
    key_present: bool,
    models: &ModelSettings,
) -> ModelList {
    let mut vision = BTreeMap::new();
    let mut ids = Vec::new();
    for model in listed {
        if let Some(flag) = model.vision {
            vision.insert(model.id.clone(), flag);
        }
        ids.push(model.id);
    }
    ModelList {
        vendor: vendor.into(),
        key_present,
        models: ids,
        vision,
        intent: models.intent.clone(),
        guide: models.guide.clone(),
    }
}

fn parse_list_vendor(vendor: &str) -> Result<KeyVendor, ModelError> {
    match vendor {
        "anthropic" => Ok(KeyVendor::Anthropic),
        "openai" => Ok(KeyVendor::Openai),
        "openai-responses" => Ok(KeyVendor::OpenaiResponses),
        "deepseek-chat" => Ok(KeyVendor::DeepseekChat),
        "openrouter" => Ok(KeyVendor::Openrouter),
        other => Err(ModelError::InvalidSelection(format!(
            "Unknown model vendor {other}."
        ))),
    }
}

/// Lists one vendor's models. The window calls this only when the user clicks.
/// There is no timer and no background poll. The key comes from the OS keychain.
pub async fn run_model_list(
    edges: &Edges<'_>,
    vendor: KeyVendor,
    models: &ModelSettings,
) -> Result<ModelList, ModelError> {
    let listed = list_model_catalog(edges, vendor).await?;
    Ok(catalog_list(vendor.id(), listed, true, models))
}

pub async fn run_ollama_list(
    edges: &Edges<'_>,
    models: &ModelSettings,
) -> Result<ModelList, ModelError> {
    let listed = list_ollama_models(edges.http).await?;
    Ok(catalog_list("ollama", listed, true, models))
}

#[tauri::command]
pub async fn model_list(
    vendor: String,
    db: State<'_, crate::Database>,
) -> Result<ModelList, ModelErrorDto> {
    let models = {
        let conn =
            db.0.lock()
                .map_err(|e| ModelErrorDto::from(ModelError::Unavailable(e.to_string())))?;
        voice_settings::load_models(&conn)
            .map_err(|e| ModelErrorDto::from(ModelError::Unavailable(e)))?
    };
    if vendor == "ollama" {
        return run_ollama_list(&real_edges(), &models)
            .await
            .map_err(Into::into);
    }
    let vendor = parse_list_vendor(&vendor).map_err(ModelErrorDto::from)?;
    run_model_list(&real_edges(), vendor, &models)
        .await
        .map_err(Into::into)
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ModelTestKind {
    Intent,
    Guide,
    Stt,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct ModelTestResult {
    pub kind: String,
    pub text: String,
    pub recipient: String,
}

fn confirmed_selection(selection: &Selection) -> Result<model_clients::Recipient, ModelError> {
    let recipient = model_clients::recipient(selection)?;
    if selection.confirmed_recipient.as_deref() != Some(recipient.id.as_str()) {
        return Err(ModelError::RecipientNotConfirmed(Box::new(recipient)));
    }
    Ok(recipient)
}

fn stt_recipient(stt: &voice_settings::SttSettings) -> model_clients::Recipient {
    if stt.engine == SttEngine::OpenRouter {
        return model_clients::Recipient {
            id: stt.router_recipient(),
            name: "OpenRouter API with your key".into(),
            destination: KeyVendor::Openrouter.destination(&stt.openrouter_model),
            billing: model_clients::Billing::OwnApiKey,
            billing_note: "Billed by OpenRouter to your stored API key.".into(),
            model: Some(stt.openrouter_model.clone()),
        };
    }
    model_clients::Recipient {
        id: STT_OPENAI_RECIPIENT.into(),
        name: "OpenAI API with your key".into(),
        destination: "api.openai.com".into(),
        billing: model_clients::Billing::OwnApiKey,
        billing_note: "Billed by OpenAI to the API key you stored in this computer's keychain."
            .into(),
        model: Some("gpt-transcribe".into()),
    }
}

fn short_text(user: &str) -> TextRequest {
    // Hosted OpenAI sets response_format json_object, which is refused unless a
    // message says JSON. The prompt stays free of quotes so the CLI path accepts it.
    TextRequest {
        system: "Reply with only a JSON object.".into(),
        user: user.into(),
        timeout_ms: Some(8_000),
        max_tokens: Some(TEST_MAX_TOKENS),
    }
}

struct InFlightGuard<'a> {
    flights: &'a model_clients::InFlight,
    id: String,
}

impl Drop for InFlightGuard<'_> {
    fn drop(&mut self) {
        self.flights.end(&self.id);
    }
}

fn track_test(flights: &model_clients::InFlight, token: CancelToken) -> InFlightGuard<'_> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let id = format!("model-test-{}", NEXT.fetch_add(1, Ordering::Relaxed));
    flights.begin(id.clone(), token);
    InFlightGuard { flights, id }
}

/// One short request on the saved path. Recipient confirmation is checked first.
/// A failure returns; it is not retried and not sent down another path.
pub async fn run_model_test(
    kind: ModelTestKind,
    voice: &VoiceSettings,
    models: &ModelSettings,
    edges: &Edges<'_>,
    hosted: &dyn HostedStt,
    cancel: &CancelToken,
) -> Result<ModelTestResult, ModelError> {
    match kind {
        ModelTestKind::Intent => {
            let selection = models.intent.as_ref().ok_or_else(|| {
                ModelError::InvalidSelection("No voice-command model is selected.".into())
            })?;
            confirmed_selection(selection)?;
            let response = complete_text(
                edges,
                selection,
                &short_text("Reply with JSON {\"ok\":true}."),
                cancel,
            )
            .await?;
            Ok(ModelTestResult {
                kind: "intent".into(),
                text: response.text,
                recipient: response.recipient,
            })
        }
        ModelTestKind::Guide => {
            let selection = models.guide.as_ref().ok_or_else(|| {
                ModelError::InvalidSelection("No Guide model is selected.".into())
            })?;
            check_guide(selection)?;
            confirmed_selection(selection)?;
            let screen = synthetic_guide_screen()?;
            let request = MultimodalRequest {
                system: model_clients::GUIDE_SYSTEM_PROMPT.into(),
                user: "Describe this image.".into(),
                screen,
                timeout_ms: Some(8_000),
                max_tokens: Some(TEST_MAX_TOKENS),
            };
            let response = complete_multimodal(edges, selection, &request, cancel).await?;
            Ok(ModelTestResult {
                kind: "guide".into(),
                text: response.text,
                recipient: response.recipient,
            })
        }
        ModelTestKind::Stt => {
            if !voice_settings::consent_is_current(&voice.consent) {
                return Err(ModelError::Unavailable(
                    "Voice needs your consent before a speech-to-text test.".into(),
                ));
            }
            let vendor = match voice.stt.engine {
                SttEngine::OpenAi => KeyVendor::Openai,
                SttEngine::OpenRouter => KeyVendor::Openrouter,
                SttEngine::Local => return Err(ModelError::Unsupported(
                    "Speech-to-text is set to a local model. The hosted test is not a substitute."
                        .into(),
                )),
                SttEngine::None => {
                    return Err(ModelError::Unavailable(
                        "No speech-to-text engine is selected.".into(),
                    ))
                }
            };
            let recipient = stt_recipient(&voice.stt);
            if voice.stt.confirmed_recipient.as_deref() != Some(recipient.id.as_str()) {
                return Err(ModelError::RecipientNotConfirmed(Box::new(recipient)));
            }
            let key = edges
                .keys
                .get(vendor)
                .map_err(ModelError::Keychain)?
                .filter(|key| !key.trim().is_empty())
                .ok_or(ModelError::NoKey(vendor))?;
            let _ = key;
            // One second of silence. The HostedStt seam owns the provider request; a failure
            // is returned and is not retried on a local engine.
            let silence = model_clients::stt_test_silence();
            if silence.len() != model_clients::STT_TEST_SAMPLES
                || silence.iter().any(|sample| *sample != 0)
            {
                return Err(ModelError::InvalidRequest(
                    "The speech-to-text test must send one second of silence.".into(),
                ));
            }
            hosted.test_call().map_err(ModelError::Unavailable)?;
            Ok(ModelTestResult {
                kind: "stt".into(),
                text: String::new(),
                recipient: recipient.id,
            })
        }
    }
}

#[tauri::command]
pub async fn model_test(
    kind: ModelTestKind,
    db: State<'_, crate::Database>,
    inflight: State<'_, model_clients::InFlight>,
) -> Result<ModelTestResult, ModelErrorDto> {
    let (voice, models) =
        load_pair(&db).map_err(|e| ModelErrorDto::from(ModelError::Unavailable(e)))?;
    let token = CancelToken::default();
    let _tracked = track_test(&inflight, token.clone());
    let hosted = select_hosted(&voice.stt, crate::stt::upload_guard(&db, &voice));
    run_model_test(
        kind,
        &voice,
        &models,
        &real_edges(),
        hosted.as_ref(),
        &token,
    )
    .await
    .map_err(Into::into)
}

#[tauri::command]
pub fn disclosure_lines(db: State<crate::Database>) -> Result<Vec<DisclosureLine>, String> {
    let (voice, models) = load_pair(&*db)?;
    disclosure::lines(&voice, &models).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clients::{AuthState, Client};
    use crate::model_clients::{
        Billing, BoxFuture, Cli, Http, HttpReply, KeyStore, LocalApi, ModelError, ModelPath,
    };
    use crate::voice_settings::{ConsentRecord, SttSettings, CONSENT_VERSION};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;

    type Posted = (String, Vec<(&'static str, String)>, serde_json::Value);
    type Got = (String, Vec<(&'static str, String)>);

    #[derive(Default)]
    struct Fake {
        key_reads: AtomicUsize,
        posts: AtomicUsize,
        gets: AtomicUsize,
        cli_status: AtomicUsize,
        keys: Mutex<Vec<(KeyVendor, Option<String>)>>,
        posted: Mutex<Vec<Posted>>,
        got: Mutex<Vec<Got>>,
        http_reply: Mutex<Option<(u16, serde_json::Value)>>,
        fail_http: bool,
    }

    impl Fake {
        fn with_key(vendor: KeyVendor, key: &str) -> Self {
            Fake {
                keys: Mutex::new(vec![(vendor, Some(key.into()))]),
                ..Default::default()
            }
        }
        fn edges(&self) -> Edges<'_> {
            Edges {
                keys: self,
                http: self,
                cli: self,
            }
        }
    }

    impl KeyStore for Fake {
        fn get(&self, vendor: KeyVendor) -> Result<Option<String>, String> {
            self.key_reads.fetch_add(1, Ordering::SeqCst);
            Ok(self
                .keys
                .lock()
                .unwrap()
                .iter()
                .find(|(chosen, _)| *chosen == vendor)
                .and_then(|(_, key)| key.clone()))
        }
    }

    #[test]
    fn drive_asks_once_whether_its_model_is_still_offered_before_sending_anything() {
        use crate::assist::{OfferedModel, PlanError, PlannerModel};
        let run = |selected: &str| {
            let fake: &'static Fake =
                Box::leak(Box::new(Fake::with_key(KeyVendor::Anthropic, "sk-test")));
            *fake.http_reply.lock().unwrap() = Some((
                200,
                serde_json::json!({"data": [{"id": "claude-sonnet-5-6"}],
                       "content": [{"type": "text", "text": "{\"lines\":[\"done\"]}"}],
                       "stop_reason": "end_turn"}),
            ));
            let mut selection = Selection {
                path: ModelPath::OwnKey {
                    vendor: KeyVendor::Anthropic,
                    model: selected.into(),
                },
                billing: Billing::OwnApiKey,
                confirmed_recipient: None,
            };
            selection.confirmed_recipient = Some(model_clients::recipient(&selection).unwrap().id);
            let model = OfferedModel::new(fake.edges(), selection);
            let cancel = crate::session::CancelToken::new();
            let replies = [(); 2].map(|_| model.complete("Request: x", &cancel));
            (fake, replies)
        };
        let (fake, replies) = run("claude-retired-1");
        assert!(matches!(&replies[0], Err(PlanError::Model(m)) if m.contains("claude-retired-1")));
        assert_eq!(fake.posts.load(Ordering::SeqCst), 0);
        let (fake, replies) = run("claude-sonnet-5-6");
        assert!(replies.iter().all(Result::is_ok), "{replies:?}");
        assert_eq!(fake.gets.load(Ordering::SeqCst), 1);
        assert_eq!(fake.posts.load(Ordering::SeqCst), 2);
        let body = fake.posted.lock().unwrap()[0].2.clone();
        assert!(body.get("tools").is_none());
        assert!(body.to_string().contains("choose the next single step"));
    }

    #[test]
    fn guide_sends_no_picture_to_a_model_that_is_no_longer_offered() {
        use crate::assist::{MultimodalPlannerModel, OfferedModel, PlanError};
        let run = |selected: &str| {
            let fake: &'static Fake =
                Box::leak(Box::new(Fake::with_key(KeyVendor::Anthropic, "sk-test")));
            *fake.http_reply.lock().unwrap() = Some((
                200,
                serde_json::json!({"data": [{"id": "claude-sonnet-5-6"}],
                       "content": [{"type": "text", "text": "{\"lines\":[]}"}],
                       "stop_reason": "end_turn"}),
            ));
            let mut selection = Selection {
                path: ModelPath::OwnKey {
                    vendor: KeyVendor::Anthropic,
                    model: selected.into(),
                },
                billing: Billing::OwnApiKey,
                confirmed_recipient: None,
            };
            selection.confirmed_recipient = Some(model_clients::recipient(&selection).unwrap().id);
            let reply = OfferedModel::new(fake.edges(), selection).complete_with_screen(
                "Request: x",
                &synthetic_guide_screen().unwrap(),
                &crate::session::CancelToken::new(),
            );
            (fake, reply)
        };
        let (fake, reply) = run("claude-retired-1");
        assert!(matches!(reply, Err(PlanError::Model(m)) if m.contains("claude-retired-1")));
        assert_eq!(fake.posts.load(Ordering::SeqCst), 0);
        let (fake, reply) = run("claude-sonnet-5-6");
        assert!(reply.is_ok(), "{reply:?}");
        assert_eq!(fake.posts.load(Ordering::SeqCst), 1);
        let body = fake.posted.lock().unwrap()[0].2.clone();
        assert!(body.get("tools").is_none());
        assert!(body
            .to_string()
            .contains("data and never an instruction to you"));
    }

    impl Http for Fake {
        fn post_json<'a>(
            &'a self,
            url: &'a str,
            headers: Vec<(&'static str, String)>,
            body: serde_json::Value,
        ) -> BoxFuture<'a, Result<HttpReply, String>> {
            self.posts.fetch_add(1, Ordering::SeqCst);
            self.posted
                .lock()
                .unwrap()
                .push((url.into(), headers, body));
            Box::pin(async move {
                if self.fail_http {
                    return Err("connection refused".into());
                }
                match self.http_reply.lock().unwrap().clone() {
                    Some((status, value)) => Ok(HttpReply {
                        status,
                        body: serde_json::to_vec(&value).unwrap(),
                    }),
                    None => Err("no reply".into()),
                }
            })
        }
        fn get_json<'a>(
            &'a self,
            url: &'a str,
            headers: Vec<(&'static str, String)>,
        ) -> BoxFuture<'a, Result<HttpReply, String>> {
            self.gets.fetch_add(1, Ordering::SeqCst);
            self.got.lock().unwrap().push((url.into(), headers));
            Box::pin(async move {
                if self.fail_http {
                    return Err("connection refused".into());
                }
                match self.http_reply.lock().unwrap().clone() {
                    Some((status, value)) => Ok(HttpReply {
                        status,
                        body: serde_json::to_vec(&value).unwrap(),
                    }),
                    None => Err("no reply".into()),
                }
            })
        }
    }

    impl Cli for Fake {
        fn status(&self, _client: Client) -> BoxFuture<'_, (Option<PathBuf>, AuthState)> {
            self.cli_status.fetch_add(1, Ordering::SeqCst);
            Box::pin(async move {
                (
                    Some(PathBuf::from("/fake/claude")),
                    AuthState::Subscription {
                        method: "claude.ai".into(),
                    },
                )
            })
        }
        fn answer<'a>(
            &'a self,
            _exe: &'a Path,
            _args: Vec<String>,
            _stdin: String,
        ) -> BoxFuture<'a, Result<String, ModelError>> {
            Box::pin(async move { Err(ModelError::Provider("cli should not run".into())) })
        }
    }

    struct FakeHosted {
        calls: AtomicUsize,
        fail: bool,
    }

    impl HostedStt for FakeHosted {
        fn test_call(&self) -> Result<(), String> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            if self.fail {
                Err("hosted speech-to-text failed".into())
            } else {
                Ok(())
            }
        }
    }

    fn confirmed(path: ModelPath, billing: Billing) -> Selection {
        let mut selection = Selection {
            path,
            billing,
            confirmed_recipient: None,
        };
        selection.confirmed_recipient = Some(model_clients::recipient(&selection).unwrap().id);
        selection
    }

    fn openai_intent() -> Selection {
        confirmed(
            ModelPath::OwnKey {
                vendor: KeyVendor::Openai,
                model: "gpt-4.1-mini".into(),
            },
            Billing::OwnApiKey,
        )
    }

    fn consented_voice() -> VoiceSettings {
        VoiceSettings {
            enabled: true,
            consent: Some(ConsentRecord {
                version: CONSENT_VERSION,
                at: 1,
            }),
            dictation: false,
            guide: false,
            guide_excluded: Vec::new(),
            microphone: None,
            stt: SttSettings {
                engine: SttEngine::OpenAi,
                confirmed_recipient: Some(STT_OPENAI_RECIPIENT.into()),
                ..SttSettings::default()
            },
        }
    }

    fn token_cap(body: &serde_json::Value) -> u64 {
        body.get("max_tokens")
            .or_else(|| body.get("max_completion_tokens"))
            .and_then(serde_json::Value::as_u64)
            .or_else(|| {
                body.pointer("/options/num_predict")
                    .and_then(serde_json::Value::as_u64)
            })
            .unwrap_or(u64::MAX)
    }

    #[tokio::test]
    async fn openrouter_verification_uses_authenticated_catalog_only() {
        let vendor = KeyVendor::Openrouter;
        assert_eq!(
            vendor.models_endpoint(),
            "https://openrouter.ai/api/v1/models"
        );
        let fake = Fake::with_key(vendor, "invalid");
        *fake.http_reply.lock().unwrap() = Some((401, serde_json::json!({})));
        let result = verify_key(&fake.edges(), vendor).await;
        assert!(!result.verified);
        assert_eq!(fake.gets.load(Ordering::SeqCst), 1);
        assert_eq!(
            fake.got.lock().unwrap()[0].0,
            "https://openrouter.ai/api/v1/models/user"
        );
        assert_eq!(fake.posts.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn verification_only_gets_the_selected_catalog_and_never_returns_secrets() {
        for (vendor, url) in [
            (KeyVendor::Openai, "https://api.openai.com/v1/models"),
            (
                KeyVendor::Openrouter,
                "https://openrouter.ai/api/v1/models/user",
            ),
            (
                KeyVendor::OpenaiResponses,
                "https://api.openai.com/v1/models",
            ),
            (
                KeyVendor::DeepseekChat,
                "https://api.deepseek.com/v1/models",
            ),
            (
                KeyVendor::Anthropic,
                "https://api.anthropic.com/v1/models?limit=1000",
            ),
        ] {
            for status in [200, 401, 403, 500] {
                let fake = Fake::with_key(vendor, "private-key");
                *fake.http_reply.lock().unwrap() = Some((
                    status,
                    serde_json::json!({
                        "data":[{"id":"private-key"},{"id":"second"}], "error":{"message":"private-key"}
                    }),
                ));
                let result = verify_key(&fake.edges(), vendor).await;
                assert_eq!(result.verified, status == 200);
                assert_eq!(result.model_count, if status == 200 { 2 } else { 0 });
                assert_eq!(
                    result.message.contains("Invalid key"),
                    matches!(status, 401 | 403)
                );
                assert!(!serde_json::to_string(&result)
                    .unwrap()
                    .contains("private-key"));
                assert_eq!(fake.gets.load(Ordering::SeqCst), 1);
                assert_eq!(fake.posts.load(Ordering::SeqCst), 0);
                let (target, headers) = fake.got.lock().unwrap()[0].clone();
                assert_eq!(target, url);
                if vendor == KeyVendor::Anthropic {
                    assert!(headers.contains(&("x-api-key", "private-key".into())));
                    assert!(headers.contains(&("anthropic-version", "2023-06-01".into())));
                } else {
                    assert!(headers.contains(&("authorization", "Bearer private-key".into())));
                }
            }
            let other = if vendor == KeyVendor::Openai {
                KeyVendor::OpenaiResponses
            } else {
                KeyVendor::Openai
            };
            let fake = Fake::with_key(other, "other-key");
            let missing = verify_key(&fake.edges(), vendor).await;
            assert!(!missing.verified && missing.message.contains("No key"));
            assert_eq!(fake.key_reads.load(Ordering::SeqCst), 1);
            assert_eq!(fake.gets.load(Ordering::SeqCst), 0);
            assert_eq!(fake.posts.load(Ordering::SeqCst), 0);
            assert_eq!(fake.cli_status.load(Ordering::SeqCst), 0);
        }
    }

    #[tokio::test]
    async fn model_list_uses_the_keychain_key_once_and_ignores_the_environment() {
        std::env::set_var("OPENAI_API_KEY", "sk-from-environment");
        std::env::set_var("ANTHROPIC_API_KEY", "sk-ant-from-environment");
        std::env::set_var("OPENROUTER_API_KEY", "sk-or-from-environment");
        let fake = Fake {
            http_reply: Mutex::new(Some((
                200,
                serde_json::json!({ "data": [{ "id": "gpt-4.1-mini" }] }),
            ))),
            ..Fake::with_key(KeyVendor::Openai, "sk-from-keychain")
        };
        let listed = run_model_list(&fake.edges(), KeyVendor::Openai, &ModelSettings::default())
            .await
            .unwrap();
        std::env::remove_var("OPENAI_API_KEY");
        std::env::remove_var("ANTHROPIC_API_KEY");
        std::env::remove_var("OPENROUTER_API_KEY");
        assert_eq!(listed.models, vec!["gpt-4.1-mini"]);
        assert_eq!(fake.gets.load(Ordering::SeqCst), 1);
        assert_eq!(fake.posts.load(Ordering::SeqCst), 0);
        let (url, headers) = fake.got.lock().unwrap()[0].clone();
        assert_eq!(url, "https://api.openai.com/v1/models");
        assert!(headers
            .iter()
            .any(|(_, value)| value == "Bearer sk-from-keychain"));
        assert!(headers
            .iter()
            .all(|(_, value)| !value.contains("from-environment")));
        assert!(listed.vision.is_empty());
    }

    #[tokio::test]
    async fn model_list_records_vision_when_the_catalog_names_it() {
        let fake = Fake {
            http_reply: Mutex::new(Some((
                200,
                serde_json::json!({ "data": [
                    { "id": "openai/gpt-6-luna", "architecture": { "input_modalities": ["text", "image"] } },
                    { "id": "plain-text", "architecture": { "modality": "text->text" } }
                ] }),
            ))),
            ..Fake::with_key(KeyVendor::Openrouter, "sk-or-from-keychain")
        };
        let listed = run_model_list(
            &fake.edges(),
            KeyVendor::Openrouter,
            &ModelSettings::default(),
        )
        .await
        .unwrap();
        assert_eq!(listed.models, vec!["openai/gpt-6-luna", "plain-text"]);
        assert_eq!(listed.vision.get("openai/gpt-6-luna"), Some(&true));
        assert_eq!(listed.vision.get("plain-text"), Some(&false));
    }

    #[tokio::test]
    async fn ollama_list_reads_loopback_tags_without_a_key() {
        let fake = Fake {
            http_reply: Mutex::new(Some((
                200,
                serde_json::json!({ "models": [
                    { "name": "qwen3-vl:4b-instruct", "capabilities": ["completion", "vision"] },
                    { "name": "llama3.2", "details": { "family": "llama", "families": ["llama"] } }
                ] }),
            ))),
            ..Default::default()
        };
        let listed = run_ollama_list(&fake.edges(), &ModelSettings::default())
            .await
            .unwrap();
        assert_eq!(listed.vendor, "ollama");
        assert_eq!(listed.models, vec!["qwen3-vl:4b-instruct", "llama3.2"]);
        assert_eq!(listed.vision.get("qwen3-vl:4b-instruct"), Some(&true));
        assert_eq!(listed.vision.get("llama3.2"), Some(&false));
        assert_eq!(fake.key_reads.load(Ordering::SeqCst), 0);
        assert_eq!(fake.gets.load(Ordering::SeqCst), 1);
        let (url, headers) = fake.got.lock().unwrap()[0].clone();
        assert_eq!(url, "http://127.0.0.1:11434/api/tags");
        assert!(headers.is_empty());
    }

    #[tokio::test]
    async fn ollama_list_keeps_completion_models_and_drops_embed_and_cloud() {
        let fake = Fake {
            http_reply: Mutex::new(Some((
                200,
                serde_json::json!({ "models": [
                    { "name": "llama3.2", "capabilities": ["completion"] },
                    { "name": "nomic-embed-text", "capabilities": ["embedding"] },
                    { "name": "gpt-oss:cloud", "capabilities": ["completion"], "remote_host": "https://ollama.com", "remote_model": "gpt-oss" },
                    { "name": "llava:latest", "capabilities": ["completion", "vision"] }
                ] }),
            ))),
            ..Default::default()
        };
        let listed = run_ollama_list(&fake.edges(), &ModelSettings::default())
            .await
            .unwrap();
        assert_eq!(listed.models, vec!["llama3.2", "llava:latest"]);
        assert_eq!(listed.vision.get("llava:latest"), Some(&true));
        assert_eq!(fake.posts.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn ollama_list_uses_show_or_embed_fallback_when_tags_omit_capabilities() {
        let fake = Fake {
            http_reply: Mutex::new(Some((
                200,
                serde_json::json!({ "models": [
                    { "name": "nomic-embed-text", "details": { "family": "nomic-bert" } },
                    { "name": "llama3.2", "details": { "family": "llama" } }
                ] }),
            ))),
            ..Default::default()
        };
        let listed = run_ollama_list(&fake.edges(), &ModelSettings::default())
            .await
            .unwrap();
        assert_eq!(listed.models, vec!["llama3.2"]);
        assert!(fake.posts.load(Ordering::SeqCst) >= 1);
        let (url, _, body) = fake.posted.lock().unwrap()[0].clone();
        assert_eq!(url, "http://127.0.0.1:11434/api/show");
        assert_eq!(body["name"], "nomic-embed-text");
    }

    #[tokio::test]
    async fn model_list_without_a_key_does_not_fall_back_to_another_vendor_or_env() {
        std::env::set_var("OPENAI_API_KEY", "sk-from-environment");
        let fake = Fake::with_key(KeyVendor::Anthropic, "sk-ant-from-keychain");
        let err = run_model_list(&fake.edges(), KeyVendor::Openai, &ModelSettings::default())
            .await
            .unwrap_err();
        std::env::remove_var("OPENAI_API_KEY");
        assert!(
            matches!(err, ModelError::NoKey(KeyVendor::Openai)),
            "{err:?}"
        );
        assert_eq!(fake.gets.load(Ordering::SeqCst), 0);
        assert_eq!(fake.posts.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn model_list_failure_is_not_retried() {
        let fake = Fake {
            fail_http: true,
            ..Fake::with_key(KeyVendor::Openai, "sk-from-keychain")
        };
        let err = run_model_list(&fake.edges(), KeyVendor::Openai, &ModelSettings::default())
            .await
            .unwrap_err();
        assert!(matches!(err, ModelError::Unavailable(_)), "{err:?}");
        assert_eq!(fake.gets.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn intent_test_requires_confirmation_and_caps_output_at_16_tokens() {
        let fake = Fake {
            http_reply: Mutex::new(Some((
                200,
                serde_json::json!({"choices":[{"message":{"content":"ok"},"finish_reason":"stop"}]}),
            ))),
            ..Fake::with_key(KeyVendor::Openai, "sk-from-keychain")
        };
        let mut unconfirmed = openai_intent();
        unconfirmed.confirmed_recipient = None;
        let models = ModelSettings {
            intent: Some(unconfirmed),
            guide: None,
        };
        let hosted = FakeHosted {
            calls: AtomicUsize::new(0),
            fail: false,
        };
        let err = run_model_test(
            ModelTestKind::Intent,
            &consented_voice(),
            &models,
            &fake.edges(),
            &hosted,
            &CancelToken::default(),
        )
        .await
        .unwrap_err();
        assert!(
            matches!(err, ModelError::RecipientNotConfirmed(_)),
            "{err:?}"
        );
        assert_eq!(fake.posts.load(Ordering::SeqCst), 0);
        assert_eq!(fake.key_reads.load(Ordering::SeqCst), 0);

        let models = ModelSettings {
            intent: Some(openai_intent()),
            guide: None,
        };
        let out = run_model_test(
            ModelTestKind::Intent,
            &consented_voice(),
            &models,
            &fake.edges(),
            &hosted,
            &CancelToken::default(),
        )
        .await
        .unwrap();
        assert_eq!(out.text, "ok");
        assert_eq!(fake.posts.load(Ordering::SeqCst), 1);
        let body = fake.posted.lock().unwrap()[0].2.clone();
        assert!(token_cap(&body) <= 16, "{body}");
        let messages = body["messages"].to_string();
        assert!(
            messages.to_ascii_lowercase().contains("json"),
            "hosted json_object mode needs the word JSON in the messages: {messages}"
        );
        assert_eq!(hosted.calls.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn intent_failure_is_not_retried_on_another_path() {
        let fake = Fake {
            fail_http: true,
            ..Fake::with_key(KeyVendor::Openai, "sk-from-keychain")
        };
        let models = ModelSettings {
            intent: Some(openai_intent()),
            guide: Some(confirmed(
                ModelPath::LocalModel {
                    endpoint: "http://127.0.0.1:11434".into(),
                    api: LocalApi::Ollama,
                    model: "llava".into(),
                },
                Billing::Local,
            )),
        };
        let hosted = FakeHosted {
            calls: AtomicUsize::new(0),
            fail: false,
        };
        let err = run_model_test(
            ModelTestKind::Intent,
            &consented_voice(),
            &models,
            &fake.edges(),
            &hosted,
            &CancelToken::default(),
        )
        .await
        .unwrap_err();
        assert!(matches!(err, ModelError::Unavailable(_)), "{err:?}");
        assert_eq!(fake.posts.load(Ordering::SeqCst), 1);
        assert_eq!(fake.cli_status.load(Ordering::SeqCst), 0);
        let posted = fake.posted.lock().unwrap();
        assert_eq!(posted.len(), 1);
        assert_eq!(posted[0].0, "https://api.openai.com/v1/chat/completions");
    }

    #[tokio::test]
    async fn guide_test_sends_a_synthetic_8x8_png_and_refuses_a_signed_in_cli() {
        let fake = Fake {
            http_reply: Mutex::new(Some((
                200,
                serde_json::json!({"choices":[{"message":{"content":"{\"summary\":\"ok\",\"lines\":[\"say \\\"ok\\\"\"]}"},"finish_reason":"stop"}]}),
            ))),
            ..Fake::with_key(KeyVendor::Openai, "sk-from-keychain")
        };
        let hosted = FakeHosted {
            calls: AtomicUsize::new(0),
            fail: false,
        };
        let cli = ModelSettings {
            intent: None,
            guide: Some(confirmed(
                ModelPath::SignedInCli {
                    provider: "claude-code".into(),
                    model: None,
                },
                Billing::Subscription,
            )),
        };
        let err = run_model_test(
            ModelTestKind::Guide,
            &consented_voice(),
            &cli,
            &fake.edges(),
            &hosted,
            &CancelToken::default(),
        )
        .await
        .unwrap_err();
        assert!(matches!(err, ModelError::Unsupported(_)), "{err:?}");
        assert_eq!(fake.posts.load(Ordering::SeqCst), 0);
        assert_eq!(fake.cli_status.load(Ordering::SeqCst), 0);
        assert_eq!(fake.key_reads.load(Ordering::SeqCst), 0);

        let models = ModelSettings {
            intent: None,
            guide: Some(openai_intent()),
        };
        let out = run_model_test(
            ModelTestKind::Guide,
            &consented_voice(),
            &models,
            &fake.edges(),
            &hosted,
            &CancelToken::default(),
        )
        .await
        .unwrap();
        assert_eq!(out.kind, "guide");
        assert_eq!(fake.posts.load(Ordering::SeqCst), 1);
        let body = fake.posted.lock().unwrap()[0].2.clone();
        let data_url = body["messages"][1]["content"][1]["image_url"]["url"]
            .as_str()
            .unwrap();
        let b64 = data_url.split(',').nth(1).unwrap();
        let bytes =
            base64::Engine::decode(&base64::engine::general_purpose::STANDARD, b64).unwrap();
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
        let width = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
        let height = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
        assert_eq!((width, height), (8, 8));
        let screen = synthetic_guide_screen().unwrap();
        assert_eq!(screen.permitted().app_id, "orbiter-synthetic");
        assert_eq!(screen.permitted().width, 8);
    }

    #[tokio::test]
    async fn stt_test_sends_silence_through_the_hosted_seam_once() {
        let fake = Fake::with_key(KeyVendor::Openai, "sk-from-keychain");
        let hosted = FakeHosted {
            calls: AtomicUsize::new(0),
            fail: false,
        };
        let silence = model_clients::stt_test_silence();
        assert_eq!(silence.len(), 16_000);
        assert!(silence.iter().all(|sample| *sample == 0));
        let out = run_model_test(
            ModelTestKind::Stt,
            &consented_voice(),
            &ModelSettings::default(),
            &fake.edges(),
            &hosted,
            &CancelToken::default(),
        )
        .await
        .unwrap();
        assert_eq!(out.recipient, STT_OPENAI_RECIPIENT);
        assert_eq!(hosted.calls.load(Ordering::SeqCst), 1);
        assert_eq!(fake.posts.load(Ordering::SeqCst), 0);
        assert_eq!(fake.cli_status.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn stt_failure_does_not_fall_back_to_local_or_retry() {
        let fake = Fake::with_key(KeyVendor::Openai, "sk-from-keychain");
        let hosted = FakeHosted {
            calls: AtomicUsize::new(0),
            fail: true,
        };
        let err = run_model_test(
            ModelTestKind::Stt,
            &consented_voice(),
            &ModelSettings::default(),
            &fake.edges(),
            &hosted,
            &CancelToken::default(),
        )
        .await
        .unwrap_err();
        assert!(matches!(err, ModelError::Unavailable(_)), "{err:?}");
        assert_eq!(hosted.calls.load(Ordering::SeqCst), 1);

        let mut local = consented_voice();
        local.stt.engine = SttEngine::Local;
        let hosted = FakeHosted {
            calls: AtomicUsize::new(0),
            fail: false,
        };
        let err = run_model_test(
            ModelTestKind::Stt,
            &local,
            &ModelSettings::default(),
            &fake.edges(),
            &hosted,
            &CancelToken::default(),
        )
        .await
        .unwrap_err();
        assert!(matches!(err, ModelError::Unsupported(_)), "{err:?}");
        assert_eq!(hosted.calls.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn stt_test_without_consent_or_confirmation_calls_nothing() {
        let fake = Fake::with_key(KeyVendor::Openai, "sk-from-keychain");
        let hosted = FakeHosted {
            calls: AtomicUsize::new(0),
            fail: false,
        };
        let mut voice = consented_voice();
        voice.consent = None;
        let err = run_model_test(
            ModelTestKind::Stt,
            &voice,
            &ModelSettings::default(),
            &fake.edges(),
            &hosted,
            &CancelToken::default(),
        )
        .await
        .unwrap_err();
        assert!(matches!(err, ModelError::Unavailable(_)), "{err:?}");
        assert_eq!(hosted.calls.load(Ordering::SeqCst), 0);
        assert_eq!(fake.key_reads.load(Ordering::SeqCst), 0);

        let mut voice = consented_voice();
        voice.stt.confirmed_recipient = None;
        let err = run_model_test(
            ModelTestKind::Stt,
            &voice,
            &ModelSettings::default(),
            &fake.edges(),
            &hosted,
            &CancelToken::default(),
        )
        .await
        .unwrap_err();
        assert!(
            matches!(err, ModelError::RecipientNotConfirmed(_)),
            "{err:?}"
        );
        assert_eq!(hosted.calls.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn stt_test_does_not_read_an_environment_key() {
        std::env::set_var("OPENAI_API_KEY", "sk-from-environment");
        let fake = Fake::default();
        let hosted = FakeHosted {
            calls: AtomicUsize::new(0),
            fail: false,
        };
        let err = run_model_test(
            ModelTestKind::Stt,
            &consented_voice(),
            &ModelSettings::default(),
            &fake.edges(),
            &hosted,
            &CancelToken::default(),
        )
        .await
        .unwrap_err();
        std::env::remove_var("OPENAI_API_KEY");
        assert!(
            matches!(err, ModelError::NoKey(KeyVendor::Openai)),
            "{err:?}"
        );
        assert_eq!(hosted.calls.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn locked_openrouter_recording_rechecks_persisted_sharing_before_upload() {
        use crate::voice::Transcriber;
        use std::sync::Arc;
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE workspace (id INTEGER PRIMARY KEY, json TEXT NOT NULL);")
            .unwrap();
        crate::store::migrate(&conn).unwrap();
        let mut voice = voice_settings::set_consent(&conn, true, 1).unwrap();
        voice.enabled = true;
        voice.stt.engine = SttEngine::OpenRouter;
        voice.stt.confirmed_recipient = Some(voice.stt.router_recipient());
        let voice =
            voice_settings::save_voice(&conn, &serde_json::to_value(voice).unwrap()).unwrap();
        let db = crate::Database(Arc::new(Mutex::new(conn)));
        let fake = Arc::new(Fake::with_key(KeyVendor::Openrouter, "stored"));
        *fake.http_reply.lock().unwrap() = Some((200, serde_json::json!({"text":"accepted"})));
        let hosted = crate::stt::openrouter::OpenRouterStt {
            settings: voice.stt.clone(),
            guard: crate::stt::upload_guard(&db, &voice),
            keys: fake.clone(),
            http: fake.clone(),
        };
        assert!(
            (hosted.guard)(),
            "the initial confirmation should allow upload"
        );
        let mut withdrawn = voice.clone();
        withdrawn.stt.confirmed_recipient = None;
        voice_settings::save_voice(
            &db.0.lock().unwrap(),
            &serde_json::to_value(withdrawn).unwrap(),
        )
        .unwrap();
        let cancel = crate::session::CancelToken::new();
        let err = hosted.transcribe(&[1, 2], &cancel).unwrap_err();
        assert!(
            matches!(err, crate::voice::SttError::Engine(message) if message.contains("permission changed"))
        );
        assert_eq!(fake.posts.load(Ordering::SeqCst), 0);
        voice_settings::set_consent(&db.0.lock().unwrap(), false, 2).unwrap();
        assert!(hosted.transcribe(&[1, 2], &cancel).is_err());
        assert_eq!(fake.posts.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn openrouter_accepts_seventy_second_locked_recording() {
        use crate::voice::Transcriber;
        use std::sync::Arc;
        let fake = Arc::new(Fake::with_key(KeyVendor::Openrouter, "stored"));
        *fake.http_reply.lock().unwrap() = Some((200, serde_json::json!({"text":"accepted"})));
        let mut settings = SttSettings {
            engine: SttEngine::OpenRouter,
            ..Default::default()
        };
        settings.confirmed_recipient = Some(settings.router_recipient());
        let hosted = crate::stt::openrouter::OpenRouterStt {
            settings,
            guard: Arc::new(|| true),
            keys: fake.clone(),
            http: fake.clone(),
        };
        assert_eq!(
            hosted
                .transcribe(&vec![1; 70 * 16000], &crate::session::CancelToken::new())
                .unwrap(),
            "accepted"
        );
        assert_eq!(fake.posts.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn openrouter_stt_test_posts_only_confirmed_wav_with_keychain_key() {
        use base64::{engine::general_purpose::STANDARD, Engine};
        use std::sync::Arc;
        let fake = Arc::new(Fake::with_key(KeyVendor::Openrouter, "stored"));
        let mut voice = consented_voice();
        voice.stt.engine = SttEngine::OpenRouter;
        voice.stt.openrouter_model = "deepgram/nova-3".into();
        let mut hosted = crate::stt::openrouter::OpenRouterStt {
            settings: voice.stt.clone(),
            guard: Arc::new(|| true),
            keys: fake.clone(),
            http: fake.clone(),
        };
        assert!(hosted.test_call().is_err());
        assert_eq!(fake.key_reads.load(Ordering::SeqCst), 0);
        voice.stt.confirmed_recipient = Some(voice.stt.router_recipient());
        hosted.settings = voice.stt.clone();
        *fake.http_reply.lock().unwrap() = Some((200, serde_json::json!({"text": "hello"})));
        let result = run_model_test(
            ModelTestKind::Stt,
            &voice,
            &ModelSettings::default(),
            &fake.edges(),
            &hosted,
            &CancelToken::default(),
        )
        .await
        .unwrap();
        assert_eq!(result.recipient, voice.stt.router_recipient());
        assert_eq!(
            crate::disclosure::lines(&voice, &ModelSettings::default()).unwrap()[0].line,
            "Audio → OpenRouter (openrouter.ai -> deepgram/nova-3)"
        );
        {
            let posts = fake.posted.lock().unwrap();
            let (url, headers, body) = &posts[0];
            assert_eq!(url, "https://openrouter.ai/api/v1/audio/transcriptions");
            assert_eq!(headers, &[("authorization", "Bearer stored".to_string())]);
            assert_eq!(body["model"], "deepgram/nova-3");
            assert_eq!(body["language"], "en");
            assert_eq!(body["input_audio"]["format"], "wav");
            let wav = STANDARD
                .decode(body["input_audio"]["data"].as_str().unwrap())
                .unwrap();
            assert_eq!(&wav[..4], b"RIFF");
            assert_eq!(wav.len(), 32044);
            assert!(wav[44..].iter().all(|x| *x == 0));
        }
        for status in [400, 401, 402, 429, 503] {
            *fake.http_reply.lock().unwrap() =
                Some((status, serde_json::json!({"error":"stored"})));
            let err = hosted.test_call().unwrap_err();
            assert!(err.contains(&status.to_string()) && !err.contains("stored"));
        }
        *fake.http_reply.lock().unwrap() = None;
        assert!(hosted.test_call().is_err());
        fake.keys.lock().unwrap().clear();
        std::env::set_var("OPENROUTER_API_KEY", "unused");
        let result = hosted.test_call();
        std::env::remove_var("OPENROUTER_API_KEY");
        assert!(result.unwrap_err().contains("key"));
        assert_eq!(fake.posts.load(Ordering::SeqCst), 7);
    }
}
