//! Phase 1B worker boundary. Only the trusted window can answer a fresh prompt.
//! Inline replies are scoped to a single step. No hooks run on startup.
pub mod input;
use input::{Event, Monitor};

use super::{Disposition, Mode, Plan, PlanRequest, Rules};
use crate::model_clients::PermittedScreenContext;
use crate::session::{Controller, Phase, Session, SessionKind, StopReason};
use std::sync::mpsc::{self, Sender};
use std::time::{Duration, Instant};

#[derive(Default, PartialEq, Eq)]
pub enum ConfirmPolicy {
    #[default]
    Deny,
    Yes,
    Visible,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    Send,
    Delete,
    Pay,
    Install,
    Close,
    SignIn,
    /// The classifier could not tell. Treated as risky, never as routine.
    Unknown,
    /// Types something that is on the screen and that the user did not ask for.
    Copied,
    /// Puts the clipboard on the screen, which the next look sends to the model.
    Paste,
    Other,
}

impl Effect {
    /// Shown on the approval. Routine steps carry no warning, so the ones that do stand out.
    fn risk(&self) -> Option<&'static str> {
        Some(match self {
            Self::Send => "This may send something.",
            Self::Delete => "This may delete something.",
            Self::Pay => "This may spend money.",
            Self::Install => "This may install or run something.",
            Self::Close => "This may close something and lose unsaved work.",
            Self::SignIn => "This may sign you in or out.",
            Self::Unknown => "Orbiter cannot tell what this does. Check it yourself.",
            Self::Copied => {
                "This text came from the screen, not from your request. Check it yourself."
            }
            Self::Paste => {
                "This may put what is on your clipboard on the screen, and the next step can then send it to the model."
            }
            Self::Other => return None,
        })
    }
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
    Action {
        line: &'a str,
        target: &'a Target,
        /// What the user calls the window, from [`Scene::place`].
        place: Option<String>,
    },
}

pub mod inline;
pub mod safety;
pub mod sight;
pub mod stage;

mod sealed {
    pub trait Window {}
}

pub trait Window: sealed::Window {
    fn ask(
        &mut self,
        session: &Session,
        prompt: Prompt<'_>,
        safe: bool,
        reply: Sender<ConfirmPolicy>,
    );
    fn progress(&mut self, _step: usize, _total: usize) {}
    /// A fresh cancellable row while the model picks the next step.
    fn planning(&mut self, _session: &Session) {}
    fn status(&mut self, _phase: &'static str) {}
}

fn reversible(verb: &str, effect: &Effect) -> bool {
    matches!(effect, Effect::Other) && matches!(verb, "move" | "scroll")
}

/// What may count down in the app the user named (Rahul, 2026-12-25). A drag can end in another
/// app and `open` chooses which window all of this applies to, so both always ask. So does a paste,
/// which is an effect of its own and not `Other` (Rahul, 2026-12-31).
fn routine(verb: &str, effect: &Effect) -> bool {
    matches!(effect, Effect::Other)
        && matches!(
            verb,
            "click" | "double" | "press" | "type" | "move" | "scroll"
        )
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
    /// Refused before anything was delivered, with the reason to show.
    Refused(String),
    Planning(super::PlanError),
}

impl std::fmt::Display for Stop {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Busy => "Orbiter is already listening or driving. Stop that first.",
            Self::Denied => "The step was not approved.",
            Self::Interrupted => "Stopped by you.",
            Self::Invalid => "The step could not be checked, so it did not run.",
            Self::Stale => "The control on screen went away.",
            Self::Changed => {
                "The app or control changed after you saw it, or another window (often Orbiter itself) covers it."
            }
            Self::Unavailable => "Orbiter cannot do that step on this computer yet.",
            Self::PostFailed => "The computer did not accept the input.",
            Self::Refused(why) => why,
            Self::Planning(error) => return error.fmt(f),
        })
    }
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

