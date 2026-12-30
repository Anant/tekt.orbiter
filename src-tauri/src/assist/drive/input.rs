use super::{resolve, Desktop, Stop, Target};
use crate::session::{CancelToken, Controller, Session, StopReason};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::{Duration, Instant};

pub const EVENT_TAG: u32 = 0x05C7D1FE;

#[derive(Clone, Copy)]
pub enum Physical {
    Escape,
    KeyDown,
    MouseDown,
    /// A button went down on one of Orbiter's own windows, where Cancel and Now are.
    OwnClick,
    Scroll,
    Move,
    KeyUp,
    MouseUp,
}
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Signal {
    Continue,
    Pause,
    KillAll,
}

pub struct Monitor {
    controller: Controller,
    session: Session,
    pub(super) prompting: Arc<AtomicBool>,
    /// The prompt will answer itself when its countdown ends.
    pub(super) counting: Arc<AtomicBool>,
    escape: Option<Instant>,
    moves: [Option<Instant>; 2],
    signal: Signal,
}

impl Drop for Monitor {
    fn drop(&mut self) {
        // A disappearing input observer must never leave a live worker.
        self.session.token.cancel();
    }
}

impl Monitor {
    pub(super) fn new(controller: Controller, session: Session) -> Self {
        Self {
            controller,
            session,
            prompting: Arc::default(),
            counting: Arc::default(),
            escape: None,
            moves: [None; 2],
            signal: Signal::Continue,
        }
    }
    /// For hands whose last look at the target takes long enough to press Stop.
    pub fn token(&self) -> CancelToken {
        self.session.token.clone()
    }
    pub fn observe(&mut self, event: Physical, tag: u32) -> Signal {
        self.at(event, tag, Instant::now())
    }
    fn at(&mut self, event: Physical, tag: u32, now: Instant) -> Signal {
        if tag == EVENT_TAG || self.signal == Signal::KillAll {
            return self.signal;
        }
        if matches!(event, Physical::Escape) {
            if self
                .escape
                .replace(now)
                .is_some_and(|t| now.duration_since(t) <= Duration::from_secs(1))
            {
                self.controller.stop(StopReason::KillSwitch);
                self.signal = Signal::KillAll;
                return self.signal;
            }
        } else if self.prompting.load(Ordering::Acquire) {
            // A countdown answers itself, so a key, the wheel or a click anywhere but in Orbiter is
            // the user taking over. A click in Orbiter is Cancel or Now, and its button says which.
            let takes_over = self.counting.load(Ordering::Acquire)
                && matches!(
                    event,
                    Physical::KeyDown | Physical::Scroll | Physical::MouseDown
                );
            if !takes_over {
                self.moves = [None; 2];
                return self.signal;
            }
        }
        let pause = match event {
            Physical::KeyUp | Physical::MouseUp => false,
            Physical::Move => {
                let first = self.moves[0];
                self.moves = [self.moves[1], Some(now)];
                first.is_some_and(|t| now.duration_since(t) <= Duration::from_millis(250))
            }
            _ => true,
        };
        if pause && self.signal == Signal::Continue {
            self.session.token.cancel();
            self.controller.end(&self.session, StopReason::UserInput);
            self.signal = Signal::Pause;
        }
        self.signal
    }
}

type Point = (i64, i64);
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Move(Point),
    Scroll(Point, i64, i64),
    MouseDown(String, Point),
    MouseUp(String, Point),
    KeyDown(String),
    KeyUp(String),
    /// One complete Unicode keystroke. Tag both native edges.
    Type(char),
}

pub(super) fn events(c: &freefall_lines::Command) -> Result<Vec<Event>, Stop> {
    use Event::*;
    let point = (c.int("x"), c.int("y"));
    let mut events = Vec::new();
    match c.verb.as_str() {
        "type" => {
            for ch in c.args["text"].as_str().ok_or(Stop::Invalid)?.chars() {
                if ch.is_control() {
                    return Err(Stop::Invalid);
                }
                events.push(Type(ch));
            }
        }
        "press" => {
            let keys = c.args["keys"].as_array().ok_or(Stop::Invalid)?;
            for key in keys {
                events.push(KeyDown(key.as_str().ok_or(Stop::Invalid)?.into()));
            }
            for key in keys.iter().rev() {
                events.push(KeyUp(key.as_str().ok_or(Stop::Invalid)?.into()));
            }
        }
        "move" => events.push(Move(point)),
        "scroll" => events.extend([Move(point), Scroll(point, c.int("dx"), c.int("dy"))]),
        "double" => {
            events.push(Move(point));
            for _ in 0..2 {
                events.extend([
                    MouseDown("left".into(), point),
                    MouseUp("left".into(), point),
                ]);
            }
        }
        "click" => {
            let button = c.args["button"].as_str().ok_or(Stop::Invalid)?;
            events.push(Move(point));
            for _ in 0..c.int("count") {
                events.extend([
                    MouseDown(button.into(), point),
                    MouseUp(button.into(), point),
                ]);
            }
        }
        "drag" => {
            let start = (c.int("x1"), c.int("y1"));
            events.extend([
                Move(start),
                MouseDown("left".into(), start),
                Move((c.int("x2"), c.int("y2"))),
                MouseUp("left".into(), (c.int("x2"), c.int("y2"))),
            ]);
        }
        // Never guess at an unsupported verb or hold across prompts.
        _ => return Err(Stop::Unavailable),
    }
    if events.is_empty() {
        return Err(Stop::Invalid);
    }
    Ok(events)
}

