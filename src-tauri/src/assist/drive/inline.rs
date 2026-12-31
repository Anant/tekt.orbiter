//! The worker owns the deadline. IPC only queues decisions or cancels the
//! session token, including while planning or delivering native input.
use super::*;
use crate::session::CancelToken;
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc, Mutex,
};

pub(super) const COUNTDOWN: Duration = Duration::from_secs(3);
static NEXT: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Default, serde::Serialize)]
pub(crate) struct Entry {
    id: u64,
    session_id: u64,
    step: usize,
    total: usize,
    phase: &'static str,
    description: String,
    countdown_ms: Option<u64>,
    risk: Option<&'static str>,
    /// Cancel is the button that has the keyboard.
    paste: bool,
    /// Escape twice stops this from any application, not only while Orbiter has focus.
    escape: bool,
}

struct Active {
    entry: Entry,
    token: CancelToken,
    reply: Option<Sender<ConfirmPolicy>>,
    visible: bool,
}

#[derive(Clone, Default)]
pub struct Controls(Arc<Mutex<Option<Active>>>);

impl Controls {
    pub(crate) fn respond(&self, id: u64, decision: &str) -> Result<(), ()> {
        let mut state = self.0.lock().map_err(|_| ())?;
        let active = state.as_mut().filter(|a| a.entry.id == id).ok_or(())?;
        active.token.check().map_err(|_| ())?;
        if decision == "cancel" {
            active.token.cancel();
            active.reply.take();
            return Ok(());
        }
        let safe = active.entry.countdown_ms.is_some();
        let answer = match decision {
            "visible" if safe && !active.visible => {
                active.visible = true;
                return active
                    .reply
                    .as_ref()
                    .ok_or(())?
                    .send(ConfirmPolicy::Visible)
                    .map_err(|_| ());
            }
            "now" if safe => ConfirmPolicy::Yes,
            "approve" if !safe => ConfirmPolicy::Yes,
            "deny" if !safe => ConfirmPolicy::Deny,
            _ => return Err(()),
        };
        active.reply.take().ok_or(())?.send(answer).map_err(|_| ())
    }
}

pub(crate) struct Inline {
    emit: Box<dyn Fn(Entry) -> bool>,
    controls: Controls,
    progress: (usize, usize),
    id: u64,
    escape: bool,
}

impl Inline {
    pub(crate) fn new(
        controls: Controls,
        escape: bool,
        emit: impl Fn(Entry) -> bool + 'static,
    ) -> Self {
        Self {
            emit: Box::new(emit),
            escape,
            controls,
            id: 0,
            progress: (0, 0),
        }
    }
}

impl Inline {
    /// Every row has its own id. A second click on the last Approve must not answer this one.
    fn put(&mut self, session: &Session, mut entry: Entry, reply: Option<Sender<ConfirmPolicy>>) {
        self.id = NEXT.fetch_add(1, Ordering::Relaxed);
        entry.id = self.id;
        entry.session_id = session.id.0;
        entry.escape = self.escape;
        (entry.step, entry.total) = self.progress;
        let Ok(mut state) = self.controls.0.lock() else {
            return;
        };
        *state = Some(Active {
            entry: entry.clone(),
            token: session.token.clone(),
            reply,
            visible: false,
        });
        drop(state);
        if !(self.emit)(entry) {
            self.status("stopped");
        }
    }
}

/// Which steps ask and which only count down, as `Drive::step` decides it.
fn how(request: &PlanRequest) -> String {
    match &request.leading {
        None => "Each step asks you first. Pointer moves and scrolling run after a countdown.".into(),
        Some(leading) => format!(
            "Drive asks before it opens {:?}. In that app, routine clicks, keys and typing then run by themselves after a {}-second countdown, and Cancel stops Drive. Drive still asks before anything that may send, delete, pay, install, close or sign in or out, anything Orbiter cannot identify, any text it took from the screen, any paste, and anything outside that app.",
            leading.app,
            COUNTDOWN.as_secs()
        ),
    }
}

impl sealed::Window for Inline {}
impl Window for Inline {
    fn progress(&mut self, step: usize, total: usize) {
        self.progress = (step, total);
    }

    fn ask(
        &mut self,
        session: &Session,
        prompt: Prompt<'_>,
        safe: bool,
        reply: Sender<ConfirmPolicy>,
    ) {
        let mut risk = None;
        let mut paste = false;
        let description = match prompt {
            Prompt::Consent(req) => format!(
                "Allow Drive for this session? {}\n{}\nRequest: {:?}",
                how(req),
                req.disclosure,
                req.request
            ),
            Prompt::Action {
                line,
                target,
                place,
            } => {
                risk = target.effect.risk();
                paste = target.effect == Effect::Paste;
                let question = if paste {
                    let place = place.unwrap_or_else(|| format!("a window of {:?}", target.app));
                    format!("Paste what is on your clipboard into {place}?\n")
                } else {
                    String::new()
                };
                format!(
                    "{question}{:?} · {:?} · window {:?}\nElement: {:?}\nParameters: {:?}\nCommand: {:?}",
                    target.effect,
                    target.app,
                    target.window,
                    target.element,
                    target.parameters,
                    line
                )
            }
        };
        let entry = Entry {
            phase: "pending",
            description,
            countdown_ms: safe.then_some(COUNTDOWN.as_millis() as u64),
            risk,
            paste,
            ..Entry::default()
        };
        self.put(session, entry, Some(reply));
    }

