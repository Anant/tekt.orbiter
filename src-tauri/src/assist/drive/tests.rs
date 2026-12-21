use super::input::{Physical, Signal};
use super::*;
use crate::session::CancelToken;
use std::collections::VecDeque;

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
    d.run(&plan, &mut Dialog([reply].into()))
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
    struct Model;
    impl crate::assist::PlannerModel for Model {
        fn complete(&self, _: &str, _: &CancelToken) -> Result<String, crate::assist::PlanError> {
            Ok(r#"{"lines":["type \"ab\"","click 10 20"]}"#.into())
        }
    }
    let mut d = begin(Effect::Send);
    let started = Instant::now();
    let result = d.run_turn(&Model, &mut Dialog([ConfirmPolicy::Yes].into()));
    assert_eq!(result, Err(Stop::Denied));
    assert!(started.elapsed() >= Duration::from_millis(65));
    assert_eq!(d.desktop.posted, [Event::Type('a'), Event::Type('b')]);
}

#[test]
fn target_change_after_pointer_move_never_clicks() {
    let mut d = begin(Effect::Delete);
    let old = d.desktop.target.clone();
    d.desktop.resolutions = [Ok(old.clone()), Ok(old)].into();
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
    assert_eq!(d.run(&plan, &mut window), Err(Stop::Invalid));
    assert_eq!(window.0.len(), 1);
    assert!(d.desktop.posted.is_empty());
}
