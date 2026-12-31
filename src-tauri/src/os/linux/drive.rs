//! XTest and XI2 observer adapted from Freefall clients/linux/src/x11.rs (67d3757).
//! Copyright (c) 2026 Freefall contributors. MIT, THIRD_PARTY_LICENSES/freefall-MIT.txt.
use super::{
    atspi, focus::x11_focus::active_window, keys, text_input::find_keycode_for_keysym, x11::X11,
    Session,
};
use crate::assist::drive::{
    input::{Event, Monitor, Physical, EVENT_TAG},
    stage::Hands,
    Desktop, Effect, Stop, Target,
};
use freefall_lines::Command;
use std::{sync::mpsc, time::Duration};
use x11rb::{
    connection::Connection,
    protocol::{
        xinput::{self, ConnectionExt as _},
        xproto::*,
        xtest::ConnectionExt as _,
        Event as Raw,
    },
};

/// The host pins the permitted foreground window and supplies live action
/// parameters. Coordinates must be physical pixels relative to the X root.
pub struct LinuxDesktop<F> {
    pub pid: u32,
    pub window: u64,
    pub parameters: F,
}

pub struct Observer(mpsc::Sender<()>);
impl Drop for Observer {
    fn drop(&mut self) {
        let _ = self.0.send(());
    }
}

fn unavailable<T>(_: T) -> Stop {
    Stop::Unavailable
}
fn connect() -> Result<X11, Stop> {
    X11::connect(Session::current()).map_err(unavailable)
}
type Point = (i16, i16);
fn point((x, y): (i64, i64)) -> Result<Point, Stop> {
    Ok((
        x.try_into().map_err(|_| Stop::Invalid)?,
        y.try_into().map_err(|_| Stop::Invalid)?,
    ))
}

// Drive passes raw screenshot deltas, before Freefall's line conversion.
// Positive Y scrolls down. Bound each axis even for hostile planner values.
fn wheel(dx: i64, dy: i64) -> impl Iterator<Item = u8> {
    [(dy, 5, 4), (dx, 7, 6)]
        .into_iter()
        .filter(|(d, _, _)| *d != 0)
        .flat_map(|(delta, positive, negative)| {
            let count = ((delta.unsigned_abs() + 60) / 120).clamp(1, 100);
            std::iter::repeat_n(if delta > 0 { positive } else { negative }, count as usize)
        })
}

impl X11 {
    fn keycode(&self, sym: u32) -> Result<(u8, bool), Stop> {
        self.keycodes(&[sym])?[0].ok_or(Stop::Unavailable)
    }

    fn keycodes(&self, syms: &[u32]) -> Result<Vec<Option<(u8, bool)>>, Stop> {
        let setup = self.conn.setup();
        let first = setup.min_keycode;
        let map = self
            .conn
            .get_keyboard_mapping(first, setup.max_keycode - first + 1)
            .map_err(unavailable)?
            .reply()
            .map_err(unavailable)?;
        let per = map.keysyms_per_keycode.into();
        Ok(syms
            .iter()
            .map(|sym| find_keycode_for_keysym(first, per, &map.keysyms, *sym))
            .collect())
    }

    /// Asked before the first letter goes out: stopping at the "é" leaves "caf" behind.
    fn can_type(&self, text: &str) -> Result<(), Stop> {
        let mut letters: Vec<char> = text.chars().collect();
        letters.sort_unstable();
        letters.dedup();
        // No keyboard has a key for 0.
        let syms: Vec<u32> = letters
            .iter()
            .map(|ch| keys::char_to_keysym(*ch).unwrap_or(0))
            .collect();
        let codes = self.keycodes(&syms)?;
        for (i, ch) in letters.iter().enumerate() {
            if syms[i] == 0 || codes[i].is_none() {
                return Err(Stop::Refused(format!(
                    "The keyboard layout in use has no key for “{ch}”, so Drive did not type the text."
                )));
            }
        }
        Ok(())
    }

