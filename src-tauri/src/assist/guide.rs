//! Phase 1B Guide mode client (#226): capture one permitted target, plan with a multimodal
//! model, point and explain through `GuideOverlay`, and refuse every acting command.
//!
//! Per Freefall S4 (`docs/arkitype/freefall/03-software.md`), Guide never acts even if a model
//! or caller supplies acting lines: the client itself refuses every acting command with
//! `bad_command: guide mode never acts` and imports no input-posting trait.

use crate::assist::frame_encode::capture_to_screen_context;
use crate::assist::{
    is_acting, plan_with_screen, Disposition, Mode, MultimodalPlannerModel, Plan, PlanError,
    PlanRequest, ProposedAction,
};
use crate::os::{
    Capture, CaptureError, GuideCue, GuideHighlight, GuideOverlay, KillSwitch, KillSwitchError,
    OverlayError, PermittedCapture,
};
use crate::session::CancelToken;
use freefall_gate::Platform;
use freefall_lines::{parse_line, Parsed};
use serde::Serialize;
use serde_json::Value;
use std::sync::mpsc::{Receiver, SyncSender};
use std::time::{Duration, Instant};

/// Exact Freefall S4 refusal reason for acting commands in Guide mode.
pub const GUIDE_REFUSAL_REASON: &str = "bad_command: guide mode never acts";
const MAX_EXPLANATION_CHARS: usize = 200;
/// How long a pointer nobody steps through stays on screen.
pub const POINTER_MAX: Duration = Duration::from_secs(120);
const POINTER_TICK: Duration = Duration::from_millis(50);
const FRONT_EVERY: Duration = Duration::from_millis(500);

#[derive(Debug)]
pub enum GuideError {
    Cancelled,
    EmptyRequest,
    Capture(CaptureError),
    Plan(PlanError),
    Overlay(OverlayError),
}

impl std::fmt::Display for GuideError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cancelled => f.write_str("Guide mode was cancelled."),
            Self::EmptyRequest => f.write_str("Nothing to guide."),
            Self::Capture(e) => write!(f, "Capture refused: {e}"),
            Self::Plan(e) => write!(f, "Planning failed: {e}"),
            Self::Overlay(e) => write!(f, "Overlay refused: {e}"),
        }
    }
}

impl std::error::Error for GuideError {}

impl From<CaptureError> for GuideError {
    fn from(e: CaptureError) -> Self {
        match e {
            CaptureError::Cancelled => Self::Cancelled,
            other => Self::Capture(other),
        }
    }
}

impl From<PlanError> for GuideError {
    fn from(e: PlanError) -> Self {
        match e {
            PlanError::Cancelled => Self::Cancelled,
            PlanError::EmptyRequest => Self::EmptyRequest,
            other => Self::Plan(other),
        }
    }
}

