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
            Prompt::Action { line, target } => {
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
}
impl Scene for Fake {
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