/// A desktop that can be looked at again after every step.
pub trait Scene: Desktop {
    /// What the model may know now. Screen text in it is data, bounded and quoted.
    fn look(&mut self, token: &super::CancelToken) -> Result<String, Stop>;
    /// Bring the pinned window back after the user answered in Orbiter's.
    fn present(&mut self, token: &super::CancelToken) -> Result<(), Stop>;
    /// Launch or switch, then act there. Refuses if `approved` is no longer what it resolves to.
    /// Checks `token` last, after everything slow. `Interrupted` and `Changed` promise that
    /// nothing was started or switched.
    fn open(
        &mut self,
        command: &freefall_lines::Command,
        approved: &Target,
        token: &super::CancelToken,
    ) -> Result<(), Stop>;
    /// The user's own words, before anything on screen is read.
    fn asked(&mut self, _words: &str) {}
    /// The app that was just opened is the one the user named.
    fn arrived(&mut self) {}
    /// Whether this resolved step lands in the window opened by the user's own words. A desktop
    /// that cannot tell says no, and the step asks.
    fn in_named_app(&self, _command: &freefall_lines::Command, _target: &Target) -> bool {
        false
    }
    /// The window in use by its title and app. `Target` has only its number, and a title may change
    /// while an approval waits without the step being a different one.
    fn place(&self) -> Option<String> {
        None
    }
    /// A picture of the window last looked at, when its controls say too little to plan from.
    fn sight(&mut self) -> Option<Sight> {
        None
    }
}

/// One picture, and what `look` said with positions counted from the picture's top left corner.
pub struct Sight {
    pub scene: String,
    pub screen: PermittedScreenContext,
}

/// Each step is one model call and one approval or countdown. A plan that needs more has lost its
/// way.
const MAX_STEPS: usize = 12;
const MAX_HISTORY_CHARS: usize = 120;
/// The click that approved a step is still moving the pointer. Escape works throughout.
const SETTLE: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 600 });
const ARRIVE: Duration = Duration::from_secs(1);

/// Reviews a proposed line again. A proposal claiming less than the gate finds was not reviewed.
fn gate(
    request: &PlanRequest,
    rules: &mut Rules,
    action: &super::ProposedAction,
    step: usize,
) -> Result<(), Stop> {
    let reviewed = super::review_line(&action.line, step as i64, request, rules);
    if reviewed.disposition == Disposition::Refused {
        return Err(Stop::Refused(format!(
            "Orbiter refused {:?}: {}",
            reviewed.line, reviewed.reason
        )));
    }
    let asks = |a: &super::ProposedAction| {
        a.acting && a.requires_confirmation && a.disposition == Disposition::NeedsConfirmation
    };
    if !asks(&reviewed) || !asks(action) {
        return Err(Stop::Invalid);
    }
    Ok(())
}

fn planning(error: super::PlanError) -> Stop {
    match error {
        super::PlanError::Cancelled => Stop::Interrupted,
        error => Stop::Planning(error),
    }
}

