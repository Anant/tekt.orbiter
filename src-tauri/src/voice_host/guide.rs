//! IPC adapter for Guide. The window supplies the words of the question and, later, the number of
//! a step. The app, the window, the model and every position are resolved here. Nothing in this
//! file can click, type, focus or open anything, and a test below keeps it so.
use super::{lock, EscapeHold, VoiceHost};
use crate::assist::drive::safety::EXCLUDED;
use crate::assist::guide::{
    hold_pointer, run_guide_turn, Answer, Ask, Down, GuideError, GuideOutcome, POINTER_MAX,
};
use crate::assist::{MultimodalPlannerModel, OfferedModel};
use crate::model_clients::{self, Billing, Recipient, Selection};
use crate::os::capture::{AppIdentity, AssistCapture, Exclusions};
use crate::os::{self, platform, switcher, CaptureError, GuideOverlay, PermittedCapture};
use crate::session::{CancelToken, Controller, Phase, Session, SessionKind, StopReason};
use crate::voice_settings::{ModelSettings, VoiceSettings};
use rusqlite::Connection;
use serde::Serialize;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

const MAX_REQUEST_CHARS: usize = 500;
const SHOW_TIMEOUT: Duration = Duration::from_secs(3);
pub const POINTER_EVENT: &str = "guide:pointer";
const WRONG_WINDOW: &str = "Guide is available in the companion only.";
const MOVED: &str = "The window you asked about moved or is no longer in front. Ask again.";
const LOWERED: &str = "The pointer is no longer up. Ask again.";

/// The one question waiting for approval and the one pointer on screen. A new question replaces
/// both, and every Stop clears both.
#[derive(Default)]
pub struct Desk(Mutex<Table>);

#[derive(Default)]
struct Table {
    last: u64,
    pending: Option<(u64, Pending)>,
    up: Option<Up>,
}

#[derive(Clone, Debug, PartialEq)]
struct Pending {
    request: String,
    permitted: PermittedCapture,
    selection: Selection,
}

struct Up {
    id: u64,
    stop: CancelToken,
    asks: Sender<Ask>,
}

impl Desk {
    fn offer(&self, pending: Pending) -> u64 {
        self.clear();
        let mut table = lock(&self.0);
        table.last += 1;
        let id = table.last;
        table.pending = Some((id, pending));
        id
    }

    /// One approval takes one picture, so the question is gone once taken.
    fn take(&self, id: u64) -> Option<Pending> {
        let mut table = lock(&self.0);
        match table.pending.take() {
            Some((held, pending)) if held == id => Some(pending),
            other => {
                table.pending = other;
                None
            }
        }
    }

    pub(super) fn raise(&self, id: u64) -> (CancelToken, Receiver<Ask>) {
        let (asks, asked) = std::sync::mpsc::channel();
        let stop = CancelToken::new();
        let up = Up {
            id,
            stop: stop.clone(),
            asks,
        };
        if let Some(old) = lock(&self.0).up.replace(up) {
            old.stop.cancel();
        }
        (stop, asked)
    }

    fn asks(&self, id: u64) -> Option<Sender<Ask>> {
        let table = lock(&self.0);
        let up = table.up.as_ref().filter(|up| up.id == id)?;
        Some(up.asks.clone())
    }

    fn lowered(&self, id: u64) {
        let mut table = lock(&self.0);
        if table.up.as_ref().is_some_and(|up| up.id == id) {
            table.up = None;
        }
    }

    /// Only cancels. The worker that owns the overlay hides it, so this is safe on the hook thread.
    pub fn clear(&self) {
        let mut table = lock(&self.0);
        table.pending = None;
        if let Some(up) = table.up.take() {
            up.stop.cancel();
        }
    }
}

/// What the user approves before any picture is taken.
#[derive(Serialize, Clone, Debug)]
pub struct Look {
    id: u64,
    app: String,
    disclosure: String,
}

#[derive(Serialize, Clone, Debug)]
pub struct Reply {
    id: u64,
    #[serde(flatten)]
    answer: Answer,
    /// Whether Esc twice reaches Orbiter while another app has the keyboard.
    escape: bool,
}

#[derive(Serialize, Clone, Debug)]
struct Lowered {
    id: u64,
    why: &'static str,
}