struct Held<'a, D: Desktop> {
    desktop: &'a mut D,
    downs: Vec<Event>,
}

impl<D: Desktop> Drop for Held<'_, D> {
    fn drop(&mut self) {
        for down in self.downs.drain(..).rev() {
            let up = match down {
                Event::KeyDown(key) => Event::KeyUp(key),
                Event::MouseDown(button, start) => {
                    let _ = self.desktop.post(&Event::Move(start), EVENT_TAG, None);
                    Event::MouseUp(button, start)
                }
                _ => unreachable!(),
            };
            let _ = self.desktop.post(&up, EVENT_TAG, None);
        }
    }
}

pub(super) fn play(
    desktop: &mut impl Desktop,
    token: &CancelToken,
    command: &freefall_lines::Command,
    target: &Target,
    events: Vec<Event>,
    deadline: Instant,
) -> Result<(), Stop> {
    let mut held = Held {
        desktop,
        downs: vec![],
    };
    for (i, event) in events.into_iter().enumerate() {
        if i > 0 && matches!(event, Event::Type(_)) {
            token
                .wait(Duration::from_millis(65))
                .map_err(|_| Stop::Interrupted)?;
        }
        token.check().map_err(|_| Stop::Interrupted)?;
        // Tab moves focus, and Enter can close the window, as the key goes down. The key still has
        // to come up, and only a key this step holds is ever released.
        let release = matches!(event, Event::KeyUp(_));
        if !release && resolve(held.desktop, command)? != *target {
            return Err(Stop::Changed);
        }
        token.check().map_err(|_| Stop::Interrupted)?;
        // A slow UI refresh cannot spend an expired approval. Once started,
        // the action remains cancellable and bound throughout paced typing.
        if i == 0 && Instant::now() >= deadline {
            return Err(Stop::Denied);
        }
        // A failed post may already have delivered its down edge.
        if matches!(event, Event::KeyDown(_) | Event::MouseDown(..)) {
            held.downs.push(event.clone());
        }
        if let Err(error) = held
            .desktop
            .post(&event, EVENT_TAG, (!release).then_some(target))
        {
            // A rejected precondition delivered nothing. Only an ambiguous
            // native post failure needs a compensating up for this edge.
            if error != Stop::PostFailed
                && matches!(event, Event::KeyDown(_) | Event::MouseDown(..))
            {
                held.downs.pop();
            }
            return Err(error);
        }
        if matches!(event, Event::KeyUp(_) | Event::MouseUp(..)) {
            held.downs.pop();
        }
        token.check().map_err(|_| Stop::Interrupted)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::SessionKind;
    fn monitor() -> Monitor {
        let controller = Controller::new(1);
        let session = controller.begin(SessionKind::Drive).unwrap();
        Monitor::new(controller, session)
    }
    #[test]
    fn only_physical_down_and_scroll_interrupt_immediately() {
        use Physical::*;
        for event in [KeyDown, MouseDown, OwnClick, Scroll, Escape] {
            let mut m = monitor();
            for ignored in [KeyUp, MouseUp] {
                assert_eq!(m.observe(ignored, 0), Signal::Continue);
            }
            assert_eq!(m.observe(event, 0x05C7D1FE), Signal::Continue);
            assert_eq!(m.observe(event, 0), Signal::Pause);
            assert!(m.session.token.is_cancelled());
        }
    }
    #[test]
    fn movement_uses_a_sliding_quarter_second() {
        let mut m = monitor();
        let start = Instant::now();
        for ms in [0, 100, 251] {
            assert_eq!(
                m.at(Physical::Move, 0, start + Duration::from_millis(ms)),
                Signal::Continue
            );
        }
        assert_eq!(
            m.at(Physical::Move, 0, start + Duration::from_millis(350)),
            Signal::Pause
        );
    }
    #[test]
    fn escape_restarts_after_one_second_and_kill_latches() {
        let mut m = monitor();
        let start = Instant::now();
        assert_eq!(m.at(Physical::Escape, 0, start), Signal::Pause);
        let later = start + Duration::from_millis(1001);
        assert_eq!(m.at(Physical::Escape, 0, later), Signal::Pause);
        let other = m.controller.begin(SessionKind::VoiceSearch).unwrap();
        assert_eq!(
            m.at(Physical::Escape, 0, later + Duration::from_secs(1)),
            Signal::KillAll
        );
        assert!(other.token.is_cancelled());
        assert_eq!(m.observe(Physical::Move, 0), Signal::KillAll);
    }
}