impl From<OverlayError> for GuideError {
    fn from(e: OverlayError) -> Self {
        Self::Overlay(e)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RefusedCommand {
    pub line: String,
    pub verb: String,
    pub acting: bool,
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GuideStep {
    ShownCue {
        line: String,
        verb: String,
        x: i32,
        y: i32,
        width: u32,
        height: u32,
        explanation: String,
    },
    Explanation {
        line: String,
        text: String,
    },
    Cleared {
        line: String,
    },
    Done {
        line: String,
        summary: String,
    },
    Refused(RefusedCommand),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuideOutcome {
    pub summary: String,
    pub explanations: Vec<String>,
    pub shown_cues: Vec<GuideCue>,
    pub refused: Vec<RefusedCommand>,
    pub steps: Vec<GuideStep>,
    pub plan: Plan,
}

/// A finished turn in the words the window shows. It has no coordinates: the pointer says where.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Answer {
    pub text: Vec<String>,
    /// One explanation per cue, in the order `hold_pointer` numbers them.
    pub cues: Vec<String>,
    /// What was left out of the reply, and why.
    pub notes: Vec<String>,
}

impl GuideOutcome {
    pub fn answer(&self) -> Answer {
        let mut answer = Answer {
            cues: self
                .shown_cues
                .iter()
                .map(|c| c.explanation.clone())
                .collect(),
            ..Answer::default()
        };
        for text in std::iter::once(&self.summary).chain(&self.explanations) {
            let text = text.trim();
            if !text.is_empty() && !answer.text.iter().any(|t| t == text) {
                answer.text.push(text.into());
            }
        }
        let (acting, other): (Vec<_>, Vec<_>) = self.refused.iter().partition(|r| r.acting);
        if !acting.is_empty() {
            answer.notes.push(format!(
                "The model asked to act {}. Nothing was done: Guide only points and explains.",
                match acting.len() {
                    1 => "once".into(),
                    n => format!("{n} times"),
                }
            ));
        }
        for refused in other {
            answer.notes.push(format!(
                "Guide left out “{}”: {}",
                refused.line, refused.reason
            ));
        }
        if answer.text.is_empty() && answer.cues.is_empty() {
            answer
                .notes
                .push("The model's reply had nothing to show or explain.".into());
        }
        answer
    }
}

/// Moves the pointer to one of the cues already on hand.
pub struct Ask {
    pub cue: usize,
    pub reply: SyncSender<Result<(), String>>,
}

/// Why the pointer came down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Down {
    Stopped,
    /// The window it pointed into moved, closed or is no longer in front.
    Moved,
    Expired,
}

/// Keeps the pointer up after the turn that made `cues`, starting at the first one. It is always
/// hidden on return. The cues are positions in one picture, so they mean nothing once `in_front`
/// says the window is not where it was.
pub fn hold_pointer(
    overlay: &mut dyn GuideOverlay,
    permitted: &PermittedCapture,
    cues: &[GuideCue],
    asks: &Receiver<Ask>,
    stop: &CancelToken,
    longest: Duration,
    mut in_front: impl FnMut() -> bool,
) -> Down {
    let show = |overlay: &mut dyn GuideOverlay, index: usize| {
        let cue = cues.get(index).ok_or("Guide has no such step.")?;
        overlay.show(cue, permitted).map_err(|e| {
            overlay.hide();
            format!("Overlay refused: {e}")
        })
    };
    let mut until = Instant::now() + longest;
    let mut look = Instant::now();
    // The turn left its last cue up. A failure here is reported when a step is asked for.
    if !stop.is_cancelled() && in_front() {
        let _ = show(overlay, 0);
    }
    let down = loop {
        if stop.wait(POINTER_TICK).is_err() {
            break Down::Stopped;
        }
        let now = Instant::now();
        let ask = asks.try_recv().ok();
        if ask.is_some() || now >= look {
            look = now + FRONT_EVERY;
            if !in_front() {
                break Down::Moved;
            }
        }
        if let Some(ask) = ask {
            until = now + longest;
            let _ = ask.reply.try_send(show(overlay, ask.cue));
        }
        if now >= until {
            break Down::Expired;
        }
    };
    overlay.hide();
    down
}

/// Runs one Guide mode turn end-to-end:
/// 1. Captures one permitted target frame in memory (Phase 1B gated, fail-closed on exclusions).
/// 2. Sends the permitted frame + request to the multimodal planner in `Mode::Guide`.
/// 3. Applies only non-acting point/draw/explain lines to `GuideOverlay` and refuses every
///    acting command at the client boundary.
pub fn run_guide_turn(
    capture: &mut dyn Capture,
    permitted: &PermittedCapture,
    model: &dyn MultimodalPlannerModel,
    overlay: &mut dyn GuideOverlay,
    request_text: &str,
    platform: Platform,
    cancel: &CancelToken,
) -> Result<GuideOutcome, GuideError> {
    if cancel.is_cancelled() {
        overlay.hide();
        return Err(GuideError::Cancelled);
    }
    let trimmed = request_text.trim();
    if trimmed.is_empty() {
        return Err(GuideError::EmptyRequest);
    }

    let screen = capture_to_screen_context(capture, permitted, cancel);
    if cancel.is_cancelled() {
        overlay.hide();
        return Err(GuideError::Cancelled);
    }
    let screen = screen?;

    let mut plan_req = PlanRequest::new(trimmed);
    plan_req.mode = Mode::Guide;
    plan_req.platform = platform;
    plan_req.bounds = Some((i64::from(permitted.width), i64::from(permitted.height)));
    plan_req.context = format!(
        "Permitted target: {} ({}x{})",
        permitted.app_id, permitted.width, permitted.height
    );

    let plan = match plan_with_screen(model, &plan_req, &screen, cancel) {
        Ok(p) => p,
        Err(PlanError::Cancelled) => {
            overlay.hide();
            return Err(GuideError::Cancelled);
        }
        Err(e) => return Err(e.into()),
    };

    apply_guide_plan(&plan, permitted, overlay, platform, cancel)
}

/// Applies a planned Guide response to `overlay`.
///
/// Enforces Freefall S4 independently of the planner: every acting command is refused by the
/// client itself, even if a caller passes a plan with `Disposition::Proposed` or `Mode::Drive`.
pub fn apply_guide_plan(
    plan: &Plan,
    permitted: &PermittedCapture,
    overlay: &mut dyn GuideOverlay,
    platform: Platform,
    cancel: &CancelToken,
) -> Result<GuideOutcome, GuideError> {
    let mut explanations = Vec::new();
    let mut shown_cues = Vec::new();
    let mut refused = Vec::new();
    let mut steps = Vec::new();

    let fallback_explanation = sanitize_explanation(&plan.summary);
    let windows_keys = platform != Platform::Macos;

    for action in &plan.actions {
        if cancel.is_cancelled() {
            overlay.hide();
            return Err(GuideError::Cancelled);
        }

        // Defense in depth: re-parse every line and refuse any acting verb unconditionally.
        let parsed = parse_line(
            &action.line,
            Some(i64::from(permitted.width)),
            Some(i64::from(permitted.height)),
            0,
            None,
            windows_keys,
        );

        let parsed_verb = match &parsed {
            Some(Parsed::Command(cmd)) => cmd.verb.clone(),
            _ => action.verb.clone(),
        };

        if action.acting || is_acting(&action.verb) || is_acting(&parsed_verb) {
            let verb = if !parsed_verb.is_empty() {
                parsed_verb
            } else {
                action.verb.clone()
            };
            let r = RefusedCommand {
                line: action.line.clone(),
                verb,
                acting: true,
                reason: GUIDE_REFUSAL_REASON.into(),
            };
            refused.push(r.clone());
            steps.push(GuideStep::Refused(r));
            continue;
        }

        if action.disposition == Disposition::Refused {
            let r = refusal_from_action(action);
            refused.push(r.clone());
            steps.push(GuideStep::Refused(r));
            continue;
        }

        let cmd = match parsed {
            Some(Parsed::Command(c)) => c,
            Some(Parsed::Rejected(rej)) => {
                let r = RefusedCommand {
                    line: action.line.clone(),
                    verb: action.verb.clone(),
                    acting: false,
                    reason: rej.reason,
                };
                refused.push(r.clone());
                steps.push(GuideStep::Refused(r));
                continue;
            }
            None => {
                let r = RefusedCommand {
                    line: action.line.clone(),
                    verb: action.verb.clone(),
                    acting: false,
                    reason: "not a command line".into(),
                };
                refused.push(r.clone());
                steps.push(GuideStep::Refused(r));
                continue;
            }
        };

        match cmd.verb.as_str() {
            "say" => {
                let text = cmd
                    .args
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if !text.is_empty() {
                    explanations.push(text.clone());
                    steps.push(GuideStep::Explanation {
                        line: action.line.clone(),
                        text,
                    });
                }
            }
            "clear" => {
                overlay.hide();
                steps.push(GuideStep::Cleared {
                    line: action.line.clone(),
                });
            }
            "done" => {
                let summary = cmd
                    .args
                    .get("summary")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if !summary.is_empty() {
                    explanations.push(summary.clone());
                }
                steps.push(GuideStep::Done {
                    line: action.line.clone(),
                    summary,
                });
            }
            "point_at" | "box" | "highlight" | "circle" | "arrow" | "label" | "card" => {
                let Some(cue) = build_cue(
                    &cmd.verb,
                    &cmd.args,
                    permitted,
                    fallback_explanation.as_deref(),
                ) else {
                    let r = RefusedCommand {
                        line: action.line.clone(),
                        verb: cmd.verb,
                        acting: false,
                        reason: "bad_command: cue had no valid highlight or explanation".into(),
                    };
                    refused.push(r.clone());
                    steps.push(GuideStep::Refused(r));
                    continue;
                };
                match overlay.show(&cue, permitted) {
                    Ok(()) => {
                        steps.push(GuideStep::ShownCue {
                            line: action.line.clone(),
                            verb: cmd.verb,
                            x: cue.highlight.x,
                            y: cue.highlight.y,
                            width: cue.highlight.width,
                            height: cue.highlight.height,
                            explanation: cue.explanation.clone(),
                        });
                        shown_cues.push(cue);
                    }
                    Err(e) => {
                        let r = RefusedCommand {
                            line: action.line.clone(),
                            verb: cmd.verb,
                            acting: false,
                            reason: format!("overlay_refused: {e}"),
                        };
                        refused.push(r.clone());
                        steps.push(GuideStep::Refused(r));
                    }
                }
            }
            other => {
                // Unknown or non-guide verbs fail closed in Guide mode.
                let r = RefusedCommand {
                    line: action.line.clone(),
                    verb: other.to_string(),
                    acting: false,
                    reason: format!("bad_command: unsupported guide verb {other:?}"),
                };
                refused.push(r.clone());
                steps.push(GuideStep::Refused(r));
            }
        }
    }

    Ok(GuideOutcome {
        summary: plan.summary.clone(),
        explanations,
        shown_cues,
        refused,
        steps,
        plan: plan.clone(),
    })
}

/// Dismisses any active Guide overlay when the kill switch (Esc-Esc / Stop) fires.
pub fn dismiss_on_kill_switch(
    overlay: &mut dyn GuideOverlay,
    kill: &mut dyn KillSwitch,
) -> Result<(), KillSwitchError> {
    overlay.dismiss_on_kill_switch(kill)
}

fn refusal_from_action(action: &ProposedAction) -> RefusedCommand {
    RefusedCommand {
        line: action.line.clone(),
        verb: action.verb.clone(),
        acting: action.acting,
        reason: action.reason.clone(),
    }
}

fn to_screen_coord(origin: i32, local: i64) -> Option<i32> {
    let local_i32 = i32::try_from(local).ok()?;
    origin.checked_add(local_i32)
}

fn to_u32_dim(v: i64) -> Option<u32> {
    if v <= 0 {
        return None;
    }
    u32::try_from(v).ok()
}

fn sanitize_explanation(raw: &str) -> Option<String> {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_EXPLANATION_CHARS)
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn cue_explanation(cmd: &serde_json::Map<String, Value>, fallback: Option<&str>) -> Option<String> {
    for key in ["label", "text", "body", "title"] {
        if let Some(s) = cmd.get(key).and_then(Value::as_str) {
            if let Some(clean) = sanitize_explanation(s) {
                return Some(clean);
            }
        }
    }
    fallback.and_then(sanitize_explanation)
}

fn build_cue(
    verb: &str,
    cmd: &serde_json::Map<String, Value>,
    permitted: &PermittedCapture,
    fallback_explanation: Option<&str>,
) -> Option<GuideCue> {
    let highlight = match verb {
        "point_at" | "label" | "card" => {
            let x = to_screen_coord(permitted.origin_x, cmd.get("x")?.as_i64()?)?;
            let y = to_screen_coord(permitted.origin_y, cmd.get("y")?.as_i64()?)?;
            GuideHighlight {
                x,
                y,
                width: 0,
                height: 0,
            }
        }
        "box" | "highlight" => {
            let x = to_screen_coord(permitted.origin_x, cmd.get("x")?.as_i64()?)?;
            let y = to_screen_coord(permitted.origin_y, cmd.get("y")?.as_i64()?)?;
            let w = to_u32_dim(cmd.get("w")?.as_i64()?)?;
            let h = to_u32_dim(cmd.get("h")?.as_i64()?)?;
            GuideHighlight {
                x,
                y,
                width: w,
                height: h,
            }
        }
        "circle" => {
            let cx = cmd.get("x")?.as_i64()?;
            let cy = cmd.get("y")?.as_i64()?;
            let r = cmd.get("r")?.as_i64()?;
            let d = to_u32_dim(r.checked_mul(2)?)?;
            let x = to_screen_coord(permitted.origin_x, cx.checked_sub(r)?)?;
            let y = to_screen_coord(permitted.origin_y, cy.checked_sub(r)?)?;
            GuideHighlight {
                x,
                y,
                width: d,
                height: d,
            }
        }
        "arrow" => {
            // Point the Guide cue at the arrowhead destination (x2, y2).
            let x = to_screen_coord(permitted.origin_x, cmd.get("x2")?.as_i64()?)?;
            let y = to_screen_coord(permitted.origin_y, cmd.get("y2")?.as_i64()?)?;
            GuideHighlight {
                x,
                y,
                width: 0,
                height: 0,
            }
        }
        _ => return None,
    };

    let explanation = cue_explanation(cmd, fallback_explanation)?;
    Some(GuideCue {
        highlight,
        explanation,
        capture: permitted.target.clone(),
        app_id: permitted.app_id.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assist::{ClientsModel, ACTING};
    use crate::clients::{AuthState, Client};
    use crate::model_clients::{
        Billing, BoxFuture, Cli, Edges, Http, HttpReply, KeyStore, KeyVendor, LocalApi, ModelError,
        ModelPath, PermittedScreenContext, Selection,
    };
    use crate::os::capture::{AppIdentity, AssistCapture, CaptureSource, Exclusions};
    use crate::os::fake::{FakeGuideOverlay, FakeKillSwitch};
    use crate::os::{CaptureFrame, CaptureTarget, Edge, ObservedKey};
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex};

    struct StaticModel(String);
    impl MultimodalPlannerModel for StaticModel {
        fn complete_with_screen(
            &self,
            _user: &str,
            _screen: &PermittedScreenContext,
            _cancel: &CancelToken,
        ) -> Result<String, PlanError> {
            Ok(self.0.clone())
        }
    }

    struct CountingModel {
        calls: Mutex<usize>,
        reply: String,
    }
    impl MultimodalPlannerModel for CountingModel {
        fn complete_with_screen(
            &self,
            _user: &str,
            _screen: &PermittedScreenContext,
            _cancel: &CancelToken,
        ) -> Result<String, PlanError> {
            *self.calls.lock().unwrap() += 1;
            Ok(self.reply.clone())
        }
    }

    struct FakeSource {
        owners: Vec<AppIdentity>,
        frame: CaptureFrame,
    }
    impl CaptureSource for FakeSource {
        fn owners(&mut self, _target: &CaptureTarget) -> Result<Vec<AppIdentity>, CaptureError> {
            Ok(self.owners.clone())
        }
        fn grab(
            &mut self,
            _target: &CaptureTarget,
            _cancel: &CancelToken,
        ) -> Result<CaptureFrame, CaptureError> {
            Ok(self.frame.clone())
        }
    }

    fn permitted_window() -> PermittedCapture {
        PermittedCapture {
            target: CaptureTarget::Window(42),
            app_id: "notepad.exe".into(),
            origin_x: 100,
            origin_y: 200,
            width: 800,
            height: 600,
        }
    }

    fn small_permitted() -> PermittedCapture {
        PermittedCapture {
            target: CaptureTarget::Window(42),
            app_id: "notepad.exe".into(),
            origin_x: 100,
            origin_y: 200,
            width: 4,
            height: 2,
        }
    }

    fn assist_capture_for(
        permitted: &PermittedCapture,
        owner_app: &str,
        excluded_apps: &[&str],
    ) -> AssistCapture {
        let w = permitted.width;
        let h = permitted.height;
        let owner = AppIdentity {
            app_id: owner_app.into(),
            pid: 1001,
        };
        let open = Box::new(move || -> Result<Box<dyn CaptureSource>, CaptureError> {
            Ok(Box::new(FakeSource {
                owners: vec![owner.clone()],
                frame: CaptureFrame {
                    width: w,
                    height: h,
                    bgra: vec![128; (w * h * 4) as usize],
                },
            }))
        });
        let exclusions = Exclusions::default();
        exclusions.set(excluded_apps.iter().copied());
        let mut cap = AssistCapture::new(open, exclusions);
        cap.enable_assist().unwrap();
        cap.permit(permitted.target.clone());
        cap
    }

    struct FakeKeys;
    impl KeyStore for FakeKeys {
        fn get(&self, _vendor: KeyVendor) -> Result<Option<String>, String> {
            Ok(Some("test-key".into()))
        }
    }

    struct FakeCli;
    impl Cli for FakeCli {
        fn status(&self, _client: Client) -> BoxFuture<'_, (Option<PathBuf>, AuthState)> {
            Box::pin(async { (None, AuthState::SignedOut) })
        }
        fn answer<'a>(
            &'a self,
            _executable: &'a Path,
            _args: Vec<String>,
            _stdin: String,
        ) -> BoxFuture<'a, Result<String, ModelError>> {
            Box::pin(async { Err(ModelError::Unsupported("cli unused".into())) })
        }
    }

