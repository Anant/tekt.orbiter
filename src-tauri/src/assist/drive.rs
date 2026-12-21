//! Phase 1B worker boundary. Only the trusted window can answer a fresh prompt.
//! No IPC, stored grants, model calls or platform hooks on startup.
pub mod input;
use input::{Event, Monitor};

use super::{Disposition, Mode, Plan, PlanRequest, Rules};
use crate::session::{Controller, Phase, Session, SessionKind, StopReason};
use std::sync::mpsc::{self, Sender};
use std::time::{Duration, Instant};

#[derive(Default, PartialEq, Eq)]
pub enum ConfirmPolicy {
    #[default]
    Deny,
    Yes,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    Send,
    Delete,
    Pay,
    Install,
    Close,
    Other,
}

/// Stable live identities, including any recipient, amount, content hash or
/// other effective parameters that aren't present in the planner line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub app: String,
    pub window: String,
    pub element: String,
    pub parameters: String,
    pub effect: Effect,
}

pub enum Prompt<'a> {
    Consent(&'a PlanRequest),
    Action { line: &'a str, target: &'a Target },
}

// Only the native Orbiter dialog can answer in a release build. The scripted
// responder lives exclusively in the test module.
mod sealed {
    pub trait Window {}
    impl Window for rfd::MessageDialog {}
}