    fn foreground(&self, pid: u32, window: u64) -> Result<String, Stop> {
        let w = active_window(&self.conn, self.root).map_err(|_| Stop::Stale)?;
        let id = self.identity(w).map_err(|_| Stop::Stale)?;
        if id.pid != pid || u64::from(w) != window {
            return Err(Stop::Changed);
        }
        let mut focus = self
            .conn
            .get_input_focus()
            .map_err(unavailable)?
            .reply()
            .map_err(unavailable)?
            .focus;
        for _ in 0..32 {
            if focus == w {
                return Ok(format!("{} ({pid})", id.app_id));
            }
            if focus == 0 || focus == self.root {
                break;
            }
            self.verify_pid(focus, pid).map_err(|_| Stop::Changed)?;
            focus = self
                .conn
                .query_tree(focus)
                .map_err(unavailable)?
                .reply()
                .map_err(|_| Stop::Stale)?
                .parent;
        }
        Err(Stop::Changed)
    }

    fn hit(&self, pid: u32, window: u64, (x, y): Point) -> Result<(), Stop> {
        let mut parent = self.root;
        let mut inside = false;
        for _ in 0..32 {
            let hit = self
                .conn
                .translate_coordinates(self.root, parent, x, y)
                .map_err(unavailable)?
                .reply()
                .map_err(unavailable)?;
            if !hit.same_screen {
                break;
            }
            if hit.child == 0 {
                return if inside { Ok(()) } else { Err(Stop::Changed) };
            }
            inside |= u64::from(hit.child) == window;
            if inside {
                self.verify_pid(hit.child, pid).map_err(|_| Stop::Changed)?;
            }
            parent = hit.child;
        }
        Err(Stop::Changed)
    }