/// Step one: names the window and who would receive its picture. Takes no picture and sends
/// nothing.
#[tauri::command]
pub async fn guide_look(
    window: tauri::WebviewWindow,
    app: AppHandle,
    request: String,
) -> Result<Look, String> {
    if window.label() != "main" {
        return Err(WRONG_WINDOW.into());
    }
    let request = question(&request)?;
    if !platform::GUIDES {
        return Err("Guide can look at a window only on Windows for now.".into());
    }
    let (selection, recipient) = saved_permission(&app)?;
    let permitted = platform::guide_target()
        .map_err(|e| words(GuideError::Capture(e)))?
        .ok_or("Open the app you want help with, then ask again.")?;
    let host = app.state::<VoiceHost>();
    let name = app_name(&permitted, &host.guide_excluded)?;
    let id = host.guide.offer(Pending {
        request,
        permitted,
        selection,
    });
    Ok(Look {
        id,
        disclosure: disclosure(&name, &recipient),
        app: name,
    })
}

/// Step two: one picture, one model call, then the pointer stays up until it is stopped, stale or
/// old. Returns as soon as there is an answer to read.
#[tauri::command]
pub async fn guide_start(
    window: tauri::WebviewWindow,
    app: AppHandle,
    id: u64,
) -> Result<Reply, String> {
    if window.label() != "main" {
        return Err(WRONG_WINDOW.into());
    }
    let (tx, rx) = tokio::sync::oneshot::channel();
    start(app, id, tx)?;
    rx.await
        .map_err(|_| "Guide ended unexpectedly. It did not click or type anything.")?
}

fn start(
    app: AppHandle,
    id: u64,
    tx: tokio::sync::oneshot::Sender<Result<Reply, String>>,
) -> Result<(), String> {
    let host = app.state::<VoiceHost>();
    let pending = host
        .guide
        .take(id)
        .ok_or("That question was withdrawn. Ask again.")?;
    // Settings are open to change while the question waits, and the approval named a recipient.
    if saved_permission(&app)?.0 != pending.selection {
        return Err("The Guide & Drive model changed. Ask again.".into());
    }
    if !in_front(&pending.permitted) {
        return Err(MOVED.into());
    }
    let turn = Turn::begin(&host.controller)?;
    let (stop, asks) = host.guide.raise(id);
    let excluded = host.guide_excluded.clone();
    drop(host);
    tauri::async_runtime::spawn_blocking(move || {
        let escape = EscapeHold::hold(&app);
        let mut overlay = os::guide_overlay();
        let mut capture = platform::guide_capture(excluded);
        let model = OfferedModel::new(super::live_edges(), pending.selection);
        let result = turn.run(
            &mut capture,
            &pending.permitted,
            &model,
            overlay.as_mut(),
            &pending.request,
        );
        let desk = || app.state::<VoiceHost>();
        let outcome = match result {
            Ok(outcome) => outcome,
            Err(error) => {
                overlay.hide();
                desk().guide.lowered(id);
                let _ = tx.send(Err(words(error)));
                return;
            }
        };
        let reply = Reply {
            id,
            answer: outcome.answer(),
            escape: escape.armed,
        };
        // Nobody is left to read the answer or to take the pointer down.
        if tx.send(Ok(reply)).is_err() || outcome.shown_cues.is_empty() {
            overlay.hide();
            desk().guide.lowered(id);
            return;
        }
        let down = hold_pointer(
            overlay.as_mut(),
            &pending.permitted,
            &outcome.shown_cues,
            &asks,
            &stop,
            POINTER_MAX,
            || in_front(&pending.permitted),
        );
        desk().guide.lowered(id);
        let _ = app.emit_to("main", POINTER_EVENT, Lowered { id, why: why(down) });
    });
    Ok(())
}

/// Moves the pointer to another step of the answer on screen. No picture, no model call.
#[tauri::command]
pub async fn guide_show(
    window: tauri::WebviewWindow,
    app: AppHandle,
    id: u64,
    cue: usize,
) -> Result<(), String> {
    if window.label() != "main" {
        return Err(WRONG_WINDOW.into());
    }
    let asks = app.state::<VoiceHost>().guide.asks(id).ok_or(LOWERED)?;
    tauri::async_runtime::spawn_blocking(move || {
        let (reply, answer) = std::sync::mpsc::sync_channel(1);
        asks.send(Ask { cue, reply }).map_err(|_| LOWERED)?;
        answer.recv_timeout(SHOW_TIMEOUT).map_err(|_| LOWERED)?
    })
    .await
    .map_err(|_| LOWERED)?
}