/// The same line with positions in a picture moved to where the picture was taken.
fn on_screen(command: &freefall_lines::Command, (left, top): (i64, i64)) -> String {
    let x = |key| command.int(key).saturating_add(left);
    let y = |key| command.int(key).saturating_add(top);
    match command.verb.as_str() {
        verb @ ("move" | "double") => format!("{verb} {} {}", x("x"), y("y")),
        "click" => format!(
            "click {} {} {} x{}",
            x("x"),
            y("y"),
            command.args["button"].as_str().unwrap_or("left"),
            command.int("count")
        ),
        "scroll" => format!(
            "scroll {} {} {} {}",
            x("x"),
            y("y"),
            command.int("dx"),
            command.int("dy")
        ),
        "drag" => format!("drag {} {} {} {}", x("x1"), y("y1"), x("x2"), y("y2")),
        _ => command.raw.clone(),
    }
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

pub struct Drive<D: Scene> {
    controller: Controller,
    session: Session,
    request: PlanRequest,
    desktop: D,
    prompting: std::sync::Arc<std::sync::atomic::AtomicBool>,
    counting: std::sync::Arc<std::sync::atomic::AtomicBool>,
    _guard: D::Guard,
    rules: Rules,
    ran: Vec<String>,
    /// Began and did not finish: some of it may have been delivered.
    partial: Option<String>,
    summary: String,
}

impl<D: Scene> Drive<D> {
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
        desktop.asked(&request.request);
        let session = controller
            .begin(SessionKind::Drive)
            .map_err(|_| Stop::Busy)?;
        controller.set_phase(&session, Phase::Working);
        let monitor = Monitor::new(controller.clone(), session.clone());
        let prompting = monitor.prompting.clone();
        let counting = monitor.counting.clone();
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
            counting,
            _guard: guard,
            ran: Vec::new(),
            partial: None,
            summary: String::new(),
        };
        // One `open` with no model has a single approval: the step itself.
        if !drive.request.open_only {
            drive.confirm(window, Prompt::Consent(&drive.request), false)?;
            window.status("done");
            drive.settle()?;
            drive.watch();
        }
        drive.request.drive_consent = true;
        Ok(drive)
    }

    /// Look, take one step, look again. Only an explicit turn calls the planner, and takeover
    /// cancels it. A failed turn ends consent: a fresh window action is required to resume.
    pub fn run_turn(
        &mut self,
        model: &dyn super::PlannerModel,
        window: &mut impl Window,
    ) -> Result<(), Stop> {
        let result = self.steps(model, window);
        if let Err(error) = &result {
            window.status("stopped");
            self.controller.end(
                &self.session,
                StopReason::Failed(format!("Drive stopped: {error}")),
            );
        }
        result
    }

    fn steps(
        &mut self,
        model: &dyn super::PlannerModel,
        window: &mut impl Window,
    ) -> Result<(), Stop> {
        let mut first = 1;
        if let Some(leading) = self.request.leading.clone().filter(|_| self.ran.is_empty()) {
            window.progress(first, 0);
            window.planning(&self.session);
            let plan = super::plan(
                &super::NamedApp(leading.app),
                &self.request,
                &self.session.token,
            )
            .map_err(planning)?;
            if !self.step(&plan, first, window)? {
                return Err(Stop::Invalid);
            }
            self.desktop.arrived();
            self.request.request = leading.task;
            first += 1;
        }
        for step in first..first + MAX_STEPS {
            window.progress(step, 0);
            window.planning(&self.session);
            if step > 1 {
                // What the last step changed is not on screen the instant it returns.
                self.settle()?;
            }
            let plan = self.next(model)?;
            self.summary = plan.summary.clone();
            if !self.step(&plan, step, window)? || self.request.open_only {
                return Ok(());
            }
        }
        Err(Stop::Refused(format!(
            "Drive stops after {MAX_STEPS} steps. Start it again to continue."
        )))
    }

    /// Looks, then asks the model for the next step: from the controls, or from one picture when the
    /// app lists too few of them.
    fn next(&mut self, model: &dyn super::PlannerModel) -> Result<Plan, Stop> {
        if !self.request.open_only {
            let scene = self.desktop.look(&self.session.token)?;
            self.request.context = self.observation(scene, "Steps already run: ");
            if let Some(eyes) = model.sees() {
                if let Some(sight) = self.desktop.sight() {
                    return self.next_from(eyes, sight);
                }
            }
        }
        super::plan(model, &self.request, &self.session.token).map_err(planning)
    }

    fn next_from(
        &self,
        model: &dyn super::MultimodalPlannerModel,
        sight: Sight,
    ) -> Result<Plan, Stop> {
        let mut request = self.request.clone();
        request.context = self.observation(
            sight.scene,
            "Steps already run, with positions on the whole screen: ",
        );
        let mut plan = super::plan_with_screen(model, &request, &sight.screen, &self.session.token)
            .map_err(planning)?;
        let picture = sight.screen.permitted();
        let origin = (i64::from(picture.origin_x), i64::from(picture.origin_y));
        for action in &mut plan.actions {
            if let Some(super::Parsed::Command(command)) =
                super::parse_request_line(&action.line, 0, &self.request)
            {
                action.line = on_screen(&command, origin);
            }
        }
        Ok(plan)
    }

    fn observation(&self, mut out: String, history: &str) -> String {
        out.push('\n');
        out.push_str(history);
        out.push_str(if self.ran.is_empty() { "none" } else { "" });
        for (i, line) in self.ran.iter().enumerate() {
            let line: String = line.chars().take(MAX_HISTORY_CHARS).collect();
            out.push_str(&format!("\n{}. {line}", i + 1));
        }
        out
    }

    /// What happened, for the user: which steps ran, and that none of them was undone.
    pub fn report(&self, result: &Result<(), Stop>) -> String {
        let mut out = match result {
            Ok(()) => "Drive finished.".to_string(),
            Err(error) => format!("Drive stopped. {error}"),
        };
        out.push_str(&match self.ran.as_slice() {
            [] => " No steps ran.".to_string(),
            steps => format!(
                " Steps that ran: {}.{}",
                steps.join("; "),
                if result.is_err() {
                    " They were not undone."
                } else {
                    ""
                }
            ),
        });
        if let Some(line) = &self.partial {
            out.push_str(&format!(" {line} may have partly run."));
        }
        if result.is_ok() && !self.request.open_only && !self.summary.trim().is_empty() {
            let summary: String = self.summary.trim().chars().take(200).collect();
            out.push_str(&format!(" The model said: {summary:?}"));
        }
        out
    }

    fn settle(&self) -> Result<(), Stop> {
        self.session
            .token
            .wait(SETTLE)
            .map_err(|_| Stop::Interrupted)
    }

    /// From here a key, a click or a steady movement is the user taking over.
    fn watch(&self) {
        self.counting
            .store(false, std::sync::atomic::Ordering::Release);
        self.prompting
            .store(false, std::sync::atomic::Ordering::Release);
    }

    /// `Ok` leaves the monitor ignoring the hand that just clicked; the caller ends that with
    /// [`Self::watch`] once the target is back in front.
    fn confirm(
        &self,
        window: &mut impl Window,
        prompt: Prompt<'_>,
        safe: bool,
    ) -> Result<Instant, Stop> {
        let deadline = Instant::now() + Duration::from_secs(30);
        let (tx, rx) = mpsc::channel();
        self.session.token.check().map_err(|_| Stop::Interrupted)?;
        self.counting
            .store(safe, std::sync::atomic::Ordering::Release);
        self.prompting
            .store(true, std::sync::atomic::Ordering::Release);
        window.ask(&self.session, prompt, safe, tx);
        let result = wait_for_yes(
            &self.session.token,
            rx,
            deadline,
            safe.then_some(inline::COUNTDOWN),
        );
        if result.is_err() {
            window.status("stopped");
            self.watch();
        }
        result.map(|()| deadline)
    }

    /// Resolves the target, bringing its window forward if Orbiter or another is in front.
    fn arrive(&mut self, command: &freefall_lines::Command) -> Result<Target, Stop> {
        let until = Instant::now() + ARRIVE;
        let mut presented = false;
        loop {
            match resolve(&mut self.desktop, command) {
                Err(Stop::Changed) if Instant::now() < until => {
                    if !presented {
                        self.desktop.present(&self.session.token)?;
                        presented = true;
                    }
                    self.session
                        .token
                        .wait(Duration::from_millis(50))
                        .map_err(|_| Stop::Interrupted)?;
                }
                result => return result,
            }
        }
    }

    /// Runs the first acting line and drops the rest: they were planned for a screen this one is
    /// about to change. `false` when the plan has nothing left to do.
    fn step(&mut self, plan: &Plan, step: usize, window: &mut impl Window) -> Result<bool, Stop> {
        if plan.mode != Mode::Drive || plan.actions.len() > super::MAX_LINES {
            return Err(Stop::Invalid);
        }
        let Some(action) = plan
            .actions
            .iter()
            .take_while(|a| a.verb != "done")
            .find(|a| a.acting || a.disposition == Disposition::Refused)
        else {
            return Ok(false);
        };
        if !self.controller.is_live(&self.session) {
            return Err(Stop::Interrupted);
        }
        gate(&self.request, &mut self.rules.clone(), action, step)?;
        let line = &action.line;
        let Some(super::Parsed::Command(command)) =
            super::parse_request_line(line, step as i64, &self.request)
        else {
            return Err(Stop::Invalid);
        };
        let opens = command.verb == "open";
        if self.request.open_only && !opens {
            return Err(Stop::Invalid);
        }
        let events = if opens {
            Vec::new()
        } else {
            input::events(&command)?
        };
        let target = self.arrive(&command)?;
        let safe = if self.request.leading.is_some() {
            routine(&command.verb, &target.effect) && self.desktop.in_named_app(&command, &target)
        } else {
            reversible(&command.verb, &target.effect)
        };
        let deadline = self.confirm(
            window,
            Prompt::Action {
                line,
                target: &target,
                place: self.desktop.place(),
            },
            safe,
        )?;
        window.status("executing");
        self.settle()?;
        // A countdown stood in for an approval, on a tree read before the model answered. A page
        // can change the button around a control and leave the control as it was, so the tree is
        // read again and the step must still be routine in it.
        if safe {
            self.desktop.look(&self.session.token)?;
        }
        let now = if opens {
            None
        } else {
            Some(self.arrive(&command)?)
        };
        if now.as_ref().is_some_and(|now| *now != target) {
            return Err(Stop::Changed);
        }
        if safe && self.request.leading.is_some() && !self.desktop.in_named_app(&command, &target) {
            return Err(Stop::Changed);
        }
        self.watch();
        gate(&self.request, &mut self.rules, action, step)?;
        self.partial = Some(line.clone());
        if opens {
            let opened = self.desktop.open(&command, &target, &self.session.token);
            if matches!(opened, Err(Stop::Interrupted | Stop::Changed)) {
                self.partial = None;
            }
            opened
        } else {
            input::play(
                &mut self.desktop,
                &self.session.token,
                &command,
                &target,
                events,
                deadline,
            )
        }?;
        self.partial = None;
        self.ran.push(line.clone());
        // Stopped while the app was already opening: the step ran, the task did not finish.
        self.session.token.check().map_err(|_| Stop::Interrupted)?;
        window.status("done");
        Ok(true)
    }
}