    fn observe(
        self,
        mut on_input: impl FnMut(Physical) + Send + 'static,
    ) -> Result<Observer, Stop> {
        let _deadline = self.deadline().map_err(unavailable)?;
        let c = &self.conn;
        // An already-held modifier would change the meaning of the first
        // action without producing a new key-down for the observer.
        self.check_modifiers()?;
        c.xtest_get_version(2, 2)
            .map_err(unavailable)?
            .reply()
            .map_err(unavailable)?;
        let version = c
            .xinput_xi_query_version(2, 2)
            .map_err(unavailable)?
            .reply()
            .map_err(unavailable)?;
        if (version.major_version, version.minor_version) < (2, 1) {
            return Err(Stop::Unavailable);
        }
        let escape = u32::from(self.keycode(keys::XK_ESCAPE)?.0);
        // XTest has no extra-info field. XI2 supplies the source slave device
        // instead. Never guess based on timing or matching key values.
        let synthetic: Vec<_> = c
            .xinput_xi_query_device(0u16)
            .map_err(unavailable)?
            .reply()
            .map_err(unavailable)?
            .infos
            .into_iter()
            .filter(|d| {
                matches!(
                    d.name.as_slice(),
                    b"Virtual core XTEST pointer" | b"Virtual core XTEST keyboard"
                )
            })
            .map(|d| d.deviceid)
            .collect();
        if synthetic.len() != 2 {
            return Err(Stop::Unavailable);
        }
        let mask = xinput::XIEventMask::RAW_KEY_PRESS
            | xinput::XIEventMask::RAW_BUTTON_PRESS
            | xinput::XIEventMask::RAW_MOTION;
        c.xinput_xi_select_events(
            self.root,
            &[xinput::EventMask {
                deviceid: 1,
                mask: vec![mask],
            }],
        )
        .map_err(unavailable)?
        .check()
        .map_err(unavailable)?;
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("drive-xi2".into())
            .spawn(move || loop {
                if !matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)) {
                    break;
                }
                let (source, event) = match self.conn.poll_for_event() {
                    Ok(Some(Raw::XinputRawKeyPress(r))) => (
                        r.sourceid,
                        if r.detail == escape {
                            Physical::Escape
                        } else {
                            Physical::KeyDown
                        },
                    ),
                    Ok(Some(Raw::XinputRawButtonPress(r))) => (
                        r.sourceid,
                        if (4..=7).contains(&r.detail) {
                            Physical::Scroll
                        } else if self.over_orbiter() {
                            Physical::OwnClick
                        } else {
                            Physical::MouseDown
                        },
                    ),
                    Ok(Some(Raw::XinputRawMotion(r))) => (r.sourceid, Physical::Move),
                    Ok(Some(Raw::Error(_))) | Err(_) => break,
                    Ok(None) => {
                        std::thread::sleep(Duration::from_millis(4));
                        continue;
                    }
                    _ => continue,
                };
                if !synthetic.contains(&source) {
                    on_input(event);
                }
            })
            .map_err(unavailable)?;
        Ok(Observer(tx))
    }

    /// A raw press carries no position, so the pointer is asked where it is. No answer means the
    /// click was not in Orbiter, which stops Drive.
    fn over_orbiter(&self) -> bool {
        let mut parent = self.root;
        for _ in 0..32 {
            let Ok(Ok(at)) = self.conn.query_pointer(parent).map(|sent| sent.reply()) else {
                return false;
            };
            if at.child == 0 {
                return false;
            }
            if self.verify_pid(at.child, std::process::id()).is_ok() {
                return true;
            }
            parent = at.child;
        }
        false
    }

    fn fake(&self, kind: u8, detail: u8, (x, y): Point) -> Result<(), Stop> {
        self.conn
            .xtest_fake_input(kind, detail, 0, self.root, x, y, 0)
            .map_err(|_| Stop::PostFailed)?
            .check()
            .map_err(|_| Stop::PostFailed)
    }

    fn check_modifiers(&self) -> Result<(), Stop> {
        let state = self
            .conn
            .query_pointer(self.root)
            .map_err(unavailable)?
            .reply()
            .map_err(unavailable)?
            .mask;
        if u16::from(state) & !keys::MOD_MOD2 != 0 {
            return Err(Stop::Interrupted);
        }
        Ok(())
    }

    fn send(&self, event: &Event) -> Result<(), Stop> {
        let edge = |kind, code| self.fake(kind, code, (0, 0));
        match event {
            Event::Move(p) => self.fake(MOTION_NOTIFY_EVENT, 0, point(*p)?),
            Event::MouseDown(b, _) | Event::MouseUp(b, _) => {
                let button = match b.as_str() {
                    "left" => 1,
                    "middle" => 2,
                    "right" => 3,
                    _ => return Err(Stop::Invalid),
                };
                edge(
                    if matches!(event, Event::MouseDown(..)) {
                        BUTTON_PRESS_EVENT
                    } else {
                        BUTTON_RELEASE_EVENT
                    },
                    button,
                )
            }
            Event::Scroll(_, dx, dy) => {
                if *dx == 0 && *dy == 0 {
                    return Err(Stop::Invalid);
                }
                for button in wheel(*dx, *dy) {
                    let down = edge(BUTTON_PRESS_EVENT, button);
                    edge(BUTTON_RELEASE_EVENT, button)?;
                    down?;
                }
                Ok(())
            }
            Event::KeyDown(k) | Event::KeyUp(k) => {
                let (code, shift) = self.keycode(keysym(k)?)?;
                if shift {
                    return Err(Stop::Unavailable);
                }
                edge(
                    if matches!(event, Event::KeyDown(_)) {
                        KEY_PRESS_EVENT
                    } else {
                        KEY_RELEASE_EVENT
                    },
                    code,
                )
            }
            Event::Type(ch) => {
                self.check_modifiers()?;
                let (code, shift) =
                    self.keycode(keys::char_to_keysym(*ch).ok_or(Stop::Invalid)?)?;
                let shift = shift.then(|| self.keycode(keys::XK_SHIFT_L)).transpose()?;
                if let Some((s, _)) = shift {
                    if let Err(e) = edge(KEY_PRESS_EVENT, s) {
                        let _ = edge(KEY_RELEASE_EVENT, s);
                        return Err(e);
                    }
                }
                let down = edge(KEY_PRESS_EVENT, code);
                let up = edge(KEY_RELEASE_EVENT, code);
                if let Some((s, _)) = shift {
                    edge(KEY_RELEASE_EVENT, s)?;
                }
                down.and(up)
            }
        }
    }
}
fn keysym(k: &str) -> Result<u32, Stop> {
    Ok(match k {
        // Canonical freefall-lines names: there `delete` is Backspace.
        "control" => 0xffe3,
        "shift" => keys::XK_SHIFT_L,
        "option" => 0xffe9,
        "return" => 0xff0d,
        "tab" => keys::XK_TAB,
        "space" => 32,
        "delete" => 0xff08,
        "forwarddelete" => 0xffff,
        "escape" => keys::XK_ESCAPE,
        "home" => 0xff50,
        "left" => 0xff51,
        "up" => 0xff52,
        "right" => 0xff53,
        "down" => 0xff54,
        "pageup" => 0xff55,
        "pagedown" => 0xff56,
        "end" => 0xff57,
        s if s.len() == 1 && s.as_bytes()[0].is_ascii_alphanumeric() => {
            u32::from(s.as_bytes()[0].to_ascii_lowercase())
        }
        _ => return Err(Stop::Unavailable),
    })
}

