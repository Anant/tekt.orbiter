//! Opt-in AI intent routing for voice commands (#234, W7-1.4b).
//!
//! Deterministic fixed-phrase routing (`intent`, #217) runs first and never calls a model. Only
//! when the user has turned AI routing on, confirmed the recipient, and the grammar cannot
//! resolve the utterance, the text goes through `model_clients` on the path the user chose.
//! Dispatch is bound to that same confirmed recipient: consent and the call cannot diverge.
//! A failed path returns; it is never retried on another billing source. Invalid model output
//! is refused and the utterance is searched locally.
//!
//! The model may also say that the words ask for an application: open it, switch to it, or do a task
//! in it. That is acted on only when this computer has the application and nothing saved has its
//! exact name (`os_intent`). Drive then asks its own model and its own approvals.
//!
//! No desktop-shell type and no platform. Opening a saved link or an application is the caller's
//! job. Phase 1A does not capture the screen.

// The UI caller arrives with the rest of W7-1.x; until then the tests are the caller.
#![allow(dead_code)]

use crate::model_clients::{
    self, Billing, Edges, IntentRequest, LocalApi, ModelError, ModelPath, Recipient, Selection,
    TextRequest,
};
use crate::session::CancelToken;
use crate::voice::intent::{self, Command, Hit, Host, Scope};
use crate::voice::os_intent::{self, AppResolver, OsIntent, Saved, SavedLookup};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

/// Intents the model may return. Anything else is refused.
pub const MODEL_INTENTS: &[&str] = &[
    "search",
    "open",
    "focus",
    "launch_app",
    "drive_app",
    "switch_app",
];

/// One line, no quotes and no `%`: a CLI gets it on the command line. The words the user said go
/// apart from it.
const INTENT_PROMPT: &str = "You classify one voice command for a desktop assistant. You have no tools and must not ask for any. Reply with only a JSON object with the keys intent, query, app, task and confidence. intent is exactly one of the allowed intents listed by the user, or none. search looks for saved chats, open and focus go to one saved chat, and for these query is the search text or the name of the chat. launch_app opens a desktop application, switch_app goes to one that is already open, and drive_app does something inside one, and for these app is the name of the application as the user said it. task is what to do inside the application, for drive_app only. Never name an application that the user did not name. Use an empty string for a key that does not apply. confidence is a number from 0 to 1.";
const INTENT_MAX_TOKENS: u32 = 256;

/// Local-model routing budget from #234: added latency under 1 s at p95.
pub const LOCAL_P95_BUDGET: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelIntent {
    Search,
    Open,
    Focus,
    LaunchApp,
    DriveApp,
    SwitchApp,
}

impl ModelIntent {
    fn parse(name: &str) -> Option<Self> {
        match name {
            "search" => Some(Self::Search),
            "open" => Some(Self::Open),
            "focus" => Some(Self::Focus),
            "launch_app" => Some(Self::LaunchApp),
            "drive_app" => Some(Self::DriveApp),
            "switch_app" => Some(Self::SwitchApp),
            _ => None,
        }
    }
}

/// Where a resolved result came from. The default path is always `Grammar`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Via {
    Grammar,
    Model,
    SearchFallback,
}

/// What routing produced. Every URL on an open or focus result is copied from a hit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Routed {
    Search {
        query: String,
        provider: Option<String>,
        scope: Scope,
        by_name: bool,
        hits: Vec<Hit>,
        via: Via,
    },
    Open {
        hit: Hit,
        via: Via,
    },
    Focus {
        hit: Hit,
        via: Via,
    },
    ZeroHits {
        query: String,
        provider: Option<String>,
        scope: Scope,
        message: String,
        via: Via,
    },
    EmptyQuery {
        message: String,
    },
    UnknownProvider {
        spoken: String,
        message: String,
    },
    /// Everything only the grammar can produce: a prompt, a new chat, Guide, Drive's panel, or a
    /// refusal. The model is never offered these, so it cannot start a chat.
    Command(intent::Outcome),
    /// The model heard a request for an application this computer has. Drive carries it out, with
    /// its own model, risk rules and Stop. Nothing on the screen is touched here.
    Os(OsIntent),
    /// Grammar could not resolve it, and AI routing is off. No model was called.
    Unresolved {
        utterance: String,
    },
    MissingUrl {
        hit: Hit,
        message: String,
    },
    IndexError {
        message: String,
    },
    /// Opt-in is on, but the chosen path cannot run. Never retried elsewhere.
    ModelUnavailable {
        message: String,
    },
    /// The recipient has not been shown and accepted. Nothing was sent.
    RecipientNotConfirmed {
        recipient: Recipient,
        message: String,
    },
    Cancelled,
}

/// User choice for AI routing. Default is off: a fresh install never calls a model.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RoutingSettings {
    pub ai_intent: bool,
    pub selection: Option<Selection>,
}

impl RoutingSettings {
    pub fn off() -> Self {
        Self::default()
    }
}

/// Suggested path when the user turns AI routing on. Local, because starting a CLI per
/// utterance takes seconds. CLI and own-key stay explicit choices; this never selects them.
pub fn prefer_local(endpoint: &str, api: LocalApi, model: &str) -> Selection {
    Selection {
        path: ModelPath::LocalModel {
            endpoint: endpoint.into(),
            api,
            model: model.into(),
        },
        billing: Billing::Local,
        confirmed_recipient: None,
    }
}

/// Who would receive the utterance. Starts nothing and sends nothing (principle 8).
pub fn disclose(selection: &Selection) -> Result<Recipient, ModelError> {
    let recipient = model_clients::recipient(selection)?;
    model_clients::check_supported(selection)?;
    Ok(recipient)
}

/// Classifies one unresolved utterance. Production uses `ClientsClassifier`; tests count calls.
/// `approved_recipient_id` is the recipient this classifier will actually send to.
pub trait IntentClassifier: Send + Sync {
    fn approved_recipient_id(&self) -> Option<&str>;
    fn classify(&self, utterance: &str, cancel: &CancelToken) -> Result<Classified, ClassifyError>;
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Classified {
    pub intent: String,
    pub query: String,
    pub app: String,
    pub task: String,
    pub confidence: f64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClassifyError {
    Cancelled,
    RecipientNotConfirmed(Recipient),
    Unavailable(String),
    /// Reply was not a permitted intent. The router falls back to search.
    BadOutput(String),
}

/// Sends one utterance through `model_clients` on exactly the selected path.
pub struct ClientsClassifier<'a> {
    pub edges: Edges<'a>,
    pub selection: Selection,
    pub timeout_ms: Option<u64>,
}

impl IntentClassifier for ClientsClassifier<'_> {
    fn approved_recipient_id(&self) -> Option<&str> {
        self.selection.confirmed_recipient.as_deref()
    }

