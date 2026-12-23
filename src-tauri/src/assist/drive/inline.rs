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

#[derive(Clone, serde::Serialize)]
pub(crate) struct Entry {
    id: u64,
    session_id: u64,
    step: usize,
    total: usize,
    phase: &'static str,
    description: String,
    countdown_ms: Option<u64>,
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
}

impl Inline {
    pub(crate) fn new(controls: Controls, emit: impl Fn(Entry) -> bool + 'static) -> Self {
        Self {
            emit: Box::new(emit),
            controls,
            id: 0,
            progress: (0, 0),
        }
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
        let description = match prompt {
            Prompt::Consent(req) => format!("Allow Drive for this session? Pointer moves and scrolling run after a countdown.\nRequest: {:?}", req.request),
            Prompt::Action { line, target } => format!("{:?} · {:?} · window {:?}\nElement: {:?}\nParameters: {:?}\nCommand: {:?}", target.effect, target.app, target.window, target.element, target.parameters, line),
        };
        self.id = NEXT.fetch_add(1, Ordering::Relaxed);
        let entry = Entry {
            id: self.id,
            session_id: session.id.0,
            step: self.progress.0,
            total: self.progress.1,
            phase: "pending",
            description,
            countdown_ms: safe.then_some(COUNTDOWN.as_millis() as u64),
        };
        let Ok(mut state) = self.controls.0.lock() else {
            return;
        };
        *state = Some(Active {
            entry: entry.clone(),
            token: session.token.clone(),
            reply: Some(reply),
            visible: false,
        });
        drop(state);
        if !(self.emit)(entry) {
            self.status("stopped");
        }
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
mod tests {
    use super::*;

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
            ] {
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
    fn inline_worker_logs_consent_then_executes_only_the_confirmed_step() {
        use super::super::tests::fixture;
        struct Model;
        impl crate::assist::PlannerModel for Model {
            fn complete(
                &self,
                _: &str,
                _: &CancelToken,
            ) -> Result<String, crate::assist::PlanError> {
                Ok(r#"{"lines":["move 10 20","click 10 20"]}"#.into())
            }
        }
        let (request, desktop) = fixture(Effect::Other);
        let controls = Controls::default();
        let answers = controls.clone();
        let (tx, rx) = mpsc::channel();
        let mut window = Inline {
            controls,
            id: 0,
            progress: (0, 0),
            emit: Box::new(move |entry| {
                tx.send(entry.phase).unwrap();
                if entry.phase == "executing" {
                    assert_eq!((entry.step, entry.total), (1, 2));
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
                "planning",
                "pending",
                "executing",
                "done",
                "pending",
                "stopped"
            ]
        );
    }
}
