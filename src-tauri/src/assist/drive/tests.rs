use super::input::{Physical, Signal};
use super::*;
use crate::session::CancelToken;
use std::collections::VecDeque;
use std::sync::Mutex;

struct Dialog(VecDeque<ConfirmPolicy>);
impl sealed::Window for Dialog {}
impl Window for Dialog {
    fn ask(&mut self, _: &Session, prompt: Prompt<'_>, _: bool, reply: Sender<ConfirmPolicy>) {
        match prompt {
            Prompt::Consent(request) => assert!(!request.drive_consent),
            Prompt::Action { line, target, .. } => {
                assert!(!line.is_empty());
                assert_eq!(target.window, "1");
            }
        }
        if let Some(answer) = self.0.pop_front() {
            reply.send(answer).unwrap();
        }
    }
}

pub(super) struct Fake {
    target: Target,
    resolutions: VecDeque<Result<Target, Stop>>,
    monitor: Option<Monitor>,
    pub(super) posted: Vec<Event>,
    interrupt: Option<usize>,
    fail: Option<usize>,
    pub(super) looks: usize,
    presented: usize,
    opened: Vec<String>,
    /// Stop arrives while the app is being found (`Err`) or while it opens (`Ok`).
    stop_opening: Option<Result<(), Stop>>,
    arrived: usize,
    pub(super) in_named_app: bool,
    /// The page changes the button around the control after this many looks.
    routine_for_looks: Option<usize>,
    picture: Option<PermittedScreenContext>,
}
impl Scene for Fake {
    fn arrived(&mut self) {
        self.arrived += 1;
    }
    fn in_named_app(&self, _: &freefall_lines::Command, _: &Target) -> bool {
        self.arrived > 0
            && self.in_named_app
            && self
                .routine_for_looks
                .is_none_or(|looks| self.looks <= looks)
    }
    fn place(&self) -> Option<String> {
        Some("the window \"Diary\" of \"Notes\"".into())
    }
    fn sight(&mut self) -> Option<Sight> {
        self.picture.take().map(|screen| Sight {
            scene: "picture".into(),
            screen,
        })
    }
    fn look(&mut self, _: &CancelToken) -> Result<String, Stop> {
        self.looks += 1;
        Ok(format!("screen {}", self.looks))
    }
    fn present(&mut self, _: &CancelToken) -> Result<(), Stop> {
        self.presented += 1;
        Ok(())
    }
    fn open(
        &mut self,
        command: &freefall_lines::Command,
        _: &Target,
        token: &CancelToken,
    ) -> Result<(), Stop> {
        if let Some(result) = self.stop_opening.take() {
            token.cancel();
            result?;
        }
        self.opened.push(command.raw.clone());
        Ok(())
    }
}
impl Desktop for Fake {
    type Guard = ();
    fn observe(&mut self, monitor: Monitor) -> Result<(), Stop> {
        self.monitor = Some(monitor);
        Ok(())
    }
    fn resolve(&mut self, _: &freefall_lines::Command, refresh: bool) -> Result<Target, Stop> {
        if refresh {
            assert!(!self.resolutions.is_empty());
        }
        self.resolutions
            .pop_front()
            .unwrap_or_else(|| Ok(self.target.clone()))
    }
    fn post(&mut self, event: &Event, tag: u32, expected: Option<&Target>) -> Result<(), Stop> {
        assert_eq!(tag, 0x05C7D1FE);
        self.posted.push(event.clone());
        let monitor = self.monitor.as_mut().unwrap();
        if expected.is_some() {
            assert_eq!(monitor.observe(Physical::KeyDown, tag), Signal::Continue);
        }
        if self.interrupt == Some(self.posted.len()) {
            assert_eq!(monitor.observe(Physical::Escape, 0), Signal::Pause);
            assert_eq!(monitor.observe(Physical::Escape, 0), Signal::KillAll);
        }
        if self.fail == Some(self.posted.len()) {
            return Err(Stop::PostFailed);
        }
        Ok(())
    }
}
pub(super) fn fixture(effect: Effect) -> (PlanRequest, Fake) {
    let mut request = PlanRequest::new("test");
    request.mode = Mode::Drive;
    request.drive_consent = true;
    let target = Target {
        app: "mail".into(),
        window: "1".into(),
        element: "button".into(),
        parameters: "recipient A".into(),
        effect,
    };
    (
        request,
        Fake {
            target,
            resolutions: VecDeque::new(),
            monitor: None,
            posted: vec![],
            interrupt: None,
            fail: None,
            looks: 0,
            presented: 0,
            opened: vec![],
            stop_opening: None,
            arrived: 0,
            in_named_app: true,
            routine_for_looks: None,
            picture: None,
        },
    )
}
fn begin(effect: Effect) -> Drive<Fake> {
    let (request, desktop) = fixture(effect);
    Drive::begin(
        Controller::new(1),
        request,
        desktop,
        &mut Dialog([ConfirmPolicy::Yes].into()),
    )
    .unwrap()
}
fn run(d: &mut Drive<Fake>, line: &str, reply: ConfirmPolicy) -> Result<(), Stop> {
    let action =
        super::super::review_line(line, 0, &d.request, &mut Rules::new(d.request.platform));
    let plan = Plan {
        summary: String::new(),
        mode: Mode::Drive,
        actions: vec![action],
    };
    act(d, &plan, &mut Dialog([reply].into()))
}
fn act(d: &mut Drive<Fake>, plan: &Plan, window: &mut Dialog) -> Result<(), Stop> {
    let result = d.step(plan, 1, window).map(|_| ());
    if result.is_err() {
        d.controller.end(&d.session, StopReason::KillSwitch);
    }
    result
}
/// Replies in order and keeps what it was shown.
struct Script(Mutex<(VecDeque<&'static str>, Vec<String>)>);
impl Script {
    fn new(replies: &[&'static str]) -> Self {
        Self(Mutex::new((replies.iter().copied().collect(), vec![])))
    }
    fn shown(&self) -> Vec<String> {
        self.0.lock().unwrap().1.clone()
    }
}
impl crate::assist::PlannerModel for Script {
    fn complete(&self, user: &str, _: &CancelToken) -> Result<String, crate::assist::PlanError> {
        let mut state = self.0.lock().unwrap();
        state.1.push(user.into());
        let line = state.0.pop_front().expect("one model call too many");
        Ok(
            serde_json::json!({"summary": "", "lines": line.lines().collect::<Vec<_>>()})
                .to_string(),
        )
    }
}
#[test]
fn prefilled_consent_and_expired_yes_are_useless() {
    let (request, desktop) = fixture(Effect::Send);
    assert!(matches!(
        Drive::begin(
            Controller::new(1),
            request,
            desktop,
            &mut Dialog(VecDeque::new())
        ),
        Err(Stop::Denied)
    ));
    let (tx, rx) = mpsc::channel();
    tx.send(ConfirmPolicy::Yes).unwrap();
    assert_eq!(
        wait_for_yes(&CancelToken::new(), rx, Instant::now(), None),
        Err(Stop::Denied)
    );
}

#[test]
fn each_effect_requires_its_own_yes() {
    for effect in [
        Effect::Send,
        Effect::Delete,
        Effect::Pay,
        Effect::Install,
        Effect::Close,
        Effect::Other,
    ] {
        let mut d = begin(effect);
        run(&mut d, "click 10 20", ConfirmPolicy::Yes).unwrap();
        assert_eq!(d.desktop.posted.len(), 3);
        assert_eq!(
            run(&mut d, "click 10 20", ConfirmPolicy::default()),
            Err(Stop::Denied)
        );
        assert_eq!(
            run(&mut d, "click 10 20", ConfirmPolicy::Yes),
            Err(Stop::Interrupted)
        );
        assert_eq!(d.desktop.posted.len(), 3);
    }
}

#[test]
fn stale_recovery_requires_identical_target_and_payload() {
    for change in 0..5 {
        let mut d = begin(Effect::Pay);
        let old = d.desktop.target.clone();
        let mut new = old.clone();
        match change {
            1 => new.window = "2".into(),
            2 => new.parameters = "recipient B".into(),
            3 => new.element = "replacement".into(),
            _ => (),
        }
        let refreshed = if change == 4 {
            Err(Stop::Stale)
        } else {
            Ok(new)
        };
        d.desktop.resolutions = [Ok(old), Err(Stop::Stale), refreshed].into();
        let result = run(&mut d, "click 10 20", ConfirmPolicy::Yes);
        match change {
            0 => assert_eq!(result, Ok(())),
            4 => assert_eq!(result, Err(Stop::Stale)),
            _ => assert_eq!(result, Err(Stop::Changed)),
        }
        assert_eq!(d.desktop.posted.is_empty(), change != 0);
    }
}

#[test]
fn escape_releases_chord_and_drag_and_interrupts_typing() {
    use Event::*;
    for (line, n, expected) in [
        (
            "press ctrl+a",
            2,
            vec![KeyUp("a".into()), KeyUp("control".into())],
        ),
        (
            "drag 1 2 3 4",
            3,
            vec![Move((1, 2)), MouseUp("left".into(), (1, 2))],
        ),
        ("type \"hello\"", 1, vec![]),
    ] {
        let mut d = begin(Effect::Other);
        d.desktop.interrupt = Some(n);
        assert_eq!(
            run(&mut d, line, ConfirmPolicy::Yes),
            Err(Stop::Interrupted),
            "{line}"
        );
        assert_eq!(d.desktop.posted[n..], expected);
        assert!(d.session.token.is_cancelled());
    }
}
#[test]
fn failed_post_rewinds_before_mouse_up() {
    let mut d = begin(Effect::Other);
    d.desktop.fail = Some(3);
    assert_eq!(
        run(&mut d, "drag 1 2 3 4", ConfirmPolicy::Yes),
        Err(Stop::PostFailed)
    );
    assert_eq!(
        d.desktop.posted[3..],
        [Event::Move((1, 2)), Event::MouseUp("left".into(), (1, 2))]
    );
}

#[test]
fn planner_turn_paces_text_and_never_reuses_a_reply() {
    let model = Script::new(&["type \"ab\"", "click 10 20"]);
    let mut d = begin(Effect::Send);
    let started = Instant::now();
    let result = d.run_turn(&model, &mut Dialog([ConfirmPolicy::Yes].into()));
    assert_eq!(result, Err(Stop::Denied));
    assert!(started.elapsed() >= Duration::from_millis(65));
    assert_eq!(d.desktop.posted, [Event::Type('a'), Event::Type('b')]);
}

#[test]
fn target_change_after_pointer_move_never_clicks() {
    let mut d = begin(Effect::Delete);
    let old = d.desktop.target.clone();
    d.desktop.resolutions = [Ok(old.clone()), Ok(old.clone()), Ok(old)].into();
    d.desktop.target.element = "new element".into();
    assert_eq!(
        run(&mut d, "click 10 20", ConfirmPolicy::Yes),
        Err(Stop::Changed)
    );
    assert_eq!(d.desktop.posted, [Event::Move((10, 20))]);
}

#[test]
fn forged_proposal_cannot_skip_the_gate() {
    let mut d = begin(Effect::Install);
    let mut action = super::super::review_line(
        "click 10 20",
        0,
        &d.request,
        &mut Rules::new(d.request.platform),
    );
    action.requires_confirmation = false;
    let plan = Plan {
        summary: String::new(),
        mode: Mode::Drive,
        actions: vec![action],
    };
    let mut window = Dialog([ConfirmPolicy::Yes].into());
    assert_eq!(act(&mut d, &plan, &mut window), Err(Stop::Invalid));
    assert_eq!(window.0.len(), 1);
    assert!(d.desktop.posted.is_empty());
}

fn yes(n: usize) -> Dialog {
    Dialog((0..n).map(|_| ConfirmPolicy::Yes).collect())
}

#[test]
fn every_step_is_chosen_from_a_fresh_look_and_the_rest_of_a_plan_is_dropped() {
    let mut d = begin(Effect::Other);
    let model = Script::new(&[
        "click 10 20\nclick 30 40\ndone",
        "press ctrl+s",
        "done \"ok\"",
    ]);
    d.run_turn(&model, &mut yes(2)).unwrap();
    assert_eq!(d.ran, ["click 10 20", "press ctrl+s"]);
    assert!(!d.desktop.posted.contains(&Event::Move((30, 40))));
    let shown = model.shown();
    assert_eq!((shown.len(), d.desktop.looks), (3, 3));
    assert!(shown[0].contains("screen 1") && shown[0].contains("already run: none"));
    assert!(shown[2].contains("screen 3") && !shown[2].contains("screen 1"));
    assert!(shown[2].contains("1. click 10 20") && shown[2].contains("2. press ctrl+s"));
    assert!(d.report(&Ok(())).contains("click 10 20; press ctrl+s"));
}

#[test]
fn a_stopped_task_says_what_ran_and_that_it_was_not_undone() {
    let mut d = begin(Effect::Other);
    let model = Script::new(&["click 1 2", "drag 1 2 3 4"]);
    d.desktop.interrupt = Some(5);
    let result = d.run_turn(&model, &mut yes(2));
    assert_eq!(result, Err(Stop::Interrupted));
    assert_eq!(
        d.report(&result),
        "Drive stopped. Stopped by you. Steps that ran: click 1 2. They were not undone. drag 1 2 3 4 may have partly run."
    );
    let mut d = begin(Effect::Other);
    let result = d.run_turn(&Script::new(&["click 1 2"]), &mut Dialog([].into()));
    assert_eq!(result, Err(Stop::Denied));
    assert_eq!(
        d.report(&result),
        "Drive stopped. The step was not approved. No steps ran."
    );
}

#[test]
fn a_line_the_gate_refuses_never_reaches_a_prompt() {
    let mut d = begin(Effect::Other);
    d.request.sensitive_targets = vec!["password".into()];
    for line in [
        "type \"my password\"",
        "type \"rm -rf /\"",
        "open \"file:///etc\"",
    ] {
        let mut window = yes(1);
        assert!(
            matches!(
                d.step(
                    &Plan {
                        summary: String::new(),
                        mode: Mode::Drive,
                        actions: vec![super::super::review_line(
                            line,
                            1,
                            &d.request,
                            &mut Rules::new(d.request.platform),
                        )],
                    },
                    1,
                    &mut window,
                ),
                Err(Stop::Refused(_))
            ),
            "{line}"
        );
        assert_eq!(window.0.len(), 1);
    }
    assert!(d.desktop.posted.is_empty() && d.desktop.opened.is_empty());
}

#[test]
fn a_covered_window_is_brought_back_once_before_the_prompt_and_after_it() {
    let mut d = begin(Effect::Other);
    let old = d.desktop.target.clone();
    d.desktop.resolutions = [
        Err(Stop::Changed),
        Ok(old.clone()),
        Err(Stop::Changed),
        Err(Stop::Changed),
        Ok(old),
    ]
    .into();
    run(&mut d, "click 10 20", ConfirmPolicy::Yes).unwrap();
    assert_eq!(d.desktop.presented, 2);
}

#[test]
fn a_model_that_never_finishes_is_stopped() {
    let mut d = begin(Effect::Other);
    let model = Script::new(&["move 1 2"; MAX_STEPS]);
    let result = d.run_turn(&model, &mut yes(MAX_STEPS));
    assert!(matches!(result, Err(Stop::Refused(_))));
    assert_eq!(d.ran.len(), MAX_STEPS);
}

#[test]
fn stop_while_opening_never_reads_as_finished() {
    for (stop, opened, report) in [
        (
            Err(Stop::Interrupted),
            0,
            "Drive stopped. Stopped by you. No steps ran.",
        ),
        (
            Ok(()),
            1,
            "Drive stopped. Stopped by you. Steps that ran: open \"Notepad\". They were not undone.",
        ),
    ] {
        let (mut request, mut desktop) = fixture(Effect::Other);
        request.open_only = true;
        desktop.stop_opening = Some(stop);
        let mut window = yes(1);
        let mut d = Drive::begin(Controller::new(1), request, desktop, &mut window).unwrap();
        let result = d.run_turn(&crate::assist::NamedApp("Notepad".into()), &mut window);
        assert_eq!(result, Err(Stop::Interrupted));
        assert_eq!(d.desktop.opened.len(), opened);
        assert_eq!(d.report(&result), report);
    }
}

#[test]
fn a_key_that_moves_focus_is_still_released_and_the_next_look_sees_the_change() {
    for (line, down) in [("press tab", "tab"), ("press enter", "return")] {
        let mut d = begin(Effect::Other);
        let old = d.desktop.target.clone();
        // Before the prompt, after it, and before the key goes down. Then focus is elsewhere.
        d.desktop.resolutions = [Ok(old.clone()), Ok(old.clone()), Ok(old.clone())].into();
        d.desktop.target.element = "next field".into();
        let model = Script::new(&[line, "done"]);
        d.run_turn(&model, &mut yes(1)).unwrap();
        assert_eq!(
            d.desktop.posted,
            [Event::KeyDown(down.into()), Event::KeyUp(down.into())]
        );
        assert_eq!((d.ran.len(), d.desktop.looks), (1, 2));
        assert_eq!(model.shown().len(), 2);
    }
    // A second key going down still needs the control that was approved.
    let mut d = begin(Effect::Other);
    let old = d.desktop.target.clone();
    d.desktop.resolutions = [Ok(old.clone()), Ok(old.clone()), Ok(old)].into();
    d.desktop.target.element = "next field".into();
    assert_eq!(
        run(&mut d, "press ctrl+a", ConfirmPolicy::Yes),
        Err(Stop::Changed)
    );
    assert_eq!(
        d.desktop.posted,
        [
            Event::KeyDown("control".into()),
            Event::KeyUp("control".into())
        ]
    );
}

#[test]
fn controls_left_of_and_above_the_primary_screen_can_be_used() {
    use Event::*;
    for (line, expected) in [
        (
            "click -900 400",
            vec![
                Move((-900, 400)),
                MouseDown("left".into(), (-900, 400)),
                MouseUp("left".into(), (-900, 400)),
            ],
        ),
        ("move 10 -300", vec![Move((10, -300))]),
        (
            "scroll -900 -20 0 120",
            vec![Move((-900, -20)), Scroll((-900, -20), 0, 120)],
        ),
        (
            "drag -900 400 -100 -5",
            vec![
                Move((-900, 400)),
                MouseDown("left".into(), (-900, 400)),
                Move((-100, -5)),
                MouseUp("left".into(), (-100, -5)),
            ],
        ),
    ] {
        let mut d = begin(Effect::Other);
        run(&mut d, line, ConfirmPolicy::Yes).unwrap();
        assert_eq!(d.desktop.posted, expected, "{line}");
    }
    // A screenshot has no negative side, and Guide points into one.
    let mut guide = PlanRequest::new("test");
    guide.mode = Mode::Guide;
    let action = |line: &str| {
        super::super::review_line(line, 0, &guide, &mut Rules::new(guide.platform)).disposition
    };
    assert_eq!(action("click -900 400"), Disposition::Refused);
    assert_eq!(
        super::super::parse_request_line("click -900 400", 0, &guide)
            .map(|p| matches!(p, super::super::Parsed::Rejected(_))),
        Some(true)
    );
}

#[test]
fn open_only_asks_once_runs_one_open_and_nothing_else() {
    let start = |window: &mut Dialog| {
        let (mut request, desktop) = fixture(Effect::Other);
        request.open_only = true;
        Drive::begin(Controller::new(1), request, desktop, window).unwrap()
    };
    let mut window = yes(2);
    let mut d = start(&mut window);
    d.run_turn(&crate::assist::NamedApp("Notepad".into()), &mut window)
        .unwrap();
    assert_eq!(window.0.len(), 1);
    assert_eq!(d.desktop.opened, ["open \"Notepad\""]);
    assert_eq!(d.desktop.looks, 0);
    for reply in ["click 1 2", "type \"x\""] {
        let mut window = yes(1);
        let mut d = start(&mut window);
        assert_eq!(
            d.run_turn(&Script::new(&[reply]), &mut window),
            Err(Stop::Invalid)
        );
        assert!(d.desktop.posted.is_empty());
    }
}

/// Says yes to everything and keeps whether each action would have counted down.
#[derive(Default)]
struct Shown(Vec<(String, bool)>);
impl sealed::Window for Shown {}
impl Window for Shown {
    fn ask(&mut self, _: &Session, prompt: Prompt<'_>, safe: bool, reply: Sender<ConfirmPolicy>) {
        let line = match prompt {
            Prompt::Consent(_) => "consent",
            Prompt::Action { line, .. } => line,
        };
        self.0.push((line.into(), safe));
        reply.send(ConfirmPolicy::Yes).unwrap();
    }
}

fn leading(effect: Effect, app: &str, task: &str) -> (PlanRequest, Fake) {
    let (mut request, desktop) = fixture(effect);
    request.request = format!("open {app} and {task}");
    request.leading = Some(crate::assist::Leading {
        app: app.into(),
        task: task.into(),
    });
    (request, desktop)
}

/// Runs `lines` after the named app opened, and returns what was asked about them.
fn shown(effect: Effect, inside: bool, lines: &[&'static str]) -> Vec<(String, bool)> {
    let (request, mut desktop) = leading(effect, "Paint", "draw");
    desktop.in_named_app = inside;
    let mut window = Shown::default();
    let mut d = Drive::begin(Controller::new(1), request, desktop, &mut window).unwrap();
    d.run_turn(&Script::new(&[lines, &["done"]].concat()), &mut window)
        .unwrap();
    assert_eq!(
        window.0[..2],
        [
            ("consent".to_string(), false),
            ("open \"Paint\"".to_string(), false)
        ]
    );
    window.0.split_off(2)
}

#[test]
fn a_screen_that_changed_during_the_countdown_gets_no_input() {
    for line in ["click 1 2", "type \"x\"", "press 5", "scroll 1 2 0 120"] {
        let (request, mut desktop) = leading(Effect::Other, "Paint", "draw");
        desktop.routine_for_looks = Some(1);
        let mut window = Shown::default();
        let mut d = Drive::begin(Controller::new(1), request, desktop, &mut window).unwrap();
        let ended = d.run_turn(&Script::new(&[line, "done"]), &mut window);
        assert_eq!(ended, Err(Stop::Changed), "{line}");
        // The countdown was shown as safe on the first look. The second look is the one that counts.
        assert_eq!(window.0.last(), Some(&(line.to_string(), true)));
        assert_eq!(d.desktop.looks, 2);
        assert!(d.desktop.posted.is_empty());
        assert_eq!(d.ran, ["open \"Paint\""]);
    }
}

#[test]
fn the_named_app_opens_without_the_model_which_then_gets_only_the_task() {
    for (app, task) in [("Paint", "draw a circle"), ("Slack", "type hello")] {
        let (request, desktop) = leading(Effect::Other, app, task);
        let model = Script::new(&["click 1 2", "done"]);
        let mut window = Shown::default();
        let mut d = Drive::begin(Controller::new(1), request, desktop, &mut window).unwrap();
        d.run_turn(&model, &mut window).unwrap();
        let open = format!("open \"{app}\"");
        assert_eq!(d.desktop.opened, [open.clone()]);
        // One look for each plan, and one more before the click the countdown let through.
        assert_eq!((d.desktop.arrived, d.desktop.looks), (1, 3));
        assert_eq!(d.ran, [open.as_str(), "click 1 2"]);
        let shown = model.shown();
        assert_eq!(shown.len(), 2);
        assert!(
            shown[0].contains(&format!("Request: {task}\n")),
            "{}",
            shown[0]
        );
        assert!(shown[0].contains(&format!("1. {open}")));
    }
}

#[test]
fn an_app_that_does_not_open_leaves_the_model_unasked() {
    let (request, mut desktop) = leading(Effect::Other, "Paint", "draw");
    desktop.stop_opening = Some(Err(Stop::Interrupted));
    let model = Script::new(&[]);
    let mut window = Shown::default();
    let mut d = Drive::begin(Controller::new(1), request, desktop, &mut window).unwrap();
    assert_eq!(d.run_turn(&model, &mut window), Err(Stop::Interrupted));
    assert_eq!((d.desktop.arrived, d.desktop.looks), (0, 0));
    assert!(model.shown().is_empty());
}

#[test]
fn routine_steps_count_down_in_the_named_app_and_nothing_else_does() {
    let routine = [
        "click 1 2",
        "double 1 2",
        "press 5",
        "press ctrl+s",
        "type \"x\"",
        "move 1 2",
        "scroll 1 2 0 120",
    ];
    let safe = |shown: Vec<(String, bool)>| shown.into_iter().map(|(_, safe)| safe).collect();
    let all: Vec<bool> = safe(shown(Effect::Other, true, &routine));
    assert_eq!(all, [true; 7]);
    // Another app or window, whatever the step.
    let all: Vec<bool> = safe(shown(Effect::Other, false, &routine));
    assert_eq!(all, [false; 7]);
    let asks = ["drag 1 2 3 4", "open \"Slack\""];
    let all: Vec<bool> = safe(shown(Effect::Other, true, &asks));
    assert_eq!(all, [false; 2]);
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
        let all: Vec<bool> = safe(shown(effect.clone(), true, &routine));
        assert_eq!(all, [false; 7], "{effect:?}");
    }
}

#[test]
fn a_request_that_names_no_app_keeps_an_approval_on_every_step() {
    let (request, mut desktop) = fixture(Effect::Other);
    desktop.arrived = 1;
    let mut window = Shown::default();
    let mut d = Drive::begin(Controller::new(1), request, desktop, &mut window).unwrap();
    let model = Script::new(&["click 1 2", "press 5", "type \"x\"", "move 1 2", "done"]);
    d.run_turn(&model, &mut window).unwrap();
    let safe: Vec<bool> = window.0.iter().map(|(_, safe)| *safe).collect();
    assert_eq!(safe, [false, false, false, false, true]);
}

#[test]
fn a_picture_plans_one_step_and_its_positions_move_to_the_screen() {
    struct Sees(Script, Mutex<Vec<String>>);
    impl crate::assist::PlannerModel for Sees {
        fn complete(
            &self,
            user: &str,
            token: &CancelToken,
        ) -> Result<String, crate::assist::PlanError> {
            self.0.complete(user, token)
        }
        fn sees(&self) -> Option<&dyn crate::assist::MultimodalPlannerModel> {
            Some(self)
        }
    }
    impl crate::assist::MultimodalPlannerModel for Sees {
        fn complete_with_screen(
            &self,
            user: &str,
            _: &PermittedScreenContext,
            _: &CancelToken,
        ) -> Result<String, crate::assist::PlanError> {
            self.1.lock().unwrap().push(user.into());
            Ok(r#"{"lines":["click 3 4"]}"#.into())
        }
    }
    let picture = || {
        PermittedScreenContext::new(
            crate::os::PermittedCapture {
                target: crate::os::CaptureTarget::Window(1),
                app_id: "paint.exe".into(),
                origin_x: -900,
                origin_y: 40,
                width: 8,
                height: 8,
            },
            crate::model_clients::ImageMediaType::Png,
            "aGk=".into(),
        )
        .unwrap()
    };
    let mut d = begin(Effect::Unknown);
    d.desktop.picture = Some(picture());
    let model = Sees(Script::new(&["done"]), Mutex::default());
    d.run_turn(&model, &mut yes(1)).unwrap();
    assert_eq!(d.desktop.posted[0], Event::Move((-897, 44)));
    assert_eq!(d.ran, ["click -897 44 left x1"]);
    let seen = model.1.lock().unwrap();
    assert!(seen.len() == 1 && seen[0].contains("picture"), "{seen:?}");
    // The next look was rich enough, so it went as text.
    assert_eq!(model.0.shown().len(), 1);
    // A model that cannot see is never offered the picture.
    let mut d = begin(Effect::Other);
    d.desktop.picture = Some(picture());
    d.run_turn(&Script::new(&["done"]), &mut yes(0)).unwrap();
    assert!(d.desktop.picture.is_some());
}

#[test]
fn a_position_in_a_picture_keeps_everything_else_about_the_step() {
    for (line, moved) in [
        ("move 1 2", "move 11 22"),
        ("double 1 2", "double 11 22"),
        ("click 1 2", "click 11 22 left x1"),
        ("rightclick 1, 2", "click 11 22 right x1"),
        ("click 1 2 middle x3", "click 11 22 middle x3"),
        ("scroll 1 2 0 -120", "scroll 11 22 0 -120"),
        ("drag 1 2 3 4", "drag 11 22 13 24"),
        ("press ctrl+s", "press ctrl+s"),
        ("type \"1 2\"", "type \"1 2\""),
    ] {
        let Some(freefall_lines::Parsed::Command(command)) =
            freefall_lines::parse_desktop_line(line, 0, true)
        else {
            panic!("{line}")
        };
        assert_eq!(on_screen(&command, (10, 20)), moved);
    }
}