#[tauri::command]
pub fn guide_hide(
    window: tauri::WebviewWindow,
    host: tauri::State<'_, VoiceHost>,
) -> Result<(), String> {
    if window.label() != "main" {
        return Err(WRONG_WINDOW.into());
    }
    host.stop_guide();
    Ok(())
}

/// The session of one turn. It ends when dropped, so a panic cannot leave the microphone refused.
struct Turn {
    controller: Controller,
    session: Session,
    reason: StopReason,
}

impl Turn {
    fn begin(controller: &Controller) -> Result<Self, String> {
        let session = controller
            .begin(SessionKind::Guide)
            .map_err(|_| "Finish speaking first.")?;
        controller.set_phase(&session, Phase::Working);
        Ok(Self {
            controller: controller.clone(),
            session,
            reason: StopReason::Indicator,
        })
    }

    fn run(
        mut self,
        capture: &mut AssistCapture,
        permitted: &PermittedCapture,
        model: &dyn MultimodalPlannerModel,
        overlay: &mut dyn GuideOverlay,
        request: &str,
    ) -> Result<GuideOutcome, GuideError> {
        capture.enable_assist()?;
        capture.permit(permitted.target.clone());
        let result = run_guide_turn(
            capture,
            permitted,
            model,
            overlay,
            request,
            freefall_gate::Platform::host(),
            &self.session.token,
        );
        capture.disable_assist();
        if result.is_ok() {
            self.reason = StopReason::Finished;
        }
        result
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        self.controller.end(&self.session, self.reason.clone());
    }
}

fn in_front(permitted: &PermittedCapture) -> bool {
    matches!(platform::guide_target(), Ok(Some(now)) if now == *permitted)
}

fn why(down: Down) -> &'static str {
    match down {
        Down::Stopped => "The pointer is hidden.",
        Down::Moved => {
            "The pointer came down because the window moved or is no longer in front. Ask again to point at it."
        }
        Down::Expired => "The pointer came down after two minutes. Ask again to bring it back.",
    }
}

fn words(error: GuideError) -> String {
    match error {
        GuideError::Capture(CaptureError::Excluded(app)) => {
            format!("{app} is excluded from Guide. No picture was taken.")
        }
        other => other.to_string(),
    }
}

fn question(raw: &str) -> Result<String, String> {
    let text = raw.trim();
    if text.is_empty() {
        return Err("Ask Guide a question first.".into());
    }
    if text.chars().count() > MAX_REQUEST_CHARS {
        return Err(format!(
            "Keep the question under {MAX_REQUEST_CHARS} characters."
        ));
    }
    Ok(text.into())
}

fn saved_permission(app: &AppHandle) -> Result<(Selection, Recipient), String> {
    let db = app
        .try_state::<crate::Database>()
        .ok_or("Settings are not ready yet.")?;
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    allowed(&app.state::<VoiceHost>(), &conn)
}

/// Read again before the approval and before the picture, because Settings are open all the while.
fn allowed(host: &VoiceHost, conn: &Connection) -> Result<(Selection, Recipient), String> {
    let voice = crate::voice_settings::load_voice(conn)?;
    exclude(host, &voice);
    permission(&voice, &crate::voice_settings::load_models(conn)?)
}

/// The user's list only adds to the built-in one. Called with the database held, so that an older
/// read cannot put back a list the user has just added to.
pub fn exclude(host: &VoiceHost, voice: &VoiceSettings) {
    let user = voice.guide_excluded.iter().map(String::as_str);
    host.guide_excluded
        .set(EXCLUDED.iter().copied().chain(user));
}