impl<F: FnMut(&Command) -> Result<(Effect, String), Stop>> Desktop for LinuxDesktop<F> {
    type Guard = Observer;
    fn observe(&mut self, mut monitor: Monitor) -> Result<Observer, Stop> {
        connect()?.observe(move |event| {
            monitor.observe(event, 0);
        })
    }
    fn resolve(&mut self, c: &Command, _refresh: bool) -> Result<Target, Stop> {
        let x = connect()?;
        let (effect, parameters) = (self.parameters)(c)?;
        if parameters.trim().is_empty() {
            return Err(Stop::Invalid);
        }
        let _deadline = x.deadline().map_err(unavailable)?;
        let app = x.foreground(self.pid, self.window)?;
        if c.verb == "type" {
            x.can_type(c.args["text"].as_str().ok_or(Stop::Invalid)?)?;
        }
        let mut points = vec![];
        if c.args.contains_key("x") {
            points.push(point((c.int("x"), c.int("y")))?);
        }
        if c.verb == "drag" {
            points.push(point((c.int("x1"), c.int("y1")))?);
            points.push(point((c.int("x2"), c.int("y2")))?);
        }
        for p in &points {
            x.hit(self.pid, self.window, *p)?;
        }
        let window = u32::try_from(self.window).map_err(|_| Stop::Invalid)?;
        let place = x.place(window).ok_or(Stop::Stale)?;
        let element = atspi::inspect(self.pid, place, points)?;
        Ok(Target {
            app,
            window: self.window.to_string(),
            element,
            effect,
            parameters,
        })
    }
    fn post(&mut self, event: &Event, tag: u32, expected: Option<&Target>) -> Result<(), Stop> {
        if tag != EVENT_TAG {
            return Err(Stop::Invalid);
        }
        let x = connect()?;
        let _deadline = x.deadline().map_err(unavailable)?;
        if let Some(target) = expected {
            if target.window != self.window.to_string()
                || x.foreground(self.pid, self.window)? != target.app
            {
                return Err(Stop::Changed);
            }
            match event {
                Event::Move(p) => x.hit(self.pid, self.window, point(*p)?)?,
                Event::MouseDown(_, p) | Event::MouseUp(_, p) | Event::Scroll(p, ..) => {
                    let cursor = x
                        .conn
                        .query_pointer(x.root)
                        .map_err(unavailable)?
                        .reply()
                        .map_err(unavailable)?;
                    if !cursor.same_screen || (cursor.root_x, cursor.root_y) != point(*p)? {
                        return Err(Stop::Changed);
                    }
                    x.hit(self.pid, self.window, point(*p)?)?;
                }
                _ => {}
            }
        } else if !matches!(event, Event::KeyUp(_) | Event::MouseUp(..) | Event::Move(_)) {
            return Err(Stop::Invalid);
        }
        x.send(event)
    }
}