impl<D: Scene> Drop for Drive<D> {
    fn drop(&mut self) {
        self.controller.end(&self.session, StopReason::Finished);
    }
}
pub(crate) fn wait_for_yes(
    token: &super::CancelToken,
    rx: mpsc::Receiver<ConfirmPolicy>,
    deadline: Instant,
    countdown: Option<Duration>,
) -> Result<(), Stop> {
    let mut auto_at = None;
    loop {
        token.check().map_err(|_| Stop::Interrupted)?;
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(Stop::Denied);
        }
        // Only arm after the trusted view acknowledges a visible prompt.
        match rx.recv_timeout(remaining.min(Duration::from_millis(10))) {
            Ok(ConfirmPolicy::Visible) if auto_at.is_none() => {
                auto_at = countdown.map(|delay| Instant::now() + delay);
            }
            Ok(ConfirmPolicy::Yes) if Instant::now() < deadline => {
                return token.check().map_err(|_| Stop::Interrupted);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if auto_at.is_some_and(|at| Instant::now() >= at) && Instant::now() < deadline {
                    return token.check().map_err(|_| Stop::Interrupted);
                }
            }
            _ => return Err(Stop::Denied),
        }
    }
}

#[cfg(test)]
mod live;
#[cfg(test)]
mod tests;