/// Guide mode in Settings is the standing consent to look at a window at all. It is not the
/// microphone's: a typed question needs none. The model has to be one that was confirmed as a
/// recipient and can take a picture.
fn permission(
    voice: &VoiceSettings,
    models: &ModelSettings,
) -> Result<(Selection, Recipient), String> {
    if !voice.guide {
        return Err("Turn on Guide mode in Settings first.".into());
    }
    let selection = models
        .guide
        .clone()
        .ok_or("Choose a Guide & Drive model in Settings first.")?;
    model_clients::check_guide(&selection).map_err(|e| e.to_string())?;
    let recipient = model_clients::recipient(&selection).map_err(|e| e.to_string())?;
    if selection.confirmed_recipient.as_deref() != Some(recipient.id.as_str()) {
        return Err("Confirm the Guide & Drive model in Settings first.".into());
    }
    Ok((selection, recipient))
}

/// Refuses an excluded app before the user is even asked. The capture checks again, with every
/// process in the window.
fn app_name(permitted: &PermittedCapture, exclusions: &Exclusions) -> Result<String, String> {
    if permitted.app_id.is_empty() {
        return Err("Guide could not tell which app is in front, so it did not look.".into());
    }
    let name = switcher::display_name_for_app_id(&permitted.app_id);
    let owners = [&permitted.app_id, &name].map(|id| AppIdentity {
        app_id: id.clone(),
        pid: 0,
    });
    exclusions
        .check(&owners)
        .map_err(|e| words(GuideError::Capture(e)))?;
    Ok(name)
}