    fn planning(&mut self, session: &Session) {
        let entry = Entry {
            phase: "planning",
            description: "Choosing the next step.".into(),
            ..Entry::default()
        };
        self.put(session, entry, None);
    }

    fn status(&mut self, phase: &'static str) {
        let Ok(mut state) = self.controls.0.lock() else {
            return;
        };
        let Some(active) = state.as_mut().filter(|a| a.entry.id == self.id) else {
            return;
        };
        active.reply.take();
        active.entry.phase = phase;
        let entry = active.entry.clone();
        if matches!(phase, "done" | "stopped") {
            state.take();
        }
        drop(state);
        (self.emit)(entry);
    }
}

impl Drop for Inline {
    fn drop(&mut self) {
        self.status("stopped");
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Answers every prompt yes through the same IPC path the window uses.
    pub(crate) fn approving() -> Inline {
        let controls = Controls::default();
        let answers = controls.clone();
        Inline::new(controls, true, move |entry| {
            entry.phase != "pending" || answers.respond(entry.id, "approve").is_ok()
        })
    }

    fn pending(safe: bool, token: CancelToken) -> (Controls, mpsc::Receiver<ConfirmPolicy>) {
        let (tx, rx) = mpsc::channel();
        let controls = Controls::default();
        *controls.0.lock().unwrap() = Some(Active {
            entry: Entry {
                id: 5,
                session_id: 1,
                step: 1,
                total: 1,
                description: String::new(),
                phase: "pending",
                countdown_ms: safe.then_some(3000),
                risk: None,
                paste: false,
                escape: true,
            },
            token,
            reply: Some(tx),
            visible: false,
        });
        (controls, rx)
    }

    #[test]
    fn only_known_reversible_commands_can_count_down() {
        for verb in ["move", "scroll"] {
            assert!(reversible(verb, &Effect::Other));
            for effect in [
                Effect::Send,
                Effect::Delete,
                Effect::Pay,
                Effect::Install,
                Effect::Close,
                Effect::SignIn,
                Effect::Unknown,
                Effect::Copied,
                Effect::Paste,
            ] {
                assert!(effect.risk().is_some());
                assert!(!reversible(verb, &effect));
            }
        }
        for verb in ["click", "press", "type", "unknown"] {
            assert!(!reversible(verb, &Effect::Other));
        }
    }

    #[test]
    fn countdown_requires_visibility_and_accepts_now_or_cancel() {
        for decision in ["hidden", "visible", "now", "cancel"] {
            let token = CancelToken::new();
            let (controls, rx) = pending(true, token.clone());
            assert!(controls.respond(5, "approve").is_err());
            if decision != "hidden" {
                controls.respond(5, "visible").unwrap();
                assert!(controls.respond(5, "visible").is_err());
            }
            if matches!(decision, "now" | "cancel") {
                controls.respond(5, decision).unwrap();
            }
            let delay = if decision == "visible" {
                Duration::from_millis(1)
            } else {
                COUNTDOWN
            };
            let result = wait_for_yes(
                &token,
                rx,
                Instant::now() + Duration::from_millis(200),
                Some(delay),
            );
            assert_eq!(
                result,
                match decision {
                    "hidden" => Err(Stop::Denied),
                    "cancel" => Err(Stop::Interrupted),
                    _ => Ok(()),
                }
            );
        }
    }

    #[test]
    fn destructive_actions_require_one_explicit_matching_answer() {
        for decision in ["approve", "deny", "timeout"] {
            let token = CancelToken::new();
            let (controls, rx) = pending(false, token.clone());
            assert!(controls.respond(4, "approve").is_err());
            assert!(controls.respond(5, "visible").is_err());
            assert!(controls.respond(5, "now").is_err());
            if decision != "timeout" {
                controls.respond(5, decision).unwrap();
                assert!(controls.respond(5, "approve").is_err());
            }
            let result = wait_for_yes(&token, rx, Instant::now() + Duration::from_millis(50), None);
            assert_eq!(
                result,
                if decision == "approve" {
                    Ok(())
                } else {
                    Err(Stop::Denied)
                }
            );
            if decision == "approve" {
                controls.respond(5, "cancel").unwrap();
                assert!(token.is_cancelled());
            }
        }
    }

    #[test]
    fn a_hand_on_the_app_during_a_countdown_takes_over_and_a_click_in_orbiter_does_not() {
        use input::{Physical, Signal};
        let monitor = |counting: bool| {
            let controller = Controller::default();
            let session = controller.begin(SessionKind::Drive).unwrap();
            let monitor = Monitor::new(controller, session.clone());
            monitor.prompting.store(true, Ordering::Release);
            monitor.counting.store(counting, Ordering::Release);
            (monitor, session)
        };
        // An approval waits for a hand, and that hand may type or click to give it.
        let (mut asking, session) = monitor(false);
        for event in [
            Physical::KeyDown,
            Physical::MouseDown,
            Physical::OwnClick,
            Physical::Scroll,
        ] {
            assert_eq!(asking.observe(event, 0), Signal::Continue);
        }
        assert!(!session.token.is_cancelled());
        // Cancel and Now are clicks in Orbiter. Nothing in the countdown needs a key.
        for takeover in [Physical::KeyDown, Physical::Scroll, Physical::MouseDown] {
            let (mut counting, session) = monitor(true);
            assert_eq!(counting.observe(Physical::OwnClick, 0), Signal::Continue);
            assert_eq!(counting.observe(Physical::KeyUp, 0), Signal::Continue);
            assert_eq!(counting.observe(takeover, 0), Signal::Pause);
            assert!(session.token.is_cancelled());
        }
    }

    #[test]
    fn double_escape_interrupts_both_wait_modes() {
        use input::{Physical, Signal};
        for safe in [true, false] {
            let controller = Controller::default();
            let session = controller.begin(SessionKind::Drive).unwrap();
            let mut monitor = Monitor::new(controller, session.clone());
            monitor.prompting.store(true, Ordering::Release);
            let (controls, rx) = pending(safe, session.token.clone());
            if safe {
                controls.respond(5, "visible").unwrap();
            }
            let waiter = std::thread::spawn(move || {
                wait_for_yes(
                    &session.token,
                    rx,
                    Instant::now() + Duration::from_secs(2),
                    safe.then_some(COUNTDOWN),
                )
            });
            assert_eq!(monitor.observe(Physical::Escape, 0), Signal::Pause);
            assert_eq!(monitor.observe(Physical::Escape, 0), Signal::KillAll);
            assert_eq!(waiter.join().unwrap(), Err(Stop::Interrupted));
            assert!(controls.respond(5, "approve").is_err());
        }
    }

    #[test]
    fn a_late_click_on_one_row_never_answers_the_next() {
        let controls = Controls::default();
        let session = Controller::default().begin(SessionKind::Drive).unwrap();
        let mut window = Inline::new(controls.clone(), true, |_| true);
        window.planning(&session);
        let planning = window.id;
        assert!(controls.respond(planning, "approve").is_err());
        let (tx, rx) = mpsc::channel();
        window.put(&session, Entry::default(), Some(tx));
        assert_ne!(window.id, planning);
        assert!(controls.respond(planning, "cancel").is_err());
        assert!(rx.try_recv().is_err() && !session.token.is_cancelled());
        window.planning(&session);
        controls.respond(window.id, "cancel").unwrap();
        assert!(session.token.is_cancelled());
    }

    #[test]
    fn a_paste_in_the_named_app_waits_for_an_approval_that_names_the_window() {
        use super::super::tests::fixture;
        struct Pastes;
        impl crate::assist::PlannerModel for Pastes {
            fn complete(
                &self,
                user: &str,
                _: &CancelToken,
            ) -> Result<String, crate::assist::PlanError> {
                let done = user.contains(". press ctrl+v");
                let line = if done { "done" } else { "press ctrl+v" };
                Ok(serde_json::json!({ "lines": [line] }).to_string())
            }
        }
        for decision in ["cancel", "deny", "approve"] {
            let (mut request, desktop) = fixture(Effect::Paste);
            request.leading = Some(crate::assist::Leading {
                app: "Notes".into(),
                task: "paste it".into(),
            });
            let controls = Controls::default();
            let answers = controls.clone();
            let mut window = Inline::new(controls, true, move |entry| {
                if entry.phase != "pending" {
                    return true;
                }
                if !entry.description.contains("Command: \"press ctrl+v\"") {
                    return answers.respond(entry.id, "approve").is_ok();
                }
                let question =
                    "Paste what is on your clipboard into the window \"Diary\" of \"Notes\"?\n";
                assert!(
                    entry.description.starts_with(question),
                    "{}",
                    entry.description
                );
                assert!(entry.paste && entry.countdown_ms.is_none());
                assert_eq!(entry.risk, Effect::Paste.risk());
                // Nothing the view sends for a countdown starts or skips one here.
                assert!(answers.respond(entry.id, "visible").is_err());
                assert!(answers.respond(entry.id, "now").is_err());
                answers.respond(entry.id, decision).is_ok()
            });
            let mut drive =
                Drive::begin(Controller::default(), request, desktop, &mut window).unwrap();
            let result = drive.run_turn(&Pastes, &mut window);
            let (ended, posted) = match decision {
                "cancel" => (Err(Stop::Interrupted), false),
                "deny" => (Err(Stop::Denied), false),
                _ => (Ok(()), true),
            };
            assert_eq!(result, ended, "{decision}");
            assert_eq!(!drive.desktop.posted.is_empty(), posted, "{decision}");
        }
    }

    #[test]
    fn cancel_during_the_countdown_stops_before_the_step_in_the_named_app() {
        use super::super::tests::fixture;
        struct Clicks;
        impl crate::assist::PlannerModel for Clicks {
            fn complete(
                &self,
                _: &str,
                _: &CancelToken,
            ) -> Result<String, crate::assist::PlanError> {
                Ok(r#"{"lines":["click 10 20"]}"#.into())
            }
        }
        for decision in ["cancel", "now"] {
            let (mut request, desktop) = fixture(Effect::Other);
            request.leading = Some(crate::assist::Leading {
                app: "Paint".into(),
                task: "draw".into(),
            });
            let controls = Controls::default();
            let answers = controls.clone();
            let counted = std::cell::Cell::new(0);
            let mut window = Inline::new(controls, true, move |entry| {
                if entry.phase == "pending" {
                    let answer = match entry.countdown_ms {
                        None => "approve",
                        Some(ms) => {
                            assert_eq!(ms, 3_000);
                            answers.respond(entry.id, "visible").unwrap();
                            counted.set(counted.get() + 1);
                            if counted.get() == 2 {
                                "cancel"
                            } else {
                                decision
                            }
                        }
                    };
                    answers.respond(entry.id, answer).unwrap();
                }
                true
            });
            let mut drive =
                Drive::begin(Controller::default(), request, desktop, &mut window).unwrap();
            let result = drive.run_turn(&Clicks, &mut window);
            assert_eq!(result, Err(Stop::Interrupted));
            let clicks = usize::from(decision == "now");
            assert_eq!(drive.desktop.posted.len(), clicks * 3, "{decision}");
            assert_eq!(drive.ran.len(), 1 + clicks);
        }
    }

    #[test]
    fn the_consent_says_which_steps_will_not_ask() {
        let mut request = PlanRequest::new("open Paint and draw");
        assert!(how(&request).starts_with("Each step asks you first."));
        request.leading = Some(crate::assist::Leading {
            app: "Paint".into(),
            task: "draw".into(),
        });
        let text = how(&request);
        assert!(!text.contains("Each step asks"));
        for part in [
            "\"Paint\"",
            "3-second countdown",
            "Cancel stops",
            "send, delete, pay",
        ] {
            assert!(text.contains(part), "{part}");
        }
    }

    #[test]
    fn inline_worker_logs_consent_then_executes_only_the_confirmed_step() {
        use super::super::tests::fixture;
        struct Model;
        impl crate::assist::PlannerModel for Model {
            fn complete(
                &self,
                user: &str,
                _: &CancelToken,
            ) -> Result<String, crate::assist::PlanError> {
                Ok(if user.contains("1. move 10 20") {
                    r#"{"lines":["click 10 20"]}"#
                } else {
                    r#"{"lines":["move 10 20"]}"#
                }
                .into())
            }
        }
        let (request, desktop) = fixture(Effect::Other);
        let controls = Controls::default();
        let answers = controls.clone();
        let (tx, rx) = mpsc::channel();
        let mut window = Inline {
            controls,
            id: 0,
            escape: true,
            progress: (0, 0),
            emit: Box::new(move |entry| {
                tx.send(entry.phase).unwrap();
                if entry.phase == "executing" {
                    assert_eq!((entry.step, entry.total), (1, 0));
                }
                if entry.phase == "pending" {
                    let decision = if entry.description.starts_with("Allow Drive") {
                        "approve"
                    } else if entry.countdown_ms.is_some() {
                        "now"
                    } else {
                        "deny"
                    };
                    answers.respond(entry.id, decision).unwrap();
                }
                true
            }),
        };
        let mut drive = Drive::begin(Controller::default(), request, desktop, &mut window).unwrap();
        assert_eq!(drive.run_turn(&Model, &mut window), Err(Stop::Denied));
        assert_eq!(drive.desktop.posted, [Event::Move((10, 20))]);
        assert_eq!(
            rx.try_iter().collect::<Vec<_>>(),
            [
                "pending",
                "done",
                "planning",
                "pending",
                "executing",
                "done",
                "planning",
                "pending",
                "stopped"
            ]
        );
    }
}
