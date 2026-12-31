//! Drive's hands on macOS: a listen-only event tap that watches for the user's own input, the
//! control under each step from Accessibility, and Quartz events for the step itself. It needs the
//! Accessibility and Input Monitoring permissions and never asks for either (principle 8).
//!
//! The switcher lists applications here, so the pinned window is a process id, and the window meant
//! is the one that application would type into.

use super::keys::{MODIFIER_MASK, VK_ESCAPE};
use crate::assist::drive::{
    input::{Event, Physical, EVENT_TAG},
    Stop,
};
use freefall_lines::keys::{flags_for, is_modifier, key_code};

pub const NOT_TRUSTED: &str = "Orbiter may not use other apps' windows. Turn it on in System Settings, Privacy & Security, Accessibility, then start Orbiter again. Until then the Drive preview can only open an app.";
pub const NOT_LISTENING: &str = "Orbiter could not notice you taking over, so Drive did not start. Turn Orbiter on in System Settings, Privacy & Security, Input Monitoring, then start it again. Until then the Drive preview can only open an app.";
pub const KEYS_WITHHELD: &str = "An app is keeping the keyboard to itself, as a password field or a terminal's Secure Keyboard Entry does. Orbiter could not notice you pressing Escape, so Drive did not go on.";

const LEFT_DOWN: u32 = 1;
const LEFT_UP: u32 = 2;
const RIGHT_DOWN: u32 = 3;
const RIGHT_UP: u32 = 4;
const MOVED: u32 = 5;
const LEFT_DRAGGED: u32 = 6;
const RIGHT_DRAGGED: u32 = 7;
const KEY_DOWN: u32 = 10;
const FLAGS_CHANGED: u32 = 12;
const SCROLL: u32 = 22;
const OTHER_DOWN: u32 = 25;
const OTHER_UP: u32 = 26;
const OTHER_DRAGGED: u32 = 27;

/// Everything `classify` answers. Key and button releases are not here: they never stop Drive.
const WATCHED: [u32; 10] = [
    LEFT_DOWN,
    RIGHT_DOWN,
    OTHER_DOWN,
    MOVED,
    LEFT_DRAGGED,
    RIGHT_DRAGGED,
    OTHER_DRAGGED,
    KEY_DOWN,
    FLAGS_CHANGED,
    SCROLL,
];

fn classify(kind: u32, keycode: i64, flags: u64, on_orbiter: impl Fn() -> bool) -> Physical {
    match kind {
        KEY_DOWN if keycode == i64::from(VK_ESCAPE) => Physical::Escape,
        // A modifier says only that the flags changed. With none left it was let go.
        FLAGS_CHANGED if flags & MODIFIER_MASK == 0 => Physical::KeyUp,
        KEY_DOWN | FLAGS_CHANGED => Physical::KeyDown,
        SCROLL => Physical::Scroll,
        MOVED | LEFT_DRAGGED | RIGHT_DRAGGED | OTHER_DRAGGED => Physical::Move,
        _ if on_orbiter() => Physical::OwnClick,
        _ => Physical::MouseDown,
    }
}

/// What one Drive event is in Quartz.
#[derive(Clone, Debug, PartialEq)]
enum Post {
    Mouse {
        kind: u32,
        button: u32,
        at: (i32, i32),
        /// Which click of a double or triple click this is. macOS does not count them itself.
        clicks: i64,
    },
    /// Pixels. Positive is up and to the left, the other way round from Drive.
    Wheel {
        up: i32,
        left: i32,
    },
    Key {
        code: u16,
        down: bool,
        flags: u64,
    },
    Text(char),
}

/// The buttons and modifiers this Drive holds. Quartz gives an event the flags it is told to and
/// does not turn a move into a drag, so both are kept here.
#[derive(Default)]
struct Held {
    flags: u64,
    button: Option<u32>,
    clicks: i64,
}

fn place((x, y): (i64, i64)) -> Result<(i32, i32), Stop> {
    Ok((
        x.try_into().map_err(|_| Stop::Invalid)?,
        y.try_into().map_err(|_| Stop::Invalid)?,
    ))
}