fn disclosure(app: &str, recipient: &Recipient) -> String {
    let mut text = format!(
        "Orbiter will take one picture of the {app} window, with everything visible in it, and send it with your question to {} ({}). {} The picture is not saved on this computer.",
        recipient.name, recipient.destination, recipient.billing_note
    );
    if recipient.billing != Billing::Local {
        text.push_str(&format!(
            " {} may retain your question and the picture under its own retention policy. Orbiter cannot delete them there.",
            recipient.name
        ));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assist::PlanError;
    use crate::model_clients::{KeyVendor, ModelPath, PermittedScreenContext};
    use crate::os::capture::CaptureSource;
    use crate::os::fake::{FakeCaptureSource, FakeGuideOverlay};
    use crate::os::{CaptureTarget, KillTrip};
    use crate::voice::consent::MicConsent;
    use std::sync::Arc;

    fn selection(confirmed: bool) -> Selection {
        let mut selection = Selection {
            path: ModelPath::OwnKey {
                vendor: KeyVendor::Anthropic,
                model: "claude-sonnet-5-6".into(),
            },
            billing: Billing::OwnApiKey,
            confirmed_recipient: None,
        };
        if confirmed {
            selection.confirmed_recipient = Some(model_clients::recipient(&selection).unwrap().id);
        }
        selection
    }

    fn window(app_id: &str) -> PermittedCapture {
        PermittedCapture {
            target: CaptureTarget::Window(7),
            app_id: app_id.into(),
            origin_x: 0,
            origin_y: 0,
            width: 2,
            height: 2,
        }
    }

    fn pending() -> Pending {
        Pending {
            request: "How do I save?".into(),
            permitted: window("notepad.exe"),
            selection: selection(true),
        }
    }

    /// The settings a user can reach with a confirmed Guide model, in the real store.
    fn settings() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE workspace (id INTEGER PRIMARY KEY, json TEXT NOT NULL);")
            .unwrap();
        let models = serde_json::json!({ "guide": selection(true), "intent": null });
        crate::voice_settings::save_models(&conn, &models).unwrap();
        conn
    }

    fn save(conn: &Connection, voice: serde_json::Value) {
        crate::voice_settings::save_voice(conn, &voice).unwrap();
    }

    #[test]
    fn nothing_is_looked_at_until_guide_mode_and_its_recipient_are_confirmed() {
        let on = VoiceSettings {
            guide: true,
            ..VoiceSettings::default()
        };
        let models = |guide| ModelSettings {
            guide,
            intent: None,
        };
        let refused = |voice: &VoiceSettings, guide| permission(voice, &models(guide)).unwrap_err();
        assert!(permission(&on, &models(Some(selection(true)))).is_ok());
        assert_eq!(
            refused(&VoiceSettings::default(), Some(selection(true))),
            "Turn on Guide mode in Settings first."
        );
        assert!(refused(&on, None).starts_with("Choose a Guide & Drive model"));
        assert!(refused(&on, Some(selection(false))).starts_with("Confirm the Guide & Drive"));
    }

    /// Principle 8: the microphone and the picture are separate permissions.
    #[test]
    fn typed_guide_works_with_microphone_consent_unset_and_denied() {
        let conn = settings();
        let host = VoiceHost::new();
        assert!(allowed(&host, &conn).is_err());
        save(&conn, serde_json::json!({ "guide": true }));
        assert_eq!(host.consent(), MicConsent::Unset);
        assert!(allowed(&host, &conn).is_ok());

        let turn = Turn::begin(&host.controller).unwrap();
        let (stop, _asked) = host.guide.raise(1);
        crate::voice_settings::persist_microphone_choice(&conn, false).unwrap();
        host.set_consent(MicConsent::Denied);
        assert!(allowed(&host, &conn).is_ok());
        assert!(!turn.session.token.is_cancelled());
        assert!(!stop.is_cancelled());
        drop(turn);

        let source = FakeCaptureSource::new(vec![notepad(1)]);
        let answer = run(
            &host.controller,
            &source,
            Says(r#"{"summary":"Open File.","lines":["point 1 1 \"File\""]}"#),
            &mut FakeGuideOverlay::default(),
        );
        assert_eq!(answer.unwrap().answer().cues, ["File"]);
        // Guide's own switch still ends it, whatever the microphone says.
        save(&conn, serde_json::json!({ "guide": false }));
        assert!(allowed(&host, &conn).is_err());
    }

    #[test]
    fn the_approval_names_the_window_who_receives_it_and_what_they_may_keep() {
        let mut recipient = model_clients::recipient(&selection(true)).unwrap();
        let text = disclosure("Notepad", &recipient);
        for part in [
            "one picture of the Notepad window",
            "everything visible in it",
            &recipient.name,
            &recipient.destination,
            &recipient.billing_note,
        ] {
            assert!(text.contains(part), "{part}: {text}");
        }
        assert!(text.contains("may retain your question and the picture"));
        recipient.billing = Billing::Local;
        assert!(!disclosure("Notepad", &recipient).contains("retain"));
    }

    #[test]
    fn an_excluded_or_unnamed_app_is_refused_before_the_user_is_asked() {
        let host = VoiceHost::new();
        // Settings that were never read refuse everything.
        assert!(app_name(&window("notepad.exe"), &host.guide_excluded).is_err());
        exclude(&host, &VoiceSettings::default());
        let name = |app: &str| app_name(&window(app), &host.guide_excluded);
        assert_eq!(name("notepad.exe").unwrap(), "Notepad");
        assert!(name("1Password.exe")
            .unwrap_err()
            .contains("excluded from Guide"));
        assert!(name("").unwrap_err().contains("could not tell which app"));
        assert!(question("  ").is_err());
        assert!(question(&"x".repeat(MAX_REQUEST_CHARS + 1)).is_err());
    }

    #[test]
    fn an_app_the_user_excluded_is_refused_before_the_approval_and_by_the_capture() {
        let conn = settings();
        let host = VoiceHost::new();
        let look = |app: &str| app_name(&window(app), &host.guide_excluded);
        let take = |app: &str, source: &FakeCaptureSource| {
            let mut overlay = FakeGuideOverlay::default();
            let excluded = host.guide_excluded.clone();
            let says = Says(r#"{"summary":"Open File.","lines":["point 1 1 \"File\""]}"#);
            turn(&host.controller, source, excluded, app, says, &mut overlay)
        };
        let of = |app: &str| {
            FakeCaptureSource::new(vec![AppIdentity {
                app_id: app.into(),
                pid: 1,
            }])
        };
        save(&conn, serde_json::json!({ "guide": true }));
        allowed(&host, &conn).unwrap();
        assert!(look("outlook.exe").is_ok());
        assert!(take("outlook.exe", &of("outlook.exe")).is_ok());

        let list = [r"C:\Office\OUTLOOK.EXE", "Google Chrome"];
        save(
            &conn,
            serde_json::json!({ "guide": true, "guide_excluded": list }),
        );
        allowed(&host, &conn).unwrap();
        for app in ["outlook.exe", "chrome.exe", "1Password.exe"] {
            assert!(look(app).unwrap_err().contains("excluded from Guide"));
            let source = of(app);
            let refused = take(app, &source).unwrap_err();
            assert!(words(refused).contains("No picture was taken"), "{app}");
            assert_eq!((source.grabs(), source.live()), (0, 0), "{app}");
        }
        assert!(look("notepad.exe").is_ok());

        // Added while the picture is being taken: the picture is thrown away.
        save(&conn, serde_json::json!({ "guide": true }));
        let late = VoiceSettings {
            guide_excluded: vec!["notepad".into()],
            ..VoiceSettings::default()
        };
        let source = of("notepad.exe");
        let live = Arc::new(VoiceHost::new());
        exclude(&live, &VoiceSettings::default());
        let adding = live.clone();
        source.during_grab(move || exclude(&adding, &late));
        let refused = turn(
            &live.controller,
            &source,
            live.guide_excluded.clone(),
            "notepad.exe",
            Says(""),
            &mut FakeGuideOverlay::default(),
        );
        assert!(words(refused.unwrap_err()).contains("excluded from Guide"));
    }

    #[test]
    fn stopping_while_the_first_frame_is_awaited_closes_the_capture_at_once() {
        let host = Arc::new(VoiceHost::new());
        let source = FakeCaptureSource::new(vec![notepad(1)]);
        source.never_frames(Duration::from_secs(60));
        let (waiting, awaited) = std::sync::mpsc::channel();
        source.during_grab(move || waiting.send(()).unwrap());
        let stopper = host.clone();
        let hand = std::thread::spawn(move || {
            awaited.recv().unwrap();
            // Long enough for the wait itself to have begun.
            std::thread::sleep(Duration::from_millis(50));
            stopper.stop(StopReason::KillSwitch);
            std::time::Instant::now()
        });
        let mut overlay = FakeGuideOverlay::default();
        let result = run(&host.controller, &source, Says(""), &mut overlay);
        let took = hand.join().unwrap().elapsed();
        assert!(matches!(result, Err(GuideError::Cancelled)));
        assert!(took < Duration::from_secs(5), "{took:?}");
        assert_eq!((source.grabs(), source.live()), (1, 0));
        assert!(overlay.shown().is_empty());
    }

    #[test]
    fn one_approval_takes_one_picture_and_only_for_the_question_it_was_shown_with() {
        let desk = Desk::default();
        let old = desk.offer(pending());
        let id = desk.offer(pending());
        assert_eq!(desk.take(old), None);
        assert_eq!(desk.take(id), Some(pending()));
        assert_eq!(desk.take(id), None);
    }

    #[test]
    fn every_stop_withdraws_the_question_and_cancels_the_pointer() {
        let host = Arc::new(VoiceHost::new());
        let on_trip = host.clone();
        let trip: os::Sink<KillTrip> = Arc::new(move |_| {
            on_trip.stop(StopReason::KillSwitch);
        });
        let ways: [Box<dyn Fn()>; 3] = [
            Box::new(|| {
                host.stop(StopReason::Indicator);
            }),
            Box::new(|| host.stop_guide()),
            Box::new(|| trip(KillTrip { at: Duration::ZERO })),
        ];
        for way in ways {
            let (stop, _asked) = host.guide.raise(1);
            let id = host.guide.offer(pending());
            // A new question already lowered the old pointer.
            assert!(stop.is_cancelled());
            let (stop, _asked) = host.guide.raise(id);
            way();
            assert!(stop.is_cancelled());
            assert!(host.guide.asks(id).is_none());
            assert_eq!(host.guide.take(id), None);
        }
    }

    #[test]
    fn hiding_the_pointer_stops_a_guide_turn_and_leaves_a_voice_session_alone() {
        let host = VoiceHost::new();
        let turn = Turn::begin(&host.controller).unwrap();
        host.stop_guide();
        assert!(turn.session.token.is_cancelled());
        drop(turn);
        let voice = host.controller.begin(SessionKind::VoiceSearch).unwrap();
        host.stop_guide();
        assert!(host.controller.is_live(&voice));
        assert!(Turn::begin(&host.controller).is_err());
    }

    struct Says(&'static str);
    impl MultimodalPlannerModel for Says {
        fn complete_with_screen(
            &self,
            _: &str,
            _: &PermittedScreenContext,
            _: &CancelToken,
        ) -> Result<String, PlanError> {
            match self.0 {
                "" => panic!("the model edge broke"),
                reply => Ok(reply.into()),
            }
        }
    }

    fn run(
        controller: &Controller,
        source: &FakeCaptureSource,
        model: Says,
        overlay: &mut FakeGuideOverlay,
    ) -> Result<GuideOutcome, GuideError> {
        let excluded = Exclusions::default();
        excluded.set(EXCLUDED);
        turn(controller, source, excluded, "notepad.exe", model, overlay)
    }

    fn turn(
        controller: &Controller,
        source: &FakeCaptureSource,
        excluded: Exclusions,
        app: &str,
        model: Says,
        overlay: &mut FakeGuideOverlay,
    ) -> Result<GuideOutcome, GuideError> {
        let opener = source.clone();
        let mut capture = AssistCapture::new(
            Box::new(move || -> Result<Box<dyn CaptureSource>, CaptureError> { opener.open() }),
            excluded,
        );
        Turn::begin(controller).unwrap().run(
            &mut capture,
            &window(app),
            &model,
            overlay,
            "How do I save?",
        )
    }

    fn notepad(pid: u32) -> AppIdentity {
        AppIdentity {
            app_id: "notepad.exe".into(),
            pid,
        }
    }

    #[test]
    fn a_turn_takes_one_picture_points_refuses_to_act_and_gives_everything_back() {
        let controller = Controller::default();
        let source = FakeCaptureSource::new(vec![notepad(1)]);
        let mut overlay = FakeGuideOverlay::default();
        let reply =
            r#"{"summary":"Open File.","lines":["click 1 1","point 1 1 \"File\"","press ctrl+s"]}"#;
        let answer = run(&controller, &source, Says(reply), &mut overlay)
            .unwrap()
            .answer();
        assert_eq!(answer.cues, ["File"]);
        assert!(answer.notes[0].contains("asked to act 2 times"));
        assert_eq!(overlay.shown().len(), 1);
        assert_eq!((source.grabs(), source.live()), (1, 0));
        assert_eq!(controller.snapshot().active, None);
    }

    #[test]
    fn a_turn_that_panics_does_not_leave_the_microphone_refused() {
        let controller = Controller::default();
        let held = controller.clone();
        let source = FakeCaptureSource::new(vec![notepad(1)]);
        let worker = std::thread::spawn(move || {
            let _ = run(&held, &source, Says(""), &mut FakeGuideOverlay::default());
        });
        assert!(worker.join().is_err());
        assert_eq!(controller.snapshot().active, None);
    }

    /// The first means to act in the part of `source` that ships. A Windows checkout has CRLF line
    /// ends, which must not hide where the tests begin.
    fn reaches(source: &str) -> Option<&'static str> {
        let source = source.replace("\r\n", "\n");
        let code: String = source
            .split("#[cfg(test)]\nmod tests")
            .next()
            .unwrap()
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .collect();
        assert!(code.len() > 1_000, "the source was not read");
        [
            "SendInput",
            "TextInput",
            "text_input",
            "mouse_event",
            "keybd_event",
            "SetCursorPos",
            "SetForegroundWindow",
            "SetFocus",
            "drive_hands",
            "Hands",
            "launcher",
            "switcher::native",
            "a11y_tree",
            "drive::stage",
            "drive::Drive",
            "Command::new",
            "open_url",
        ]
        .into_iter()
        .find(|means| code.contains(means))
    }

    /// Guide's own refusals live in `assist/guide.rs`. This keeps the means to act out of reach of
    /// all the code behind the Guide commands, so a later change has to delete a line here to add one.
    #[test]
    fn no_guide_code_can_reach_anything_that_acts() {
        for (file, source) in [
            ("voice_host/guide.rs", include_str!("guide.rs")),
            ("assist/guide.rs", include_str!("../assist/guide.rs")),
            (
                "os/windows/overlay.rs",
                include_str!("../os/windows/overlay.rs"),
            ),
        ] {
            let unix = source.replace("\r\n", "\n");
            for text in [unix.clone(), unix.replace('\n', "\r\n")] {
                assert_eq!(reaches(&text), None, "{file}");
                let acting =
                    text.replacen("#[cfg(test)]", "fn act() { SendInput(); }\n#[cfg(test)]", 1);
                assert_ne!(acting, text, "{file}");
                assert_eq!(reaches(&acting), Some("SendInput"), "{file}");
            }
        }
    }
}