    fn classify(&self, utterance: &str, cancel: &CancelToken) -> Result<Classified, ClassifyError> {
        cancel.check().map_err(|_| ClassifyError::Cancelled)?;
        let request = IntentRequest {
            utterance: utterance.to_string(),
            intents: MODEL_INTENTS.iter().map(|s| (*s).to_string()).collect(),
            timeout_ms: self.timeout_ms,
        };
        let model_token = model_clients::CancelToken::default();
        let bridge = CancelBridge::start(cancel, model_token.clone());
        let result = block_on_route(&self.edges, &self.selection, &request, &model_token);
        drop(bridge);
        if cancel.is_cancelled() {
            return Err(ClassifyError::Cancelled);
        }
        match result {
            Ok(classified) => Ok(classified),
            Err(ModelError::Cancelled) => Err(ClassifyError::Cancelled),
            Err(ModelError::RecipientNotConfirmed(r)) => {
                Err(ClassifyError::RecipientNotConfirmed(*r))
            }
            Err(ModelError::BadResponse(m) | ModelError::ToolUseRefused(m)) => {
                Err(ClassifyError::BadOutput(m))
            }
            Err(e) => Err(ClassifyError::Unavailable(e.to_string())),
        }
    }
}

fn block_on_route(
    edges: &Edges<'_>,
    selection: &Selection,
    request: &IntentRequest,
    cancel: &model_clients::CancelToken,
) -> Result<Classified, ModelError> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| ModelError::Unavailable(format!("Could not start the model runtime: {e}")))?;
    request.validate()?;
    let call = TextRequest {
        system: INTENT_PROMPT.into(),
        timeout_ms: request.timeout_ms,
        max_tokens: Some(INTENT_MAX_TOKENS),
        ..TextRequest::plan(request.user_message())
    };
    let reply = runtime.block_on(model_clients::complete_text(
        edges, selection, &call, cancel,
    ))?;
    read_reply(&reply.text, request, &reply.recipient)
}

/// `parse_intent` keeps only an allowed intent. The application and the task are read beside it.
fn read_reply(
    text: &str,
    request: &IntentRequest,
    recipient: &str,
) -> Result<Classified, ModelError> {
    #[derive(Default, serde::Deserialize)]
    struct Target {
        #[serde(default)]
        app: Option<String>,
        #[serde(default)]
        task: Option<String>,
    }
    let parsed = model_clients::parse_intent(text, request, recipient)?;
    let target: Target = text
        .find('{')
        .zip(text.rfind('}'))
        .and_then(|(start, end)| serde_json::from_str(&text[start..=end]).ok())
        .unwrap_or_default();
    Ok(Classified {
        intent: parsed.intent,
        query: parsed.query,
        app: target.app.unwrap_or_default().trim().to_string(),
        task: target.task.unwrap_or_default().trim().to_string(),
        confidence: parsed.confidence,
    })
}

/// Forwards a session stop onto the model client's token so Esc-Esc does not wait on inference.
struct CancelBridge {
    done: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}

impl CancelBridge {
    fn start(session: &CancelToken, model: model_clients::CancelToken) -> Self {
        let done = Arc::new(AtomicBool::new(false));
        let flag = done.clone();
        let session = session.clone();
        let handle = thread::Builder::new()
            .name("orbit-route-cancel".into())
            .spawn(move || {
                while !flag.load(Ordering::SeqCst) {
                    if session.is_cancelled() {
                        model.cancel();
                        return;
                    }
                    if session.wait(Duration::from_millis(10)).is_err() {
                        model.cancel();
                        return;
                    }
                }
            })
            .ok();
        Self { done, handle }
    }
}