fn button(name: &str) -> Result<u32, Stop> {
    match name {
        "left" => Ok(0),
        "right" => Ok(1),
        "middle" => Ok(2),
        _ => Err(Stop::Invalid),
    }
}

/// The keys the other two systems send. A letter or digit is asked of `letter`, because its key code
/// names a place on the keyboard: on a French one the code for Z types W, and Command and W closes.
fn code(key: &str, letter: impl Fn(char) -> Option<u16>) -> Result<u16, Stop> {
    let mut chars = key.chars();
    if let (Some(ch), None) = (chars.next(), chars.next()) {
        if ch.is_ascii_alphanumeric() {
            return letter(ch.to_ascii_lowercase()).ok_or(Stop::Unavailable);
        }
    }
    match key {
        "cmd" | "control" | "shift" | "option" | "return" | "tab" | "space" | "delete"
        | "forwarddelete" | "escape" | "home" | "end" | "pageup" | "pagedown" | "left"
        | "right" | "up" | "down" => key_code(key).ok_or(Stop::Unavailable),
        _ => Err(Stop::Unavailable),
    }
}

impl Held {
    /// `letter` finds the key that types a letter while these flags are held.
    fn plan(&self, event: &Event, letter: impl Fn(char, u64) -> Option<u16>) -> Result<Post, Stop> {
        Ok(match event {
            Event::Move(to) => Post::Mouse {
                kind: match self.button {
                    None => MOVED,
                    Some(0) => LEFT_DRAGGED,
                    Some(1) => RIGHT_DRAGGED,
                    Some(_) => OTHER_DRAGGED,
                },
                button: self.button.unwrap_or(0),
                at: place(*to)?,
                clicks: 0,
            },
            Event::MouseDown(name, at) => {
                let button = button(name)?;
                Post::Mouse {
                    kind: [LEFT_DOWN, RIGHT_DOWN, OTHER_DOWN][button as usize],
                    button,
                    at: place(*at)?,
                    clicks: self.clicks + 1,
                }
            }
            Event::MouseUp(name, at) => {
                let button = button(name)?;
                Post::Mouse {
                    kind: [LEFT_UP, RIGHT_UP, OTHER_UP][button as usize],
                    button,
                    at: place(*at)?,
                    clicks: self.clicks.max(1),
                }
            }
            Event::Scroll(_, 0, 0) => return Err(Stop::Invalid),
            Event::Scroll(_, dx, dy) => {
                // The planner's numbers are not trusted to be sane.
                let bounded = |delta: i64| -(delta.clamp(-12_000, 12_000) as i32);
                Post::Wheel {
                    up: bounded(*dy),
                    left: bounded(*dx),
                }
            }
            Event::KeyDown(key) | Event::KeyUp(key) => {
                let down = matches!(event, Event::KeyDown(_));
                Post::Key {
                    code: code(key, |ch| letter(ch, self.flags))?,
                    down,
                    flags: self.after(key, down),
                }
            }
            Event::Type(ch) if ch.is_control() => return Err(Stop::Invalid),
            Event::Type(ch) => Post::Text(*ch),
        })
    }

    fn after(&self, key: &str, down: bool) -> u64 {
        match (is_modifier(key), down) {
            (false, _) => self.flags,
            (true, true) => self.flags | flags_for([key]),
            (true, false) => self.flags & !flags_for([key]),
        }
    }

    fn posted(&mut self, event: &Event) {
        match event {
            Event::Move(_) => self.clicks = 0,
            Event::MouseDown(name, _) => {
                self.button = button(name).ok();
                self.clicks += 1;
            }
            Event::MouseUp(..) => self.button = None,
            Event::KeyDown(key) => self.flags = self.after(key, true),
            Event::KeyUp(key) => self.flags = self.after(key, false),
            Event::Scroll(..) | Event::Type(_) => {}
        }
    }
}

/// A step that is bound to no target may only let go of what is held.
fn allowed(event: &Event, tag: u32, bound: bool) -> Result<(), Stop> {
    let lets_go = matches!(event, Event::KeyUp(_) | Event::MouseUp(..) | Event::Move(_));
    if tag == EVENT_TAG && (bound || lets_go) {
        Ok(())
    } else {
        Err(Stop::Invalid)
    }
}

#[cfg(target_os = "macos")]
pub use quartz::{ready, MacDesktop};