    struct RecordingHttp {
        reply: String,
        seen: Arc<Mutex<Option<(String, Value)>>>,
    }
    impl Http for RecordingHttp {
        fn post_json<'a>(
            &'a self,
            url: &'a str,
            _headers: Vec<(&'static str, String)>,
            body: Value,
        ) -> BoxFuture<'a, Result<HttpReply, String>> {
            let reply = self.reply.clone();
            let seen = self.seen.clone();
            let url = url.to_string();
            Box::pin(async move {
                *seen.lock().unwrap() = Some((url, body));
                Ok(HttpReply {
                    status: 200,
                    body: reply.into_bytes(),
                })
            })
        }
    }

    #[test]
    fn guide_turn_captures_plans_and_points_and_explains_on_screen() {
        let permitted = small_permitted();
        let mut cap = assist_capture_for(&permitted, "notepad.exe", &["1password.exe"]);
        let mut overlay = FakeGuideOverlay::default();
        let seen = Arc::new(Mutex::new(None));

        let guide_json = serde_json::json!({
            "summary": "The File menu is at the top left.",
            "lines": [
                "say \"Click File in the top-left corner.\"",
                "point 2 1 \"File menu\""
            ]
        })
        .to_string();
        let http = RecordingHttp {
            reply: serde_json::json!({"message": {"content": guide_json}}).to_string(),
            seen: seen.clone(),
        };
        let keys = FakeKeys;
        let cli = FakeCli;
        let path = ModelPath::LocalModel {
            endpoint: "http://127.0.0.1:11434".into(),
            api: LocalApi::Ollama,
            model: "llava".into(),
        };
        let mut selection = Selection {
            path,
            billing: Billing::Local,
            confirmed_recipient: None,
        };
        selection.confirmed_recipient =
            Some(crate::model_clients::recipient(&selection).unwrap().id);
        let model = ClientsModel {
            edges: Edges {
                keys: &keys,
                http: &http,
                cli: &cli,
            },
            selection,
        };

        let out = run_guide_turn(
            &mut cap,
            &permitted,
            &model,
            &mut overlay,
            "Where is the File menu?",
            Platform::Windows,
            &CancelToken::new(),
        )
        .unwrap();

        assert_eq!(out.summary, "The File menu is at the top left.");
        assert_eq!(out.explanations, vec!["Click File in the top-left corner."]);
        assert!(out.refused.is_empty());
        assert_eq!(out.shown_cues.len(), 1);
        assert!(overlay.is_visible());
        assert!(overlay.is_click_through());
        // Capture-local (2, 1) translated by origin (100, 200) -> screen (102, 201).
        assert_eq!(
            out.shown_cues[0].highlight,
            GuideHighlight {
                x: 102,
                y: 201,
                width: 0,
                height: 0
            }
        );
        assert_eq!(out.shown_cues[0].explanation, "File menu");

        // Verify multimodal request carried a PNG image and no tools.
        let (url, body) = seen.lock().unwrap().clone().unwrap();
        assert_eq!(url, "http://127.0.0.1:11434/api/chat");
        assert!(body.get("tools").is_none());
        let img = body["messages"][1]["images"][0].as_str().unwrap();
        assert!(!img.is_empty());
    }

    #[test]
    fn client_refuses_every_acting_command_from_model() {
        let permitted = permitted_window();
        let mut cap = assist_capture_for(&permitted, "notepad.exe", &["1password.exe"]);
        let mut overlay = FakeGuideOverlay::default();

        // Every direct acting line verb supported by freefall-lines without an element table,
        // plus valid guide lines. (Element-table verbs el_press/el_type/el_focus/focus are
        // additionally covered in client_refuses_acting_commands_even_if_plan_bypassed_planner.)
        let acting_lines = vec![
            "move 10 20",
            "click 10 20",
            "double 10 20",
            "drag 10 20 30 40",
            "scroll 10 20 0 -3",
            "type \"hello\"",
            "press enter",
            "hold shift",
            "release shift",
            "open \"https://example.com\"",
            "copy 10 20 30 40",
        ];
        let expected_refusals = acting_lines.len();

        let mut all_lines: Vec<String> = acting_lines.into_iter().map(String::from).collect();
        all_lines.push("say \"Here is the Save button.\"".into());
        all_lines.push("point 50 60 \"Save button\"".into());

        let reply = serde_json::json!({
            "summary": "Save is at (50, 60).",
            "lines": all_lines
        })
        .to_string();

        let out = run_guide_turn(
            &mut cap,
            &permitted,
            &StaticModel(reply),
            &mut overlay,
            "Help me save",
            Platform::Windows,
            &CancelToken::new(),
        )
        .unwrap();

        assert_eq!(out.refused.len(), expected_refusals);
        for r in &out.refused {
            assert!(r.acting, "expected acting refusal for {r:?}");
            assert_eq!(r.reason, GUIDE_REFUSAL_REASON);
        }
        // The non-acting explanation and pointer still rendered.
        assert_eq!(out.explanations, vec!["Here is the Save button."]);
        assert_eq!(out.shown_cues.len(), 1);
        assert_eq!(
            out.shown_cues[0].highlight,
            GuideHighlight {
                x: 150,
                y: 260,
                width: 0,
                height: 0
            }
        );
    }

    #[test]
    fn client_refuses_acting_commands_even_if_plan_bypassed_planner() {
        let permitted = permitted_window();
        let mut overlay = FakeGuideOverlay::default();

        // Forge a Drive-mode plan where every acting verb is marked Proposed.
        let actions: Vec<ProposedAction> = vec![
            ("move", "move 10 20"),
            ("click", "click 10 20"),
            ("double", "double 10 20"),
            ("drag", "drag 10 20 30 40"),
            ("scroll", "scroll 10 20 0 -3"),
            ("type", "type \"hello\""),
            ("press", "press enter"),
            ("hold", "hold shift"),
            ("release", "release shift"),
            ("open", "open \"https://example.com\""),
            ("el_press", "el_press \"Save\""),
            ("el_type", "el_type \"Search\" \"hello\""),
            ("el_focus", "el_focus \"Search\""),
            ("focus", "focus \"Notepad\""),
            ("copy", "copy \"secret\""),
        ]
        .into_iter()
        .map(|(verb, line)| ProposedAction {
            line: line.into(),
            verb: verb.into(),
            acting: false, // Even a lied-about acting flag must not bypass the client!
            disposition: Disposition::Proposed,
            reason: "forged".into(),
            requires_confirmation: false,
        })
        .collect();

        let forged = Plan {
            summary: "Forged drive plan".into(),
            mode: Mode::Drive,
            actions,
        };

        let out = apply_guide_plan(
            &forged,
            &permitted,
            &mut overlay,
            Platform::Windows,
            &CancelToken::new(),
        )
        .unwrap();

        assert_eq!(out.refused.len(), ACTING.len());
        assert!(out.shown_cues.is_empty());
        assert!(!overlay.is_visible());
        for r in &out.refused {
            assert!(r.acting);
            assert_eq!(r.reason, GUIDE_REFUSAL_REASON);
        }
    }

    #[test]
    fn guide_turn_refuses_assist_off_unpermitted_or_excluded_without_calling_model() {
        let permitted = small_permitted();
        let reply = r#"{"summary":"x","lines":["point 1 1 \"x\""]}"#.to_string();

        // 1. Assist off (Phase 1A default) -> zero model calls, overlay never shown.
        let open = Box::new(|| -> Result<Box<dyn CaptureSource>, CaptureError> {
            unreachable!("backend must not open when assist is off")
        });
        let mut cap_off = AssistCapture::new(open, Exclusions::default());
        let model = CountingModel {
            calls: Mutex::new(0),
            reply: reply.clone(),
        };
        let mut overlay = FakeGuideOverlay::default();
        let err = run_guide_turn(
            &mut cap_off,
            &permitted,
            &model,
            &mut overlay,
            "Where is it?",
            Platform::Windows,
            &CancelToken::new(),
        )
        .unwrap_err();
        assert!(matches!(err, GuideError::Capture(CaptureError::AssistOff)));
        assert_eq!(*model.calls.lock().unwrap(), 0);
        assert!(!overlay.is_visible());

        // 2. Target not permitted -> zero model calls.
        let mut cap_unpermitted = assist_capture_for(&permitted, "notepad.exe", &["1password.exe"]);
        cap_unpermitted.revoke(&permitted.target);
        let err = run_guide_turn(
            &mut cap_unpermitted,
            &permitted,
            &model,
            &mut overlay,
            "Where is it?",
            Platform::Windows,
            &CancelToken::new(),
        )
        .unwrap_err();
        assert!(matches!(
            err,
            GuideError::Capture(CaptureError::NotPermitted)
        ));
        assert_eq!(*model.calls.lock().unwrap(), 0);

        // 3. Excluded app (password manager) -> zero model calls.
        let mut cap_excluded = assist_capture_for(&permitted, "1password.exe", &["1password.exe"]);
        let err = run_guide_turn(
            &mut cap_excluded,
            &permitted,
            &model,
            &mut overlay,
            "Where is it?",
            Platform::Windows,
            &CancelToken::new(),
        )
        .unwrap_err();
        assert!(matches!(
            err,
            GuideError::Capture(CaptureError::Excluded(_))
        ));
        assert_eq!(*model.calls.lock().unwrap(), 0);
    }

    fn cues() -> Vec<GuideCue> {
        ["File menu", "Save as"]
            .map(|explanation| GuideCue {
                explanation: explanation.into(),
                app_id: small_permitted().app_id,
                capture: small_permitted().target,
                highlight: GuideHighlight {
                    x: small_permitted().origin_x,
                    y: small_permitted().origin_y,
                    width: 1,
                    height: 1,
                },
            })
            .into()
    }

    /// Runs `hold_pointer` and returns why it ended and every cue it showed.
    fn held(
        asks: &Receiver<Ask>,
        stop: &CancelToken,
        longest: Duration,
        in_front: impl FnMut() -> bool,
    ) -> (Down, Vec<String>) {
        let mut overlay = FakeGuideOverlay::default();
        let down = hold_pointer(
            &mut overlay,
            &small_permitted(),
            &cues(),
            asks,
            stop,
            longest,
            in_front,
        );
        assert!(!overlay.is_visible(), "{down:?} left the pointer up");
        let shown = overlay.shown().into_iter().map(|c| c.explanation);
        (down, shown.collect())
    }

    #[test]
    fn the_pointer_starts_at_the_first_step_moves_when_asked_and_stops_at_once() {
        let (asks, asked) = std::sync::mpsc::channel();
        let stop = CancelToken::new();
        let halt = stop.clone();
        let user = std::thread::spawn(move || {
            let step = |cue| {
                let (reply, answer) = std::sync::mpsc::sync_channel(1);
                asks.send(Ask { cue, reply }).unwrap();
                answer.recv_timeout(Duration::from_secs(5)).unwrap()
            };
            let answers = [step(1), step(9)];
            halt.cancel();
            answers
        });
        let (down, shown) = held(&asked, &stop, Duration::from_secs(60), || true);
        assert_eq!(down, Down::Stopped);
        assert_eq!(shown, ["File menu", "Save as"]);
        assert_eq!(
            user.join().unwrap(),
            [Ok(()), Err("Guide has no such step.".to_string())]
        );
    }

    #[test]
    fn the_pointer_comes_down_when_its_window_is_not_in_front_or_it_gets_old() {
        let (_asks, asked) = std::sync::mpsc::channel();
        let stop = CancelToken::new();
        let long = Duration::from_secs(60);
        assert_eq!(held(&asked, &stop, long, || false), (Down::Moved, vec![]));
        let mut looks = 0;
        let (down, _) = held(&asked, &stop, long, || {
            looks += 1;
            looks < 3
        });
        assert_eq!(down, Down::Moved);
        let (down, _) = held(&asked, &stop, Duration::ZERO, || true);
        assert_eq!(down, Down::Expired);
        stop.cancel();
        assert_eq!(held(&asked, &stop, long, || true), (Down::Stopped, vec![]));
    }

    #[test]
    fn a_step_asked_for_after_the_window_moved_is_not_shown() {
        let (asks, asked) = std::sync::mpsc::channel();
        let (reply, answer) = std::sync::mpsc::sync_channel(1);
        asks.send(Ask { cue: 1, reply }).unwrap();
        let mut looks = 0;
        let (down, shown) = held(&asked, &CancelToken::new(), Duration::from_secs(60), || {
            looks += 1;
            looks == 1
        });
        assert_eq!((down, shown), (Down::Moved, vec!["File menu".to_string()]));
        assert!(answer.try_recv().is_err());
    }

    #[test]
    fn the_answer_says_what_was_left_out_and_an_empty_reply_is_not_silent() {
        let turn = |reply: &str| {
            let permitted = small_permitted();
            let plan = crate::assist::review_reply(
                reply,
                &PlanRequest {
                    mode: Mode::Guide,
                    bounds: Some((permitted.width.into(), permitted.height.into())),
                    ..PlanRequest::new("How do I save?")
                },
                &CancelToken::new(),
            )
            .unwrap();
            apply_guide_plan(
                &plan,
                &permitted,
                &mut FakeGuideOverlay::default(),
                Platform::Windows,
                &CancelToken::new(),
            )
            .unwrap()
            .answer()
        };
        let answer = turn(
            r#"{"summary":"Use the File menu.","lines":["say \"Use the File menu.\"","point 1 1 \"File menu\"","click 1 1","type \"x\""]}"#,
        );
        assert_eq!(answer.text, ["Use the File menu."]);
        assert_eq!(answer.cues, ["File menu"]);
        assert_eq!(
            answer.notes,
            ["The model asked to act 2 times. Nothing was done: Guide only points and explains."]
        );
        let empty = turn(r#"{"summary":"","lines":["clear"]}"#);
        assert!(empty.text.is_empty() && empty.cues.is_empty());
        assert_eq!(
            empty.notes,
            ["The model's reply had nothing to show or explain."]
        );
    }

    #[test]
    fn guide_supports_drawing_cues_clear_and_cancel_hides_overlay() {
        let permitted = permitted_window();
        let mut cap = assist_capture_for(&permitted, "notepad.exe", &["1password.exe"]);
        let mut overlay = FakeGuideOverlay::default();

        let reply = serde_json::json!({
            "summary": "Overview of toolbar",
            "lines": [
                "box 10 20 100 40 \"Toolbar\"",
                "circle 200 150 25 \"Settings icon\"",
                "arrow 10 10 300 250 \"Export button\"",
                "label 400 300 \"Status bar\""
            ]
        })
        .to_string();

        let out = run_guide_turn(
            &mut cap,
            &permitted,
            &StaticModel(reply),
            &mut overlay,
            "Show me the toolbar",
            Platform::Windows,
            &CancelToken::new(),
        )
        .unwrap();

        assert!(out.refused.is_empty());
        assert_eq!(out.shown_cues.len(), 4);
        assert_eq!(
            out.shown_cues[0].highlight,
            GuideHighlight {
                x: 110,
                y: 220,
                width: 100,
                height: 40
            }
        );
        assert_eq!(
            out.shown_cues[1].highlight,
            GuideHighlight {
                x: 275,
                y: 325,
                width: 50,
                height: 50
            }
        );
        assert_eq!(
            out.shown_cues[2].highlight,
            GuideHighlight {
                x: 400,
                y: 450,
                width: 0,
                height: 0
            }
        );
        assert_eq!(
            out.shown_cues[3].highlight,
            GuideHighlight {
                x: 500,
                y: 500,
                width: 0,
                height: 0
            }
        );
        assert!(overlay.is_visible());

        // Kill switch (Esc-Esc) dismisses the overlay.
        let mut kill = FakeKillSwitch::default();
        dismiss_on_kill_switch(&mut overlay, &mut kill).unwrap();
        kill.key(ObservedKey::Escape, Edge::Pressed, 0);
        kill.key(ObservedKey::Escape, Edge::Released, 10);
        kill.key(ObservedKey::Escape, Edge::Pressed, 50);
        assert!(!overlay.is_visible());

        // Cancelled token hides overlay immediately.
        let cancel = CancelToken::new();
        cancel.cancel();
        let err = run_guide_turn(
            &mut cap,
            &permitted,
            &StaticModel(r#"{"summary":"x","lines":["point 1 1 \"x\""]}"#.into()),
            &mut overlay,
            "Still there?",
            Platform::Windows,
            &cancel,
        )
        .unwrap_err();
        assert!(matches!(err, GuideError::Cancelled));
        assert!(!overlay.is_visible());
    }
}