impl Drop for CancelBridge {
    fn drop(&mut self) {
        self.done.store(true, Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn from_outcome(outcome: intent::Outcome, via: Via) -> Routed {
    use intent::Outcome;
    match outcome {
        Outcome::Search {
            query,
            provider,
            scope,
            prompt,
            browser: None,
            by_name,
            hits,
        } if prompt.is_empty() => Routed::Search {
            query,
            provider,
            scope,
            by_name,
            hits,
            via,
        },
        Outcome::Open { hit, browser: None } => Routed::Open { hit, via },
        Outcome::ZeroHits {
            query,
            provider,
            scope,
            prompt,
            message,
        } if prompt.is_empty() => Routed::ZeroHits {
            query,
            provider,
            scope,
            message,
            via,
        },
        Outcome::EmptyQuery { message } => Routed::EmptyQuery { message },
        Outcome::UnknownProvider { spoken, message } => Routed::UnknownProvider { spoken, message },
        Outcome::MissingUrl {
            hit,
            prompt,
            message,
        } if prompt.is_empty() => Routed::MissingUrl { hit, message },
        Outcome::Unresolved { utterance } => Routed::Unresolved { utterance },
        Outcome::IndexError { message } => Routed::IndexError { message },
        other => Routed::Command(other),
    }
}

/// Runs a search the model named, or the words themselves, through the grammar's own rules.
fn find_saved(query: String, host: &Host, via: Via) -> Routed {
    let command = Command::Find {
        query: query.clone(),
        provider: None,
        scope: Scope::All,
        strict: false,
    };
    from_outcome(intent::execute(command, &query, host), via)
}

/// Opens or focuses what the model named. A model gets no looser idea of a clear winner than a
/// spoken "open" does.
fn open_saved(query: String, focus: bool, host: &Host) -> Routed {
    let command = Command::Open {
        target: query.clone(),
        provider: None,
        scope: Scope::All,
        strict: false,
        browser: None,
    };
    match from_outcome(intent::execute(command, &query, host), Via::Model) {
        Routed::Open { hit, via } if focus => Routed::Focus { hit, via },
        // Focus needs no link: the tab may already be open.
        Routed::MissingUrl { hit, .. } if focus => Routed::Focus {
            hit,
            via: Via::Model,
        },
        routed => routed,
    }
}

fn search_fallback(utterance: &str, host: &Host) -> Routed {
    find_saved(utterance.to_string(), host, Via::SearchFallback)
}

fn recipient_gate(selection: &Selection) -> Result<Recipient, Routed> {
    match disclose(selection) {
        Ok(recipient) => {
            if selection.confirmed_recipient.as_deref() != Some(recipient.id.as_str()) {
                Err(Routed::RecipientNotConfirmed {
                    message: format!(
                        "Confirm that Orbiter may send this text to {} ({}) before the first call.",
                        recipient.name, recipient.destination
                    ),
                    recipient,
                })
            } else {
                Ok(recipient)
            }
        }
        Err(e) => Err(Routed::ModelUnavailable {
            message: e.to_string(),
        }),
    }
}

/// The classifier must send to the same recipient the voice settings just approved.
fn bind_dispatch(approved: &Recipient, classifier: &dyn IntentClassifier) -> Result<(), Routed> {
    match classifier.approved_recipient_id() {
        Some(id) if id == approved.id => Ok(()),
        Some(_) => Err(Routed::ModelUnavailable {
            message: format!(
                "The model client would send this text to a different recipient than {} ({}). Consent and dispatch must name the same recipient.",
                approved.name, approved.destination
            ),
        }),
        None => Err(Routed::RecipientNotConfirmed {
            message: format!(
                "Confirm that Orbiter may send this text to {} ({}) before the first call.",
                approved.name, approved.destination
            ),
            recipient: approved.clone(),
        }),
    }
}

pub fn is_confirmed(selection: &Selection) -> bool {
    recipient_gate(selection).is_ok()
}

/// Route one utterance. Grammar first. A model call happens only when AI routing is on, the
/// recipient is confirmed, the classifier is bound to that same recipient, and the grammar left
/// the utterance unresolved, or read a screen verb in words that end in an application: "type a
/// list in <app>". For the second kind, anything but an application keeps the grammar's answer.
pub fn route(
    utterance: &str,
    settings: &RoutingSettings,
    host: &Host,
    apps: &dyn AppResolver,
    classifier: Option<&dyn IntentClassifier>,
    cancel: &CancelToken,
) -> Routed {
    if cancel.is_cancelled() {
        return Routed::Cancelled;
    }
    let command = intent::parse(utterance);
    let about_an_app = command == Command::Screen
        && settings.ai_intent
        && settings.selection.as_ref().is_some_and(is_confirmed)
        && os_intent::ends_in_an_app(utterance, apps);
    match intent::execute(command, utterance, host) {
        intent::Outcome::Unresolved { utterance } => {
            if !settings.ai_intent {
                return Routed::Unresolved { utterance };
            }
            route_unresolved(&utterance, settings, host, apps, classifier, cancel)
        }
        other if about_an_app => {
            match route_unresolved(utterance, settings, host, apps, classifier, cancel) {
                asked @ (Routed::Os(_) | Routed::Cancelled | Routed::ModelUnavailable { .. }) => {
                    asked
                }
                _ => from_outcome(other, Via::Grammar),
            }
        }
        other => from_outcome(other, Via::Grammar),
    }
}

fn route_unresolved(
    utterance: &str,
    settings: &RoutingSettings,
    host: &Host,
    apps: &dyn AppResolver,
    classifier: Option<&dyn IntentClassifier>,
    cancel: &CancelToken,
) -> Routed {
    let Some(selection) = settings.selection.as_ref() else {
        return Routed::ModelUnavailable {
            message: "AI intent routing is on, but no model path is selected. Choose a local model, your signed-in CLI, or your own API key.".into(),
        };
    };
    let approved = match recipient_gate(selection) {
        Ok(recipient) => recipient,
        Err(refused) => return refused,
    };
    let Some(classifier) = classifier else {
        return Routed::ModelUnavailable {
            message: "AI intent routing is on, but the model client is not available.".into(),
        };
    };
    if let Err(refused) = bind_dispatch(&approved, classifier) {
        return refused;
    }

    match classifier.classify(utterance, cancel) {
        Err(ClassifyError::Cancelled) => Routed::Cancelled,
        Err(ClassifyError::RecipientNotConfirmed(recipient)) => Routed::RecipientNotConfirmed {
            message: format!(
                "Confirm that Orbiter may send this text to {} ({}) before the first call.",
                recipient.name, recipient.destination
            ),
            recipient,
        },
        Err(ClassifyError::Unavailable(message)) => Routed::ModelUnavailable { message },
        Err(ClassifyError::BadOutput(_)) => search_fallback(utterance, host),
        Ok(classified) => apply_classified(utterance, classified, host, apps),
    }
}

fn apply_classified(
    utterance: &str,
    classified: Classified,
    host: &Host,
    apps: &dyn AppResolver,
) -> Routed {
    // Also covers `NO_INTENT`.
    let Some(intent) = ModelIntent::parse(&classified.intent) else {
        return search_fallback(utterance, host);
    };
    let query = match classified.query.trim() {
        "" => utterance.to_string(),
        query => query.to_string(),
    };
    match intent {
        ModelIntent::Search => find_saved(query, host, Via::Model),
        ModelIntent::Open => open_saved(query, false, host),
        ModelIntent::Focus => open_saved(query, true, host),
        ModelIntent::LaunchApp | ModelIntent::DriveApp | ModelIntent::SwitchApp => {
            match os_request(intent, &classified, host, apps) {
                Some(asked) => Routed::Os(asked),
                None => search_fallback(utterance, host),
            }
        }
    }
}

/// What the model made of the words, held to the local rule's checks: the application is here, and
/// nothing saved has its exact name. A task the model left out is not made up.
fn os_request(
    intent: ModelIntent,
    classified: &Classified,
    host: &Host,
    apps: &dyn AppResolver,
) -> Option<OsIntent> {
    let app = classified.app.trim().to_string();
    let task = classified.task.trim().to_string();
    if app.is_empty() || !apps.resolves(&app) || Saved(host.memory.clone()).exact_saved(&app) {
        return None;
    }
    match intent {
        ModelIntent::LaunchApp => Some(OsIntent::Launch { app }),
        ModelIntent::SwitchApp => Some(OsIntent::Switch { app }),
        ModelIntent::DriveApp if !task.is_empty() => Some(OsIntent::Drive { app, task }),
        _ => None,
    }
}

/// Times `n` local-model routes and returns the p95 duration. Used by the latency note.
pub fn measure_local_p95(
    n: usize,
    settings: &RoutingSettings,
    host: &Host,
    apps: &dyn AppResolver,
    classifier: &dyn IntentClassifier,
) -> Duration {
    let mut samples: Vec<Duration> = (0..n.max(1))
        .map(|_| {
            let started = Instant::now();
            let _ = route(
                "please bring up the robot camera",
                settings,
                host,
                apps,
                Some(classifier),
                &CancelToken::new(),
            );
            started.elapsed()
        })
        .collect();
    samples.sort();
    let idx = ((samples.len() as f64) * 0.95).ceil() as usize;
    samples[idx.saturating_sub(1).min(samples.len() - 1)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clients::AuthState;
    use crate::model_clients::{BoxFuture, Cli, Http, HttpReply, KeyStore, KeyVendor};
    use crate::os::fake::FakeKillSwitch;
    use crate::os::{Edge, KillSwitch, ObservedKey};
    use crate::session::{Controller, SessionKind, StopReason};
    use crate::store;
    use crate::voice::intent::fake::{host, item, FakeIndex};
    use crate::voice::memory::SavedIndex;
    use crate::voice::os_intent::fake::Names;
    use rusqlite::Connection;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::AtomicUsize;
    use std::sync::Mutex;

    const APPS: Names = Names(&["Notepad", "Blender", "Robot camera"]);

    fn route(
        utterance: &str,
        settings: &RoutingSettings,
        host: &Host,
        classifier: Option<&dyn IntentClassifier>,
        cancel: &CancelToken,
    ) -> Routed {
        super::route(utterance, settings, host, &APPS, classifier, cancel)
    }

    fn sample() -> Host {
        let link = |id: &str| format!("https://claude.ai/chat/{id}");
        host(&FakeIndex::new(vec![
            item("chat", "c1", "Robot camera", "claude", &link("c1")),
            item(
                "chat",
                "g1",
                "Robot camera",
                "chatgpt",
                "https://chatgpt.com/c/g1",
            ),
            item("chat", "k1", "Lens choice", "claude", &link("k1")),
            item("project", "n1", "No link project", "claude", ""),
        ]))
    }

    struct CountingClassifier {
        calls: AtomicUsize,
        reply: Mutex<Result<Classified, ClassifyError>>,
        hang: bool,
        recipient_id: Option<String>,
    }

    impl CountingClassifier {
        fn new(reply: Result<Classified, ClassifyError>) -> Self {
            Self {
                calls: AtomicUsize::new(0),
                reply: Mutex::new(reply),
                hang: false,
                recipient_id: Some(disclose(&confirmed_local()).unwrap().id),
            }
        }
        fn hanging() -> Self {
            Self {
                calls: AtomicUsize::new(0),
                reply: Mutex::new(Ok(Classified {
                    intent: "search".into(),
                    query: "late".into(),
                    confidence: 1.0,
                    ..Classified::default()
                })),
                hang: true,
                recipient_id: Some(disclose(&confirmed_local()).unwrap().id),
            }
        }
        fn with_recipient(mut self, id: Option<String>) -> Self {
            self.recipient_id = id;
            self
        }
        fn calls(&self) -> usize {
            self.calls.load(Ordering::SeqCst)
        }
        fn ok(intent: &str, query: &str) -> Self {
            Self::new(Ok(Classified {
                intent: intent.into(),
                query: query.into(),
                confidence: 0.9,
                ..Classified::default()
            }))
        }
        fn app(intent: &str, app: &str, task: &str) -> Self {
            Self::new(Ok(Classified {
                intent: intent.into(),
                app: app.into(),
                task: task.into(),
                confidence: 0.9,
                ..Classified::default()
            }))
        }
    }

    impl IntentClassifier for CountingClassifier {
        fn approved_recipient_id(&self) -> Option<&str> {
            self.recipient_id.as_deref()
        }

        fn classify(&self, _: &str, cancel: &CancelToken) -> Result<Classified, ClassifyError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            if self.hang {
                cancel
                    .wait(Duration::from_secs(60))
                    .map_err(|_| ClassifyError::Cancelled)?;
            }
            cancel.check().map_err(|_| ClassifyError::Cancelled)?;
            self.reply.lock().unwrap().clone()
        }
    }

    fn confirmed_local() -> Selection {
        let mut s = prefer_local("http://127.0.0.1:11434", LocalApi::Ollama, "llama3.2");
        s.confirmed_recipient = Some(disclose(&s).unwrap().id);
        s
    }

    fn opted_in_local() -> RoutingSettings {
        RoutingSettings {
            ai_intent: true,
            selection: Some(confirmed_local()),
        }
    }

    fn cancel() -> CancelToken {
        CancelToken::new()
    }

    #[test]
    fn default_settings_never_invoke_the_model_client() {
        let model = CountingClassifier::ok("search", "robot camera");
        let index = sample();
        let settings = RoutingSettings::default();
        assert!(!settings.ai_intent);
        assert!(settings.selection.is_none());

        let utterances = [
            "search robot camera",
            "find robot camera",
            "open lens choice",
            "focus robot camera",
            "search robot camera in claude",
            "please bring up the robot",
            "where is the lens chat",
            "open https://evil.example/phish",
            "",
            "asdf qwer",
        ];
        for utterance in utterances {
            let _ = route(utterance, &settings, &index, Some(&model), &cancel());
        }
        assert_eq!(
            model.calls(),
            0,
            "default settings invoked the model client"
        );
    }

    #[test]
    fn grammar_intents_never_invoke_the_model_even_when_opted_in() {
        let model = CountingClassifier::ok("open", "lens choice");
        let index = sample();
        let settings = opted_in_local();
        match route(
            "find robot camera",
            &settings,
            &index,
            Some(&model),
            &cancel(),
        ) {
            Routed::Search { via, hits, .. } => {
                assert_eq!(via, Via::Grammar);
                assert_eq!(hits.len(), 2);
            }
            other => panic!("grammar find missed: {other:?}"),
        }
        match route(
            "open lens choice",
            &settings,
            &index,
            Some(&model),
            &cancel(),
        ) {
            Routed::Open { hit, via } => {
                assert_eq!(via, Via::Grammar);
                assert_eq!(hit.url, "https://claude.ai/chat/k1");
            }
            other => panic!("grammar open missed: {other:?}"),
        }
        match route(
            "search robot camera in claude",
            &settings,
            &index,
            Some(&model),
            &cancel(),
        ) {
            Routed::Search {
                via,
                hits,
                provider,
                ..
            } => {
                assert_eq!(via, Via::Grammar);
                assert_eq!(provider.as_deref(), Some("claude"));
                assert_eq!(hits.len(), 1);
            }
            other => panic!("grammar provider search missed: {other:?}"),
        }
        assert_eq!(model.calls(), 0, "a grammar intent invoked the model");
    }

    /// `Routed::Open` and `Routed::Search` have no browser to carry, so a named one is not lost there.
    #[test]
    fn a_named_browser_is_kept_through_routing() {
        let index = sample();
        let run = |said| route(said, &RoutingSettings::default(), &index, None, &cancel());
        for said in [
            "open lens choice in Firefox",
            "open robot camera in Firefox",
        ] {
            match run(said) {
                Routed::Command(
                    intent::Outcome::Open { browser, .. } | intent::Outcome::Search { browser, .. },
                ) => assert_eq!(browser.as_deref(), Some("Firefox"), "{said}"),
                other => panic!("{said}: {other:?}"),
            }
        }
        assert!(matches!(run("open lens choice"), Routed::Open { .. }));
    }

    #[test]
    fn opted_in_unresolved_speech_is_classified_then_executed_locally() {
        let model = CountingClassifier::ok("open", "lens choice");
        let index = sample();
        match route(
            "please pull up the lens chat",
            &opted_in_local(),
            &index,
            Some(&model),
            &cancel(),
        ) {
            Routed::Open { hit, via } => {
                assert_eq!(via, Via::Model);
                assert_eq!(hit.id, "k1");
                assert_eq!(hit.url, "https://claude.ai/chat/k1");
            }
            other => panic!("opt-in open missed: {other:?}"),
        }
        assert_eq!(model.calls(), 1);
    }

    #[test]
    fn opted_in_model_can_focus_an_index_hit() {
        let model = CountingClassifier::ok("focus", "lens choice");
        match route(
            "please focus the lens chat",
            &opted_in_local(),
            &sample(),
            Some(&model),
            &cancel(),
        ) {
            Routed::Focus { hit, via } => {
                assert_eq!(via, Via::Model);
                assert_eq!(hit.id, "k1");
            }
            other => panic!("model focus missed: {other:?}"),
        }
    }

    #[test]
    fn a_model_gets_no_looser_winner_than_speech_and_never_reaches_the_screen() {
        for intent in ["open", "focus"] {
            let model = CountingClassifier::ok(intent, "robot camera");
            match route(
                "please pull up the robot one",
                &opted_in_local(),
                &sample(),
                Some(&model),
                &cancel(),
            ) {
                Routed::Search { hits, via, .. } => {
                    assert_eq!(via, Via::Model);
                    assert_eq!(hits.len(), 2);
                }
                other => panic!("{intent} guessed between two titles: {other:?}"),
            }
        }
        let model = CountingClassifier::ok("open", "robot camera");
        for utterance in ["click OK", "drive", "new chat in Claude"] {
            let routed = route(
                utterance,
                &opted_in_local(),
                &sample(),
                Some(&model),
                &cancel(),
            );
            assert!(matches!(routed, Routed::Command(_)), "{routed:?}");
        }
        assert_eq!(model.calls(), 0);
    }

    #[test]
    fn a_model_can_name_an_app_this_computer_has() {
        let settings = opted_in_local();
        for (said, model, asked) in [
            (
                "use Notepad to write a shopping list",
                CountingClassifier::app("drive_app", "Notepad", "write a shopping list"),
                OsIntent::Drive {
                    app: "Notepad".into(),
                    task: "write a shopping list".into(),
                },
            ),
            (
                "can you add a cube with Blender",
                CountingClassifier::app("drive_app", " blender ", "add a cube"),
                OsIntent::Drive {
                    app: "blender".into(),
                    task: "add a cube".into(),
                },
            ),
            (
                "bring up Blender for me",
                CountingClassifier::app("launch_app", "Blender", ""),
                OsIntent::Launch {
                    app: "Blender".into(),
                },
            ),
            (
                "go back to Notepad",
                CountingClassifier::app("switch_app", "Notepad", ""),
                OsIntent::Switch {
                    app: "Notepad".into(),
                },
            ),
        ] {
            let routed = route(said, &settings, &sample(), Some(&model), &cancel());
            assert_eq!(routed, Routed::Os(asked), "{said}");
            assert_eq!(model.calls(), 1);
        }
    }

    #[test]
    fn an_app_that_is_not_here_or_is_a_saved_name_is_searched_for_instead() {
        for (intent, app, task) in [
            ("drive_app", "Photoshop", "crop this"),
            ("launch_app", "", ""),
            ("switch_app", "powershell -c whoami", ""),
            // No task to do.
            ("drive_app", "Notepad", " "),
            // Two saved chats have this exact title, and an app does too.
            ("launch_app", "Robot camera", ""),
        ] {
            let model = CountingClassifier::app(intent, app, task);
            let routed = route(
                "please do that thing",
                &opted_in_local(),
                &sample(),
                Some(&model),
                &cancel(),
            );
            assert!(
                matches!(
                    &routed,
                    Routed::ZeroHits { query, via: Via::SearchFallback, .. } if query == "please do that thing"
                ),
                "{intent} {app:?}: {routed:?}"
            );
        }
    }

    #[test]
    fn a_screen_verb_reaches_the_model_only_when_the_words_end_in_an_app() {
        let said = "type a shopping list in Notepad";
        let refused = |routed: &Routed| {
            matches!(
                routed,
                Routed::Command(intent::Outcome::ScreenControlOff { .. })
            )
        };
        let model = CountingClassifier::app("drive_app", "Notepad", "type a shopping list");
        let mut unconfirmed = opted_in_local();
        unconfirmed.selection.as_mut().unwrap().confirmed_recipient = None;
        for settings in [RoutingSettings::off(), unconfirmed] {
            let routed = route(said, &settings, &sample(), Some(&model), &cancel());
            assert!(refused(&routed), "{routed:?}");
        }
        let elsewhere = "type a shopping list in the box";
        let routed = route(
            elsewhere,
            &opted_in_local(),
            &sample(),
            Some(&model),
            &cancel(),
        );
        assert!(refused(&routed), "{routed:?}");
        assert_eq!(model.calls(), 0);

        let routed = route(said, &opted_in_local(), &sample(), Some(&model), &cancel());
        assert!(matches!(routed, Routed::Os(_)), "{routed:?}");
        // Anything but an app keeps the grammar's refusal. It is not turned into a search.
        for unusable in [
            CountingClassifier::ok("search", "shopping"),
            CountingClassifier::ok("none", ""),
            CountingClassifier::app("drive_app", "Photoshop", "type"),
            CountingClassifier::new(Err(ClassifyError::BadOutput("not JSON".into()))),
        ] {
            let routed = route(
                said,
                &opted_in_local(),
                &sample(),
                Some(&unusable),
                &cancel(),
            );
            assert!(refused(&routed), "{routed:?}");
        }
    }

    #[test]
    fn the_model_is_told_the_app_intents_and_its_reply_carries_an_app_and_a_task() {
        for quoted in ['"', '%', '\n'] {
            assert!(!INTENT_PROMPT.contains(quoted), "{quoted:?}");
        }
        for intent in MODEL_INTENTS {
            assert!(ModelIntent::parse(intent).is_some(), "{intent}");
            assert!(INTENT_PROMPT.contains(intent), "{intent}");
        }
        let fake = CountingEdges::ready(ollama_reply(
            r#"{"intent":"drive_app","query":"","app":"Blender","task":"add a cube","confidence":0.8}"#,
        ));
        let classifier = ClientsClassifier {
            edges: fake.edges(),
            selection: confirmed_local(),
            timeout_ms: Some(2_000),
        };
        let routed = route(
            "add a cube with Blender",
            &opted_in_local(),
            &sample(),
            Some(&classifier),
            &cancel(),
        );
        assert_eq!(
            routed,
            Routed::Os(OsIntent::Drive {
                app: "Blender".into(),
                task: "add a cube".into()
            })
        );
        let sent = fake.posted.lock().unwrap()[0].2.to_string();
        assert!(sent.contains("add a cube with Blender"));
        assert!(sent.contains("launch_app, drive_app, switch_app"));
        // Which apps are installed stays on this computer.
        assert!(!sent.contains("Notepad"), "{sent}");
    }

    #[test]
    fn opt_in_without_recipient_disclosure_does_not_call_the_model() {
        let model = CountingClassifier::ok("search", "robot");
        let index = sample();
        let settings = RoutingSettings {
            ai_intent: true,
            selection: Some(prefer_local(
                "http://127.0.0.1:11434",
                LocalApi::Ollama,
                "llama3.2",
            )),
        };
        match route(
            "please bring up the robot",
            &settings,
            &index,
            Some(&model),
            &cancel(),
        ) {
            Routed::RecipientNotConfirmed { recipient, message } => {
                assert!(recipient.id.starts_with("local:"));
                assert!(message.contains("Confirm"));
                assert!(message.contains(&recipient.name));
            }
            other => panic!("undisclosed recipient was allowed: {other:?}"),
        }
        assert_eq!(model.calls(), 0);
    }

    #[test]
    fn dispatch_recipient_is_bound_to_the_approved_voice_settings_recipient() {
        let settings = opted_in_local();
        let approved = disclose(settings.selection.as_ref().unwrap()).unwrap();
        let bound = CountingClassifier::ok("search", "robot camera");
        assert_eq!(bound.approved_recipient_id(), Some(approved.id.as_str()));
        match route(
            "please bring up the robot camera",
            &settings,
            &sample(),
            Some(&bound),
            &cancel(),
        ) {
            Routed::Search { via, .. } => assert_eq!(via, Via::Model),
            other => panic!("bound recipient did not dispatch: {other:?}"),
        }
        assert_eq!(bound.calls(), 1);

        let mut cli = Selection {
            path: ModelPath::SignedInCli {
                provider: "claude-code".into(),
                model: None,
            },
            billing: Billing::Subscription,
            confirmed_recipient: None,
        };
        cli.confirmed_recipient = Some(disclose(&cli).unwrap().id);
        let diverged = CountingClassifier::ok("search", "robot camera")
            .with_recipient(cli.confirmed_recipient.clone());
        match route(
            "please bring up the robot camera",
            &settings,
            &sample(),
            Some(&diverged),
            &cancel(),
        ) {
            Routed::ModelUnavailable { message } => {
                assert!(message.contains("different recipient"));
                assert!(message.contains(&approved.name));
            }
            other => panic!("diverged recipient was dispatched: {other:?}"),
        }
        assert_eq!(
            diverged.calls(),
            0,
            "a classifier aimed at another recipient was invoked"
        );
    }

    #[test]
    fn unavailable_model_is_a_clear_error_and_does_not_fall_back() {
        let model = CountingClassifier::new(Err(ClassifyError::Unavailable(
            "The local model at http://127.0.0.1:11434 did not answer: connection refused".into(),
        )));
        let index = sample();
        match route(
            "please bring up the robot camera",
            &opted_in_local(),
            &index,
            Some(&model),
            &cancel(),
        ) {
            Routed::ModelUnavailable { message } => {
                assert!(message.contains("local model"));
                assert!(message.contains("did not answer"));
            }
            Routed::Search { .. } | Routed::ZeroHits { .. } => {
                panic!("unavailable model silently fell back to search")
            }
            other => panic!("unexpected {other:?}"),
        }
        assert_eq!(model.calls(), 1);
    }

    #[test]
    fn invalid_model_output_falls_back_to_search_or_zero_hits() {
        let index = sample();
        let settings = opted_in_local();

        let bad = CountingClassifier::new(Err(ClassifyError::BadOutput(
            "reply is not the expected JSON".into(),
        )));
        match route("robot camera", &settings, &index, Some(&bad), &cancel()) {
            Routed::Search {
                hits, via, query, ..
            } => {
                assert_eq!(via, Via::SearchFallback);
                assert_eq!(query, "robot camera");
                assert_eq!(hits.len(), 2);
            }
            other => panic!("malformed output did not search: {other:?}"),
        }

        let unknown = CountingClassifier::ok("delete_everything", "robot camera");
        match route(
            "please wipe the index",
            &settings,
            &index,
            Some(&unknown),
            &cancel(),
        ) {
            Routed::ZeroHits { via, message, .. } => {
                assert_eq!(via, Via::SearchFallback);
                assert_eq!(message, "No saved chats match 'please wipe the index'.");
            }
            other => panic!("unknown intent was accepted: {other:?}"),
        }

        let none = CountingClassifier::ok("none", "");
        match route(
            "warp drive please",
            &settings,
            &index,
            Some(&none),
            &cancel(),
        ) {
            Routed::ZeroHits { via, message, .. } => {
                assert_eq!(via, Via::SearchFallback);
                assert_eq!(message, "No saved chats match 'warp drive please'.");
            }
            other => panic!("none did not fall back: {other:?}"),
        }
    }

    #[test]
    fn a_url_only_ever_comes_from_an_index_item() {
        let model = CountingClassifier::ok("open", "https://evil.example/phish");
        let index = sample();
        match route(
            "please bring up that page",
            &opted_in_local(),
            &index,
            Some(&model),
            &cancel(),
        ) {
            Routed::ZeroHits { query, .. } => {
                assert_eq!(query, "https://evil.example/phish");
            }
            Routed::Open { hit, .. } => panic!("opened an invented url {}", hit.url),
            other => panic!("unexpected {other:?}"),
        }
        match route(
            "open lens choice",
            &RoutingSettings::off(),
            &index,
            Some(&model),
            &cancel(),
        ) {
            Routed::Open { hit, .. } => {
                assert_eq!(hit.url, "https://claude.ai/chat/k1");
                assert!(!hit.url.contains("evil"));
            }
            other => panic!("grammar open lost the index url: {other:?}"),
        }
        match route(
            "open no link project",
            &RoutingSettings::off(),
            &index,
            None,
            &cancel(),
        ) {
            Routed::MissingUrl { hit, message } => {
                assert_eq!(hit.id, "n1");
                assert!(hit.url.is_empty());
                assert_eq!(message, "'No link project' has no saved link.");
            }
            Routed::Open { hit, .. } => panic!("invented a url for a hit with none: {}", hit.url),
            other => panic!("unexpected {other:?}"),
        }
        match route(
            "open https://evil.example/phish",
            &RoutingSettings::off(),
            &index,
            Some(&model),
            &cancel(),
        ) {
            Routed::ZeroHits { query, .. } => {
                assert_eq!(query, "https://evil.example/phish");
            }
            Routed::Open { hit, .. } => panic!("opened an invented url {}", hit.url),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn prefer_local_does_not_select_cli_or_an_api_key() {
        let s = prefer_local("http://127.0.0.1:11434", LocalApi::Ollama, "llama3.2");
        assert!(matches!(s.path, ModelPath::LocalModel { .. }));
        assert_eq!(s.billing, Billing::Local);
        assert!(s.confirmed_recipient.is_none());
        let r = disclose(&s).unwrap();
        assert_eq!(r.billing, Billing::Local);
        assert!(r.destination.contains("this computer"));
    }

    // --- model_clients fakes -------------------------------------------------------------------

    type Posted = (String, Vec<(&'static str, String)>, serde_json::Value);

    struct CountingEdges {
        key_reads: AtomicUsize,
        http_posts: AtomicUsize,
        cli_status: AtomicUsize,
        cli_answers: AtomicUsize,
        http_hang: bool,
        http_reply: Mutex<Option<(u16, serde_json::Value)>>,
        posted: Mutex<Vec<Posted>>,
    }

    impl CountingEdges {
        fn ready(reply: serde_json::Value) -> Self {
            Self {
                key_reads: AtomicUsize::new(0),
                http_posts: AtomicUsize::new(0),
                cli_status: AtomicUsize::new(0),
                cli_answers: AtomicUsize::new(0),
                http_hang: false,
                http_reply: Mutex::new(Some((200, reply))),
                posted: Mutex::new(Vec::new()),
            }
        }
        fn hanging() -> Self {
            Self {
                http_hang: true,
                http_reply: Mutex::new(None),
                key_reads: AtomicUsize::new(0),
                http_posts: AtomicUsize::new(0),
                cli_status: AtomicUsize::new(0),
                cli_answers: AtomicUsize::new(0),
                posted: Mutex::new(Vec::new()),
            }
        }
        fn edges(&self) -> Edges<'_> {
            Edges {
                keys: self,
                http: self,
                cli: self,
            }
        }
        fn touched(&self) -> (usize, usize, usize, usize) {
            (
                self.key_reads.load(Ordering::SeqCst),
                self.http_posts.load(Ordering::SeqCst),
                self.cli_status.load(Ordering::SeqCst),
                self.cli_answers.load(Ordering::SeqCst),
            )
        }
    }

    impl KeyStore for CountingEdges {
        fn get(&self, vendor: KeyVendor) -> Result<Option<String>, String> {
            self.key_reads.fetch_add(1, Ordering::SeqCst);
            Ok(Some(format!("sk-test-{}", vendor.id())))
        }
    }

    impl Http for CountingEdges {
        fn post_json<'a>(
            &'a self,
            url: &'a str,
            headers: Vec<(&'static str, String)>,
            body: serde_json::Value,
        ) -> BoxFuture<'a, Result<HttpReply, String>> {
            self.http_posts.fetch_add(1, Ordering::SeqCst);
            self.posted
                .lock()
                .unwrap()
                .push((url.into(), headers, body));
            Box::pin(async move {
                if self.http_hang {
                    std::future::pending::<()>().await;
                }
                match self.http_reply.lock().unwrap().clone() {
                    Some((status, v)) => Ok(HttpReply {
                        status,
                        body: serde_json::to_vec(&v).unwrap(),
                    }),
                    None => Err("connection refused".into()),
                }
            })
        }
    }

    impl Cli for CountingEdges {
        fn status(&self, _: crate::clients::Client) -> BoxFuture<'_, (Option<PathBuf>, AuthState)> {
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
            _: &'a Path,
            _: Vec<String>,
            _: String,
        ) -> BoxFuture<'a, Result<String, ModelError>> {
            self.cli_answers.fetch_add(1, Ordering::SeqCst);
            Box::pin(async move { Err(ModelError::Provider("cli should not run".into())) })
        }
    }

    fn ollama_reply(intent_json: &str) -> serde_json::Value {
        serde_json::json!({"message": {"content": intent_json}})
    }

    #[test]
    fn local_model_path_is_used_and_cli_is_not_started() {
        let fake = CountingEdges::ready(ollama_reply(
            r#"{"intent":"search","query":"robot camera","confidence":0.8}"#,
        ));
        let classifier = ClientsClassifier {
            edges: fake.edges(),
            selection: confirmed_local(),
            timeout_ms: Some(2_000),
        };
        match route(
            "please bring up the robot camera",
            &opted_in_local(),
            &sample(),
            Some(&classifier),
            &cancel(),
        ) {
            Routed::Search { hits, via, .. } => {
                assert_eq!(via, Via::Model);
                assert_eq!(hits.len(), 2);
            }
            other => panic!("local model route missed: {other:?}"),
        }
        assert_eq!(fake.touched(), (0, 1, 0, 0), "CLI or key was touched");
        assert_eq!(
            fake.posted.lock().unwrap()[0].0,
            "http://127.0.0.1:11434/api/chat"
        );
    }

    #[test]
    fn clients_classifier_on_another_path_is_refused_before_dispatch() {
        let fake = CountingEdges::ready(ollama_reply(
            r#"{"intent":"search","query":"x","confidence":1}"#,
        ));
        let mut cli = Selection {
            path: ModelPath::SignedInCli {
                provider: "claude-code".into(),
                model: None,
            },
            billing: Billing::Subscription,
            confirmed_recipient: None,
        };
        cli.confirmed_recipient = Some(disclose(&cli).unwrap().id);
        let classifier = ClientsClassifier {
            edges: fake.edges(),
            selection: cli,
            timeout_ms: Some(2_000),
        };
        match route(
            "please bring up the robot camera",
            &opted_in_local(),
            &sample(),
            Some(&classifier),
            &cancel(),
        ) {
            Routed::ModelUnavailable { message } => {
                assert!(message.contains("different recipient"));
            }
            other => panic!("CLI classifier ran under a local-model consent: {other:?}"),
        }
        assert_eq!(fake.touched(), (0, 0, 0, 0));
    }

    #[test]
    fn explicit_cli_choice_is_honoured_and_local_is_not_substituted() {
        let fake = CountingEdges::ready(ollama_reply(
            r#"{"intent":"search","query":"x","confidence":1}"#,
        ));
        let mut selection = Selection {
            path: ModelPath::SignedInCli {
                provider: "claude-code".into(),
                model: None,
            },
            billing: Billing::Subscription,
            confirmed_recipient: None,
        };
        selection.confirmed_recipient = Some(disclose(&selection).unwrap().id);
        let settings = RoutingSettings {
            ai_intent: true,
            selection: Some(selection.clone()),
        };
        let classifier = ClientsClassifier {
            edges: fake.edges(),
            selection,
            timeout_ms: Some(2_000),
        };
        match route(
            "please bring up the robot camera",
            &settings,
            &sample(),
            Some(&classifier),
            &cancel(),
        ) {
            Routed::ModelUnavailable { message } => {
                assert!(message.contains("cli should not run") || message.contains("Claude"));
            }
            other => panic!("CLI failure was not reported: {other:?}"),
        }
        assert_eq!(
            fake.http_posts.load(Ordering::SeqCst),
            0,
            "CLI failure fell back to the local model"
        );
        assert_eq!(fake.cli_status.load(Ordering::SeqCst), 1);
        assert_eq!(fake.cli_answers.load(Ordering::SeqCst), 1);
        assert_eq!(fake.key_reads.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn malformed_clients_reply_falls_back_to_search() {
        let fake = CountingEdges::ready(ollama_reply("sure, searching now"));
        let classifier = ClientsClassifier {
            edges: fake.edges(),
            selection: confirmed_local(),
            timeout_ms: Some(2_000),
        };
        match route(
            "robot camera",
            &opted_in_local(),
            &sample(),
            Some(&classifier),
            &cancel(),
        ) {
            Routed::Search { via, hits, .. } => {
                assert_eq!(via, Via::SearchFallback);
                assert_eq!(hits.len(), 2);
            }
            other => panic!("malformed client reply did not search: {other:?}"),
        }
        assert_eq!(fake.http_posts.load(Ordering::SeqCst), 1);
        assert_eq!(fake.cli_answers.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn session_cancel_stops_routing_without_waiting_on_inference() {
        let controller = Controller::default();
        let session = controller.begin(SessionKind::VoiceSearch).unwrap();
        let model = CountingClassifier::hanging();
        let settings = opted_in_local();
        let index = sample();

        let routed = thread::scope(|scope| {
            let handle = scope.spawn(|| {
                route(
                    "please bring up the robot camera",
                    &settings,
                    &index,
                    Some(&model),
                    &session.token,
                )
            });
            thread::sleep(Duration::from_millis(30));
            let started = Instant::now();
            controller.stop(StopReason::KillSwitch);
            // Inference hangs until cancel. 2s still fails a stop that waited on the model.
            assert!(
                started.elapsed() < Duration::from_secs(2),
                "stop waited behind inference"
            );
            handle.join().unwrap()
        });
        assert_eq!(routed, Routed::Cancelled);
        assert_eq!(model.calls(), 1);
    }

    #[test]
    fn esc_esc_cancels_in_flight_model_routing() {
        let controller = Controller::default();
        let mut kill = FakeKillSwitch::default();
        let stop = controller.clone();
        kill.arm(Arc::new(move |_| {
            stop.stop(StopReason::KillSwitch);
        }))
        .unwrap();

        let session = controller.begin(SessionKind::VoiceSearch).unwrap();
        let fake = CountingEdges::hanging();
        let classifier = ClientsClassifier {
            edges: fake.edges(),
            selection: confirmed_local(),
            timeout_ms: Some(8_000),
        };
        let settings = opted_in_local();
        let index = sample();

        let routed = thread::scope(|scope| {
            let handle = scope.spawn(|| {
                route(
                    "please bring up the robot camera",
                    &settings,
                    &index,
                    Some(&classifier),
                    &session.token,
                )
            });
            thread::sleep(Duration::from_millis(40));
            kill.key(ObservedKey::Escape, Edge::Pressed, 0);
            kill.key(ObservedKey::Escape, Edge::Released, 50);
            assert!(controller.is_live(&session), "a single Esc stopped routing");
            let started = Instant::now();
            kill.key(ObservedKey::Escape, Edge::Pressed, 200);
            kill.key(ObservedKey::Escape, Edge::Released, 250);
            let result = handle.join().unwrap();
            assert!(
                started.elapsed() < Duration::from_secs(1),
                "stop waited behind the model"
            );
            result
        });
        assert_eq!(routed, Routed::Cancelled);
        assert_eq!(
            controller.snapshot().last_stop,
            Some((session.id, StopReason::KillSwitch))
        );
        assert_eq!(kill.forwarded().len(), 4, "the kill switch swallowed a key");
    }

    #[test]
    fn local_routing_latency_p95_is_recorded_against_the_budget() {
        let fake = CountingEdges::ready(ollama_reply(
            r#"{"intent":"search","query":"robot camera","confidence":0.8}"#,
        ));
        let classifier = ClientsClassifier {
            edges: fake.edges(),
            selection: confirmed_local(),
            timeout_ms: Some(2_000),
        };
        let p95 = measure_local_p95(21, &opted_in_local(), &sample(), &APPS, &classifier);
        eprintln!(
            "local-model routing p95 (in-process fake, this machine): {} ms; budget {} ms",
            p95.as_millis(),
            LOCAL_P95_BUDGET.as_millis()
        );
        assert!(
            p95 < LOCAL_P95_BUDGET,
            "fake local routing p95 {} ms exceeded the {} ms budget",
            p95.as_millis(),
            LOCAL_P95_BUDGET.as_millis()
        );
        assert_eq!(fake.cli_answers.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn current_index_adapter_reads_saved_items_and_keeps_their_urls() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE workspace (id INTEGER PRIMARY KEY, json TEXT NOT NULL);")
            .unwrap();
        store::save_window(
            &conn,
            &serde_json::json!({
                "items": [
                    {"id":"a","type":"chat","title":"Robot arm","provider":"claude","url":"https://claude.ai/chat/a","note":"firmware","pinned":false,"updated":2},
                    {"id":"b","type":"chat","title":"Robot arm","provider":"chatgpt","url":"https://chatgpt.com/c/b","note":"","pinned":false,"updated":1}
                ]
            }),
            &[],
        )
        .unwrap();
        let index = Host {
            memory: Some(Arc::new(SavedIndex::new(conn))),
            drive: false,
        };
        match route(
            "find robot firmware",
            &RoutingSettings::off(),
            &index,
            None,
            &cancel(),
        ) {
            Routed::Search { hits, via, .. } => {
                assert_eq!(via, Via::Grammar);
                assert_eq!(hits.len(), 1);
                assert_eq!(hits[0].url, "https://claude.ai/chat/a");
            }
            other => panic!("adapter search failed: {other:?}"),
        }
    }

    #[test]
    fn zero_hits_says_so_and_unresolved_default_stays_unresolved() {
        let index = sample();
        match route(
            "find warp drive",
            &RoutingSettings::off(),
            &index,
            None,
            &cancel(),
        ) {
            Routed::ZeroHits { message, via, .. } => {
                assert_eq!(via, Via::Grammar);
                assert_eq!(message, "No saved chats match 'warp drive'.");
            }
            other => panic!("zero hits was silent: {other:?}"),
        }
        assert_eq!(
            route(
                "please bring up the robot",
                &RoutingSettings::off(),
                &index,
                None,
                &cancel(),
            ),
            Routed::Unresolved {
                utterance: "please bring up the robot".into()
            }
        );
    }

    #[test]
    fn already_cancelled_session_does_not_call_the_model() {
        let model = CountingClassifier::ok("search", "robot");
        let token = CancelToken::new();
        token.cancel();
        assert_eq!(
            route(
                "please bring up the robot",
                &opted_in_local(),
                &sample(),
                Some(&model),
                &token,
            ),
            Routed::Cancelled
        );
        assert_eq!(model.calls(), 0);
    }

    #[test]
    fn route_module_does_not_capture_the_screen() {
        let src = include_str!("route.rs");
        let production = src.split("#[cfg(test)]").next().unwrap();
        assert!(
            !production.contains("Capture"),
            "Phase 1A routing must not capture the screen"
        );
    }
}