impl<F: FnMut(&Command) -> Result<(Effect, String), Stop>> Hands for LinuxDesktop<F> {
    fn pin(&mut self, pid: u32, window: u64) {
        (self.pid, self.window) = (pid, window);
    }
}

/// Wayland lets no client list, read or type into another's window, so Drive says so before it asks
/// for consent or sends anything.
pub fn ready(session: Session) -> Result<(), &'static str> {
    match session {
        Session::X11 => Ok(()),
        Session::Wayland => Err("Wayland does not let Orbiter use another app's window, so here the Drive preview can only open an app. Say “open” and the app's name, or sign in with an X11 session."),
        Session::Unknown => Err("Orbiter could not tell which kind of desktop session this is, so the Drive preview can only open an app. Say “open” and the app's name."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wheel_preserves_direction_and_limits_work() {
        assert_eq!(wheel(80, 360).collect::<Vec<_>>(), [5, 5, 5, 7]);
        assert_eq!(wheel(-1, -120).collect::<Vec<_>>(), [4, 6]);
        assert_eq!(wheel(i64::MIN, 0).count(), 100);
    }

    #[test]
    fn refuses_unknown_keys_and_out_of_range_coordinates() {
        assert_eq!(keysym("control"), Ok(0xffe3));
        assert_eq!(keysym("unknown"), Err(Stop::Unavailable));
        for (name, sym) in [("backspace", 0xff08), ("delete", 0xffff), ("enter", 0xff0d)] {
            let key = freefall_lines::keys::normalize_key(name, true).unwrap();
            assert_eq!(keysym(&key), Ok(sym), "{name}");
        }
        assert_eq!(point((65536, 0)), Err(Stop::Invalid));
    }
    #[test]
    fn only_x11_is_ready_and_the_others_say_what_still_works() {
        assert_eq!(ready(Session::X11), Ok(()));
        for session in [Session::Wayland, Session::Unknown] {
            assert!(ready(session).unwrap_err().contains("open an app"));
        }
    }
    #[test]
    fn no_untagged_or_unbound_press() {
        let mut desktop = crate::os::platform::DriveDesktop {
            pid: 1,
            window: 1,
            parameters: |_: &Command| Err(Stop::Invalid),
        };
        let event = Event::KeyDown("enter".into());
        assert_eq!(desktop.post(&event, 0, None), Err(Stop::Invalid));
        if Session::current() != Session::X11 {
            assert_eq!(
                desktop.post(&event, EVENT_TAG, None),
                Err(Stop::Unavailable)
            );
        }
    }

    #[test]
    #[ignore = "requires an isolated Xvfb display"]
    fn xvfb_xtest_round_trip() {
        let x = connect().unwrap();
        let (tx, rx) = mpsc::channel();
        let _observer = connect()
            .unwrap()
            .observe(move |event| {
                let _ = tx.send(event);
            })
            .unwrap();
        x.send(&Event::Move((25, 30))).unwrap();
        let cursor = x.conn.query_pointer(x.root).unwrap().reply().unwrap();
        assert_eq!((cursor.root_x, cursor.root_y), (25, 30));
        x.send(&Event::Type('A')).unwrap();
        x.check_modifiers().unwrap();
        assert!(matches!(
            rx.recv_timeout(Duration::from_millis(100)),
            Err(mpsc::RecvTimeoutError::Timeout)
        ));
        assert_eq!(x.foreground(0, 0), Err(Stop::Stale));
    }
}