#[cfg(target_os = "macos")]
mod quartz {
    use super::*;
    use crate::assist::drive::{input::Monitor, stage::Hands, Desktop, Effect, Target};
    use crate::os::macos::{
        a11y_tree::ax::{self, Cf, Live, Ref},
        focus::app_id_from_path,
    };
    use crate::session::CancelToken;
    use freefall_lines::Command;
    use std::cell::RefCell;
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    };
    use std::thread::{self, JoinHandle};
    use std::time::{Duration, Instant};

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Point {
        x: f64,
        y: f64,
    }

    #[repr(C)]
    #[derive(Default)]
    struct Rect {
        origin: Point,
        size: Point,
    }

    /// An event, a port, a run loop or its source.
    type Raw = *mut c_void;
    type Callback = unsafe extern "C" fn(Raw, u32, *mut c_void, *mut c_void) -> *mut c_void;

    #[link(name = "Carbon", kind = "framework")]
    extern "C" {
        fn IsSecureEventInputEnabled() -> bool;
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        static kCGWindowOwnerPID: Ref;
        static kCGWindowBounds: Ref;
        fn CGPreflightListenEventAccess() -> bool;
        fn CGEventTapCreate(
            tap: u32,
            place: u32,
            options: u32,
            events_of_interest: u64,
            callback: Callback,
            user_info: *mut c_void,
        ) -> *mut c_void;
        fn CGEventTapEnable(tap: *mut c_void, enable: bool);
        fn CGEventSourceFlagsState(state: i32) -> u64;
        fn CGEventCreate(source: Ref) -> Raw;
        fn CGEventCreateKeyboardEvent(source: Ref, virtual_key: u16, down: bool) -> Raw;
        fn CGEventCreateMouseEvent(source: Ref, kind: u32, at: Point, button: u32) -> Raw;
        fn CGEventCreateScrollWheelEvent2(
            source: Ref,
            units: u32,
            wheels: u32,
            vertical: i32,
            horizontal: i32,
            third: i32,
        ) -> Raw;
        fn CGEventGetLocation(event: Raw) -> Point;
        fn CGEventGetFlags(event: Raw) -> u64;
        fn CGEventSetFlags(event: Raw, flags: u64);
        fn CGEventGetIntegerValueField(event: Raw, field: u32) -> i64;
        fn CGEventSetIntegerValueField(event: Raw, field: u32, value: i64);
        fn CGEventKeyboardGetUnicodeString(
            event: Raw,
            capacity: usize,
            length: *mut usize,
            text: *mut u16,
        );
        fn CGEventKeyboardSetUnicodeString(event: Raw, length: usize, text: *const u16);
        fn CGEventPost(tap: u32, event: Raw);
        fn CGWindowListCopyWindowInfo(options: u32, relative_to: u32) -> Ref;
        fn CGRectMakeWithDictionaryRepresentation(dictionary: Ref, rect: *mut Rect) -> bool;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        static kCFRunLoopDefaultMode: Ref;
        fn CFMachPortCreateRunLoopSource(allocator: Ref, port: *mut c_void, order: isize) -> Raw;
        fn CFMachPortInvalidate(port: *mut c_void);
        fn CFRunLoopGetCurrent() -> *mut c_void;
        fn CFRunLoopAddSource(run_loop: *mut c_void, source: Raw, mode: Ref);
        fn CFRunLoopRunInMode(mode: Ref, seconds: f64, return_after_source_handled: u8) -> i32;
        fn CFDictionaryGetValue(dictionary: Ref, key: Ref) -> Ref;
    }

    const HID_TAP: u32 = 0;
    const SESSION_TAP: u32 = 1;
    const LISTEN_ONLY: u32 = 1;
    const TAP_TIMED_OUT: u32 = 0xFFFF_FFFE;
    const TAP_TURNED_OFF: u32 = 0xFFFF_FFFF;
    const CLICK_STATE: u32 = 1;
    const KEYCODE: u32 = 9;
    const USER_DATA: u32 = 42;
    const HARDWARE: i32 = 1;
    const ON_SCREEN: u32 = 1;
    const PIXELS: u32 = 0;
    /// One look at the live control. An app that does not answer in it is not acted on.
    const PATIENCE: Duration = Duration::from_millis(500);

    /// Asked before the user is asked for consent and before a model is sent anything.
    pub fn ready() -> Result<(), &'static str> {
        if !unsafe { ax::AXIsProcessTrusted() } {
            return Err(NOT_TRUSTED);
        }
        // Without this the tap is made all the same and hears no keys, so Escape would do nothing.
        if !unsafe { CGPreflightListenEventAccess() } {
            return Err(NOT_LISTENING);
        }
        heard_everywhere()
    }

    /// The permission does not help while an app has secure input on: the tap lives and hears no keys.
    fn heard_everywhere() -> Result<(), &'static str> {
        if unsafe { IsSecureEventInputEnabled() } {
            return Err(KEYS_WITHHELD);
        }
        Ok(())
    }

    pub struct MacDesktop<F> {
        pid: u32,
        window: u64,
        parameters: F,
        held: Held,
        /// The controls `resolve` last answered for. `play` compares that answer with the approved
        /// one right before each event, so these are the approved ones.
        approved: Vec<(Option<(i32, i32)>, Control)>,
        token: CancelToken,
    }

    type Control = ((usize, usize), String);

    impl<F> MacDesktop<F> {
        pub fn new(parameters: F) -> Self {
            Self {
                pid: 0,
                window: 0,
                parameters,
                held: Held::default(),
                approved: Vec::new(),
                token: CancelToken::default(),
            }
        }

        /// Another control can have moved under the point since it was resolved.
        fn still_there(&self, at: (i32, i32), until: Instant) -> Result<(), Stop> {
            let live = self.live(Some(at), until)?;
            let now = (Some(at), (live.id, live.name));
            if self.approved.contains(&now) {
                Ok(())
            } else {
                Err(Stop::Changed)
            }
        }

        /// The control at `at`, or the one with the keyboard, if it is still in the window Drive
        /// was pinned to and may be used.
        fn live(&self, at: Option<(i32, i32)>, until: Instant) -> Result<Live, Stop> {
            let at = at.map(|(x, y)| (x as f32, y as f32));
            let live = ax::live(at, until).ok_or(Stop::Stale)?;
            if u32::try_from(live.pid) != Ok(self.pid) || !live.in_front_window {
                return Err(Stop::Changed);
            }
            if !live.usable {
                return Err(Stop::Invalid);
            }
            Ok(live)
        }

        fn in_front(&self, until: Instant) -> Result<String, Stop> {
            let pid = ax::front_pid(until).ok_or(Stop::Stale)?;
            if u32::try_from(pid) != Ok(self.pid) {
                return Err(Stop::Changed);
            }
            Ok(format!(
                "{} ({pid})",
                app_id_from_path(&ax::executable(pid))
            ))
        }
    }

    /// Dropping it stops the tap, and the monitor goes with the thread.
    pub struct Observer {
        stop: Arc<AtomicBool>,
        worker: Option<JoinHandle<()>>,
    }

    impl Drop for Observer {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Release);
            if let Some(worker) = self.worker.take() {
                let _ = worker.join();
            }
        }
    }

    unsafe extern "C" fn heard(
        _: Raw,
        kind: u32,
        event: *mut c_void,
        user_info: *mut c_void,
    ) -> *mut c_void {
        let monitor = unsafe { &*(user_info as *const RefCell<Option<Monitor>>) };
        let Ok(mut monitor) = monitor.try_borrow_mut() else {
            return event;
        };
        if matches!(kind, TAP_TIMED_OUT | TAP_TURNED_OFF) {
            // Drive may not go on unwatched. Dropping the monitor cancels it.
            *monitor = None;
        } else if let (Some(monitor), false) = (monitor.as_mut(), event.is_null()) {
            let tag = unsafe { CGEventGetIntegerValueField(event, USER_DATA) };
            let tag = u32::try_from(tag).unwrap_or(0);
            let keycode = unsafe { CGEventGetIntegerValueField(event, KEYCODE) };
            let flags = unsafe { CGEventGetFlags(event) };
            let on_orbiter = || over_orbiter(unsafe { CGEventGetLocation(event) });
            // Its own clicks are not worth a look at the window list.
            if tag != EVENT_TAG {
                monitor.observe(classify(kind, keycode, flags, on_orbiter), tag);
            }
        }
        event
    }

    /// Whether the frontmost window at a point is Orbiter's. No answer means it is not, which stops
    /// Drive.
    fn over_orbiter(at: Point) -> bool {
        let Some(windows) = Cf::owned(unsafe { CGWindowListCopyWindowInfo(ON_SCREEN, 0) }) else {
            return false;
        };
        let (windows, _) = windows.members(512).unwrap_or_default();
        windows
            .iter()
            .find_map(|window| {
                let bounds = unsafe { CFDictionaryGetValue(window.0, kCGWindowBounds) };
                let mut rect = Rect::default();
                if bounds.is_null()
                    || !unsafe { CGRectMakeWithDictionaryRepresentation(bounds, &mut rect) }
                {
                    return None;
                }
                let inside = (rect.origin.x..rect.origin.x + rect.size.x).contains(&at.x)
                    && (rect.origin.y..rect.origin.y + rect.size.y).contains(&at.y);
                inside.then(|| {
                    Cf::lent(unsafe { CFDictionaryGetValue(window.0, kCGWindowOwnerPID) })
                        .and_then(|pid| pid.number())
                })
            })
            .flatten()
            == Some(i64::from(std::process::id()))
    }

    fn watch(monitor: Monitor) -> Result<Observer, Stop> {
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let (made, answer) = mpsc::sync_channel(1);
        let worker = thread::Builder::new()
            .name("drive-event-tap".into())
            .spawn(move || {
                let monitor = RefCell::new(Some(monitor));
                let mask = WATCHED.iter().fold(0, |mask, kind| mask | 1u64 << kind);
                let port = unsafe {
                    CGEventTapCreate(
                        SESSION_TAP,
                        0,
                        LISTEN_ONLY,
                        mask,
                        heard,
                        (&raw const monitor).cast_mut().cast(),
                    )
                };
                let Some(tap) = Cf::owned(port) else {
                    let _ = made.send(false);
                    return;
                };
                let source =
                    Cf::owned(unsafe { CFMachPortCreateRunLoopSource(ptr::null(), port, 0) });
                if let Some(source) = &source {
                    unsafe {
                        CFRunLoopAddSource(
                            CFRunLoopGetCurrent(),
                            source.0.cast_mut(),
                            kCFRunLoopDefaultMode,
                        );
                        CGEventTapEnable(port, true);
                    }
                }
                let listening = source.is_some();
                if made.send(listening).is_ok() && listening {
                    while !stopped.load(Ordering::Acquire) && monitor.borrow().is_some() {
                        unsafe { CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.05, 0) };
                        if heard_everywhere().is_err() {
                            // Drive may not go on unwatched here either.
                            *monitor.borrow_mut() = None;
                        }
                    }
                }
                // The callback must be unable to run again before `monitor` goes.
                unsafe {
                    CGEventTapEnable(port, false);
                    CFMachPortInvalidate(port);
                }
                drop((source, tap));
            })
            .map_err(|_| Stop::Unavailable)?;
        let observer = Observer {
            stop,
            worker: Some(worker),
        };
        if answer.recv() == Ok(true) {
            Ok(observer)
        } else {
            Err(Stop::Refused(NOT_LISTENING.into()))
        }
    }

    fn cursor() -> Option<(i32, i32)> {
        let event = Cf::owned(unsafe { CGEventCreate(ptr::null()) })?;
        let at = unsafe { CGEventGetLocation(event.0.cast_mut()) };
        Some((at.x.round() as i32, at.y.round() as i32))
    }

    /// The key that types `ch` on the keyboard layout in use. Command is passed on because some
    /// layouts have other letters under it.
    fn key_for(ch: char, flags: u64) -> Option<u16> {
        (0..128).find(|code| {
            let Some(event) =
                Cf::owned(unsafe { CGEventCreateKeyboardEvent(ptr::null(), *code, true) })
            else {
                return false;
            };
            let mut text = [0u16; 4];
            let mut length = 0;
            unsafe {
                CGEventSetFlags(event.0.cast_mut(), flags & flags_for(["cmd"]));
                CGEventKeyboardGetUnicodeString(
                    event.0.cast_mut(),
                    text.len(),
                    &mut length,
                    text.as_mut_ptr(),
                );
            }
            length == 1 && text[0] == ch as u16
        })
    }

    fn made(event: Raw) -> Result<Cf, Stop> {
        Cf::owned(event).ok_or(Stop::PostFailed)
    }

    fn send(event: &Cf) {
        unsafe {
            CGEventSetIntegerValueField(event.0.cast_mut(), USER_DATA, i64::from(EVENT_TAG));
            CGEventPost(HID_TAP, event.0.cast_mut());
        }
    }

    fn key(code: u16, down: bool, flags: u64) -> Result<Cf, Stop> {
        let event = made(unsafe { CGEventCreateKeyboardEvent(ptr::null(), code, down) })?;
        unsafe {
            // It starts with whatever is held on the keyboard, and with what an arrow key needs.
            let own = CGEventGetFlags(event.0.cast_mut()) & !MODIFIER_MASK;
            CGEventSetFlags(event.0.cast_mut(), own | flags);
        }
        Ok(event)
    }

    fn deliver(post: &Post) -> Result<(), Stop> {
        match *post {
            Post::Mouse {
                kind,
                button,
                at,
                clicks,
            } => {
                let at = Point {
                    x: at.0.into(),
                    y: at.1.into(),
                };
                let event =
                    made(unsafe { CGEventCreateMouseEvent(ptr::null(), kind, at, button) })?;
                unsafe { CGEventSetIntegerValueField(event.0.cast_mut(), CLICK_STATE, clicks) };
                send(&event);
            }
            Post::Wheel { up, left } => send(&made(unsafe {
                CGEventCreateScrollWheelEvent2(ptr::null(), PIXELS, 2, up, left, 0)
            })?),
            Post::Key { code, down, flags } => send(&key(code, down, flags)?),
            Post::Text(ch) => {
                let mut units = [0; 2];
                let units = ch.encode_utf16(&mut units);
                let edges = [key(0, true, 0)?, key(0, false, 0)?];
                for event in &edges {
                    unsafe {
                        CGEventKeyboardSetUnicodeString(
                            event.0.cast_mut(),
                            units.len(),
                            units.as_ptr(),
                        )
                    };
                    send(event);
                }
            }
        }
        Ok(())
    }

    impl<F: FnMut(&Command) -> Result<(Effect, String), Stop>> Desktop for MacDesktop<F> {
        type Guard = Observer;

        fn observe(&mut self, monitor: Monitor) -> Result<Observer, Stop> {
            // A key the user already holds would change the first step and never be heard.
            if unsafe { CGEventSourceFlagsState(HARDWARE) } & MODIFIER_MASK != 0 {
                return Err(Stop::Interrupted);
            }
            self.held = Held::default();
            self.token = monitor.token();
            ready().map_err(|why| Stop::Refused(why.into()))?;
            watch(monitor)
        }

        fn resolve(&mut self, c: &Command, _refresh: bool) -> Result<Target, Stop> {
            let (effect, parameters) = (self.parameters)(c)?;
            if parameters.trim().is_empty() {
                return Err(Stop::Invalid);
            }
            let until = Instant::now() + PATIENCE;
            let app = self.in_front(until)?;
            let mut points = vec![];
            if c.args.contains_key("x") {
                points.push(Some(place((c.int("x"), c.int("y")))?));
            }
            if c.verb == "drag" {
                points.push(Some(place((c.int("x1"), c.int("y1")))?));
                points.push(Some(place((c.int("x2"), c.int("y2")))?));
            }
            if points.is_empty() {
                points.push(None);
            }
            self.approved = points
                .into_iter()
                .map(|at| self.live(at, until).map(|live| (at, (live.id, live.name))))
                .collect::<Result<_, _>>()?;
            let element: Vec<&Control> = self.approved.iter().map(|(_, control)| control).collect();
            Ok(Target {
                app,
                window: self.window.to_string(),
                element: format!("{element:?}"),
                effect,
                parameters,
            })
        }

        fn post(&mut self, event: &Event, tag: u32, expected: Option<&Target>) -> Result<(), Stop> {
            allowed(event, tag, expected.is_some())?;
            if let Some(target) = expected {
                let until = Instant::now() + PATIENCE;
                if target.window != self.window.to_string() || self.in_front(until)? != target.app {
                    return Err(Stop::Changed);
                }
                match event {
                    Event::Move(to) => self.still_there(place(*to)?, until)?,
                    Event::MouseDown(_, at) | Event::MouseUp(_, at) | Event::Scroll(at, ..) => {
                        let at = place(*at)?;
                        if cursor() != Some(at) {
                            return Err(Stop::Changed);
                        }
                        self.still_there(at, until)?;
                    }
                    _ => {}
                }
            }
            let post = self.held.plan(event, key_for)?;
            if expected.is_some() {
                heard_everywhere().map_err(|why| Stop::Refused(why.into()))?;
                // Asking the app took a while, and Stop may have been pressed meanwhile.
                self.token.check().map_err(|_| Stop::Interrupted)?;
            }
            deliver(&post)?;
            self.held.posted(event);
            if let Event::Move(to) = event {
                // Posting does not wait for the pointer, and the next event checks where it is.
                let until = Instant::now() + Duration::from_millis(200);
                while cursor() != Some(place(*to)?) && Instant::now() < until {
                    thread::sleep(Duration::from_millis(4));
                }
            }
            Ok(())
        }
    }

    impl<F: FnMut(&Command) -> Result<(Effect, String), Stop>> Hands for MacDesktop<F> {
        fn pin(&mut self, pid: u32, window: u64) {
            (self.pid, self.window) = (pid, window);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn us(ch: char, _: u64) -> Option<u16> {
        key_code(&ch.to_string())
    }

    /// Every event of a step in order, the way `play` posts them.
    fn play(line: &[Event]) -> Vec<Post> {
        let mut held = Held::default();
        let posts = line
            .iter()
            .map(|event| {
                let post = held.plan(event, us).unwrap();
                held.posted(event);
                post
            })
            .collect();
        assert_eq!((held.flags, held.button), (0, None));
        posts
    }

    #[test]
    fn the_users_own_input_is_told_apart() {
        let kind = |kind, keycode, flags, own| match classify(kind, keycode, flags, || own) {
            Physical::Escape => "escape",
            Physical::KeyDown => "key down",
            Physical::MouseDown => "mouse down",
            Physical::OwnClick => "own click",
            Physical::Scroll => "scroll",
            Physical::Move => "move",
            Physical::KeyUp => "key up",
            Physical::MouseUp => "mouse up",
        };
        assert_eq!(kind(KEY_DOWN, 53, 0, false), "escape");
        assert_eq!(kind(KEY_DOWN, 0, 0, false), "key down");
        // Command goes down, then comes up. Caps Lock is no modifier.
        assert_eq!(kind(FLAGS_CHANGED, 55, 1 << 20, false), "key down");
        assert_eq!(kind(FLAGS_CHANGED, 55, 0, false), "key up");
        assert_eq!(kind(FLAGS_CHANGED, 57, 1 << 16, false), "key up");
        for down in [LEFT_DOWN, RIGHT_DOWN, OTHER_DOWN] {
            assert_eq!(kind(down, 0, 0, false), "mouse down");
            assert_eq!(kind(down, 0, 0, true), "own click");
        }
        for moved in [MOVED, LEFT_DRAGGED, RIGHT_DRAGGED, OTHER_DRAGGED] {
            assert_eq!(kind(moved, 0, 0, true), "move");
        }
        assert_eq!(kind(SCROLL, 0, 0, true), "scroll");
    }

    #[test]
    fn a_shortcut_carries_its_modifiers_and_leaves_none_behind() {
        let key = |code, down, flags| Post::Key { code, down, flags };
        let (cmd, shift) = (1 << 20, 1 << 17);
        let name = |k: &str| k.to_string();
        assert_eq!(
            play(&[
                Event::KeyDown(name("cmd")),
                Event::KeyDown(name("shift")),
                Event::KeyDown(name("z")),
                Event::KeyUp(name("z")),
                Event::KeyUp(name("shift")),
                Event::KeyUp(name("cmd")),
            ]),
            [
                key(55, true, cmd),
                key(56, true, cmd | shift),
                key(6, true, cmd | shift),
                key(6, false, cmd | shift),
                key(56, false, cmd),
                key(55, false, 0),
            ]
        );
    }

    #[test]
    fn a_letter_is_the_key_that_types_it_on_this_keyboard() {
        // On a French keyboard the key that types Z is where W is on a US one.
        let french = |ch, _| (ch == 'z').then_some(13);
        let held = Held::default();
        let press = |key: &str| held.plan(&Event::KeyDown(key.into()), french);
        assert!(matches!(press("z"), Ok(Post::Key { code: 13, .. })));
        assert_eq!(press("w"), Err(Stop::Unavailable));
        // Not one of the keys the other systems send either.
        for key in ["f4", "capslock", "volumeup", "/", "made up"] {
            assert_eq!(press(key), Err(Stop::Unavailable), "{key}");
        }
        for (name, code) in [
            ("backspace", 51),
            ("delete", 117),
            ("enter", 36),
            ("esc", 53),
        ] {
            let key = freefall_lines::keys::normalize_key(name, true).unwrap();
            assert!(
                matches!(press(&key), Ok(Post::Key { code: sent, .. }) if sent == code),
                "{name}"
            );
        }
    }

    #[test]
    fn clicks_are_counted_and_a_move_with_the_button_down_is_a_drag() {
        let left = || "left".to_string();
        let at = (10, 20);
        let clicks = |events: &[Event]| -> Vec<(u32, i64)> {
            play(events)
                .into_iter()
                .map(|post| match post {
                    Post::Mouse { kind, clicks, .. } => (kind, clicks),
                    other => panic!("{other:?}"),
                })
                .collect()
        };
        let (down, up) = (Event::MouseDown(left(), at), Event::MouseUp(left(), at));
        assert_eq!(
            clicks(&[
                Event::Move(at),
                down.clone(),
                up.clone(),
                down.clone(),
                up.clone(),
                Event::Move(at),
                down.clone(),
                up.clone(),
            ]),
            [
                (5, 0),
                (1, 1),
                (2, 1),
                (1, 2),
                (2, 2),
                (5, 0),
                (1, 1),
                (2, 1)
            ]
        );
        assert_eq!(
            clicks(&[
                down,
                Event::Move((30, 40)),
                Event::MouseUp(left(), (30, 40))
            ]),
            [(1, 1), (6, 0), (2, 1)]
        );
    }

    #[test]
    fn the_wheel_turns_the_way_drive_means_and_no_further_than_is_sane() {
        let held = Held::default();
        let turn = |dx, dy| held.plan(&Event::Scroll((0, 0), dx, dy), us);
        // Drive's positive Y goes down the page.
        assert_eq!(turn(0, 360), Ok(Post::Wheel { up: -360, left: 0 }));
        assert_eq!(turn(-120, 0), Ok(Post::Wheel { up: 0, left: 120 }));
        assert_eq!(
            turn(i64::MIN, i64::MAX),
            Ok(Post::Wheel {
                up: -12_000,
                left: 12_000
            })
        );
        assert_eq!(turn(0, 0), Err(Stop::Invalid));
    }

    #[test]
    fn nothing_out_of_range_untagged_or_unbound_is_posted() {
        let held = Held::default();
        assert_eq!(
            held.plan(&Event::Move((i64::MAX, 0)), us),
            Err(Stop::Invalid)
        );
        assert_eq!(held.plan(&Event::Type('\n'), us), Err(Stop::Invalid));
        let odd = Event::MouseDown("fourth".into(), (0, 0));
        assert_eq!(held.plan(&odd, us), Err(Stop::Invalid));
        let press = Event::KeyDown("return".into());
        assert_eq!(allowed(&press, 0, true), Err(Stop::Invalid));
        assert_eq!(allowed(&press, EVENT_TAG, false), Err(Stop::Invalid));
        assert_eq!(allowed(&press, EVENT_TAG, true), Ok(()));
        let release = Event::KeyUp("return".into());
        assert_eq!(allowed(&release, EVENT_TAG, false), Ok(()));
        assert_eq!(
            allowed(&Event::Type('a'), EVENT_TAG, false),
            Err(Stop::Invalid)
        );
    }
}