pub trait Window: sealed::Window {
    /// Display asynchronously. Closing the window drops the reply sender.
    fn ask(&mut self, prompt: Prompt<'_>, reply: Sender<ConfirmPolicy>);
}

impl Window for rfd::MessageDialog {
    fn ask(&mut self, prompt: Prompt<'_>, reply: Sender<ConfirmPolicy>) {
        use rfd::{MessageButtons, MessageDialogResult, MessageLevel};
        let description = match prompt {
            Prompt::Consent(request) => format!(
                "Allow Drive for this session? Each action needs a separate Yes.\n\nRequest: {:?}",
                request.request
            ),
            Prompt::Action { line, target } => format!(
                "Allow this action once?\n\nEffect: {:?}\nApp: {:?}\nWindow: {:?}\nElement: {:?}\nParameters: {:?}\nCommand: {:?}",
                target.effect, target.app, target.window, target.element, target.parameters, line
            ),
        };
        // Clone the parented dialog supplied by the shell. Never block the
        // deadline or the cancellation path on a modal native event loop.
        let dialog = self
            .clone()
            .set_title("Orbiter Drive")
            .set_level(MessageLevel::Warning)
            .set_description(description)
            .set_buttons(MessageButtons::YesNo);
        // A failed spawn drops the sender and denies the request. Late
        // replies cannot reach a later prompt, even for the same action.
        let _ = std::thread::Builder::new()
            .name("drive-confirm".into())
            .spawn(move || {
                let decision = match dialog.show() {
                    MessageDialogResult::Yes => ConfirmPolicy::Yes,
                    _ => ConfirmPolicy::Deny,
                };
                let _ = reply.send(decision);
            });
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Stop {
    Busy,
    Denied,
    Interrupted,
    Invalid,
    Stale,
    Changed,
    Unavailable,
    PostFailed,
    Planning(super::PlanError),
}

pub trait Desktop {
    /// Keep observing physical input through the first Escape, including
    /// while idle. The guard unregisters the listener on drop.
    type Guard;
    fn observe(&mut self, monitor: Monitor) -> Result<Self::Guard, Stop>;
    /// Resolve actual focus/hit-test and parameters. Reject sensitive,
    /// ambiguous or unavailable targets. Refresh discards cached UI handles.
    fn resolve(&mut self, command: &freefall_lines::Command, refresh: bool)
        -> Result<Target, Stop>;
    /// Post one synchronous event with the supplied native extra-info tag.
    /// An expected target requires a final native focus/hit-test check.
    /// Only emergency releases omit the target. Report uncertain delivery
    /// as PostFailed. All other errors must occur before any delivery.
    fn post(&mut self, event: &Event, tag: u32, expected: Option<&Target>) -> Result<(), Stop>;
}

fn resolve(desktop: &mut impl Desktop, command: &freefall_lines::Command) -> Result<Target, Stop> {
    let target = match desktop.resolve(command, false) {
        Err(Stop::Stale) => desktop.resolve(command, true),
        result => result,
    }?;
    if [&target.app, &target.window, &target.element]
        .iter()
        .any(|s| s.trim().is_empty())
    {
        return Err(Stop::Invalid);
    }
    Ok(target)
}

pub struct Drive<D: Desktop> {
    controller: Controller,
    session: Session,
    request: PlanRequest,
    desktop: D,
    prompting: std::sync::Arc<std::sync::atomic::AtomicBool>,
    _guard: D::Guard,
    rules: Rules,
}

impl<D: Desktop> Drive<D> {
    pub fn begin(
        controller: Controller,
        mut request: PlanRequest,
        mut desktop: D,
        window: &mut impl Window,
    ) -> Result<Self, Stop> {
        if request.mode != Mode::Drive {
            return Err(Stop::Invalid);
        }
        request.drive_consent = false;
        let session = controller
            .begin(SessionKind::Drive)
            .map_err(|_| Stop::Busy)?;
        controller.set_phase(&session, Phase::Working);
        let monitor = Monitor::new(controller.clone(), session.clone());
        let prompting = monitor.prompting.clone();
        let guard = desktop.observe(monitor).inspect_err(|_| {
            controller.end(
                &session,
                StopReason::Failed("Drive monitor unavailable".into()),
            );
        })?;
        let mut drive = Self {
            controller,
            session,
            rules: Rules::new(request.platform),
            request,
            desktop,
            prompting,
            _guard: guard,
        };
        drive.confirm(window, Prompt::Consent(&drive.request))?;
        drive.request.drive_consent = true;
        Ok(drive)
    }

    /// Only an explicit turn calls the planner. Takeover also cancels planning.
    pub fn run_turn(
        &mut self,
        model: &dyn super::PlannerModel,
        window: &mut impl Window,
    ) -> Result<(), Stop> {
        let plan = super::plan(model, &self.request, &self.session.token).map_err(|err| {
            self.controller.end(
                &self.session,
                StopReason::Failed("Drive planning failed".into()),
            );
            Stop::Planning(err)
        })?;
        self.run(&plan, window)
    }

    fn confirm(&self, window: &mut impl Window, prompt: Prompt<'_>) -> Result<Instant, Stop> {
        let deadline = Instant::now() + Duration::from_secs(30);
        let (tx, rx) = mpsc::channel();
        self.session.token.check().map_err(|_| Stop::Interrupted)?;
        self.prompting
            .store(true, std::sync::atomic::Ordering::Release);
        window.ask(prompt, tx);
        let result = wait_for_yes(&self.session.token, rx, deadline);
        self.prompting
            .store(false, std::sync::atomic::Ordering::Release);
        result.map(|()| deadline)
    }

    /// A failed turn ends consent. A fresh window action is required to resume.
    fn run(&mut self, plan: &Plan, window: &mut impl Window) -> Result<(), Stop> {
        let result = self.execute(plan, window);
        if let Err(error) = &result {
            self.controller.end(
                &self.session,
                StopReason::Failed(format!("Drive {error:?}")),
            );
        }
        result
    }

    fn execute(&mut self, plan: &Plan, window: &mut impl Window) -> Result<(), Stop> {
        if plan.mode != Mode::Drive || plan.actions.len() > super::MAX_LINES {
            return Err(Stop::Invalid);
        }
        for (index, action) in plan.actions.iter().enumerate() {
            if !self.controller.is_live(&self.session) {
                return Err(Stop::Interrupted);
            }
            let reviewed =
                super::review_line(&action.line, index as i64, &self.request, &mut self.rules);
            if reviewed != *action || reviewed.disposition == Disposition::Refused {
                return Err(Stop::Invalid);
            }
            if !reviewed.acting {
                continue;
            }
            if reviewed.disposition != Disposition::NeedsConfirmation
                || !reviewed.requires_confirmation
            {
                return Err(Stop::Invalid);
            }
            let line = &action.line;
            let (w, h) = self.request.bounds.unzip();
            let Some(super::Parsed::Command(command)) = super::parse_line(
                line,
                w,
                h,
                index as i64,
                None,
                self.request.platform != super::Platform::Macos,
            ) else {
                return Err(Stop::Invalid);
            };
            let events = input::events(&command)?;
            let target = resolve(&mut self.desktop, &command)?;
            let deadline = self.confirm(
                window,
                Prompt::Action {
                    line,
                    target: &target,
                },
            )?;
            input::play(
                &mut self.desktop,
                &self.session.token,
                &command,
                &target,
                events,
                deadline,
            )?;
        }
        Ok(())
    }
}

impl<D: Desktop> Drop for Drive<D> {
    fn drop(&mut self) {
        self.controller.end(&self.session, StopReason::Finished);
    }
}
fn wait_for_yes(
    token: &super::CancelToken,
    rx: mpsc::Receiver<ConfirmPolicy>,
    deadline: Instant,
) -> Result<(), Stop> {
    loop {
        token.check().map_err(|_| Stop::Interrupted)?;
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(Stop::Denied);
        }
        match rx.recv_timeout(remaining.min(Duration::from_millis(10))) {
            Ok(ConfirmPolicy::Yes) if Instant::now() < deadline => {
                return token.check().map_err(|_| Stop::Interrupted);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            _ => return Err(Stop::Denied),
        }
    }
}

#[cfg(test)]
mod tests;
