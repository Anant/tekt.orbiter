//! Screen space kept for the open rail, so a maximised window stops beside it instead of under it (#368).
//!
//! Windows calls this an AppBar and X11 calls it a strut. Under a Wayland compositor with layers the
//! rail's own surface asks for it (layer.rs), and macOS has nothing of the kind, so there the rail
//! only lies over what is behind it.
//!
//! What is held here comes off the work area the system reports, for Orbiter too. Placing the rail in
//! that work area would walk it inward by its own width every time it looked, so everything that
//! places Orbiter goes by `free_area`, which gives our own room back.

use crate::dock::Side;
use crate::settings_window::Rect;
use std::sync::{Mutex, MutexGuard};
use tauri::{AppHandle, Manager, Monitor};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Claim {
    pub side: Side,
    pub rect: Rect,
    /// The whole screen, taskbar and all.
    pub screen: Rect,
}

pub trait Edge {
    /// Asks for the room, or moves what is already held. Answers with what was given, which stands
    /// clear of a taskbar on the same edge.
    fn take(&mut self, claim: &Claim) -> Result<Rect, String>;
    /// Gives everything back. Called at most once for each time room was taken or refused.
    fn free(&mut self);
    /// Whether the system would now give another place than the one held.
    fn moved(&self, _claim: &Claim, _given: Rect) -> bool {
        false
    }
}

pub struct Reservation<E: Edge> {
    edge: E,
    held: Option<(Claim, Rect)>,
    /// The window manager put the rail outside its own room. It is not asked again this session.
    refused: bool,
}

impl<E: Edge> Reservation<E> {
    pub fn new(edge: E) -> Self {
        Self {
            edge,
            held: None,
            refused: false,
        }
    }

    /// Where the rail stands: in its room, or where it was going to be when there is none to have.
    pub fn hold(&mut self, claim: Claim) -> Rect {
        if self.refused {
            return claim.rect;
        }
        if let Some((held, given)) = self.held {
            if held == claim && !self.edge.moved(&held, given) {
                return given;
            }
        }
        match self.edge.take(&claim) {
            Ok(given) => {
                self.held = Some((claim, given));
                given
            }
            Err(error) => {
                eprintln!("Could not keep screen space for Orbiter: {error}");
                self.held = None;
                self.edge.free();
                claim.rect
            }
        }
    }

    pub fn release(&mut self) {
        if self.held.take().is_some() {
            self.edge.free();
        }
    }

    /// Whether the room has to be asked for again: a taskbar came to this edge, or left it.
    pub fn moved(&self) -> bool {
        self.held
            .is_some_and(|(claim, given)| self.edge.moved(&claim, given))
    }

    /// Lets go for good where the rail was pushed out of its own room. Says whether it did.
    pub fn pushed_out(&mut self, reported: Rect, slack: i32) -> bool {
        let out = self.held.is_some_and(|(claim, given)| match claim.side {
            Side::Left => reported.x >= given.x + given.width - slack,
            Side::Right => reported.x + reported.width <= given.x + slack,
        });
        if out {
            self.refused = true;
            self.release();
        }
        out
    }

    /// A reported work area with our own room given back. Only where the area really stops at the
    /// room: the system applies a change after it has answered, and until then nothing is missing.
    pub fn without(&self, area: Rect) -> Rect {
        let Some((claim, given)) = self.held else {
            return area;
        };
        match claim.side {
            Side::Left if area.x == given.x + given.width => Rect {
                x: given.x,
                width: area.width + given.width,
                ..area
            },
            Side::Right if area.x + area.width == given.x => Rect {
                width: area.width + given.width,
                ..area
            },
            _ => area,
        }
    }
}

impl<E: Edge> Drop for Reservation<E> {
    fn drop(&mut self) {
        self.release();
    }
}

pub struct Room(Mutex<Reservation<Native>>);

impl Room {
    fn lock(&self) -> MutexGuard<'_, Reservation<Native>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Dropped by Tauri as it quits, restarts, or hands over to the updater's installer, which leaves
/// through `process::exit` and passes no exit event.
struct OnExit(AppHandle);

impl tauri::Resource for OnExit {}

impl Drop for OnExit {
    fn drop(&mut self) {
        release(&self.0);
    }
}

pub fn setup(app: &AppHandle) {
    app.manage(Room(Mutex::new(Reservation::new(Native::new(app)))));
    app.resources_table().add(OnExit(app.clone()));
}

fn with<T>(app: &AppHandle, ask: impl FnOnce(&mut Reservation<Native>) -> T) -> Option<T> {
    app.try_state::<Room>().map(|room| ask(&mut room.lock()))
}

pub fn hold(app: &AppHandle, claim: Claim) -> Rect {
    with(app, |room| room.hold(claim)).unwrap_or(claim.rect)
}

pub fn release(app: &AppHandle) {
    with(app, Reservation::release);
}

pub fn moved(app: &AppHandle) -> bool {
    with(app, |room| room.moved()).unwrap_or(false)
}

pub fn pushed_out(app: &AppHandle, reported: Rect, slack: i32) -> bool {
    with(app, |room| room.pushed_out(reported, slack)).unwrap_or(false)
}

/// The work area as it would be without the rail, in the screen's own pixels.
pub fn free_area(app: &AppHandle, monitor: &Monitor) -> Rect {
    let area = Rect::work_area(monitor);
    with(app, |room| room.without(area)).unwrap_or(area)
}

/// Along the edge from the top of the screen to the bottom. The shell cuts it to what is free.
#[cfg(any(test, windows))]
fn strip(claim: &Claim) -> Rect {
    Rect {
        x: match claim.side {
            Side::Left => claim.screen.x,
            Side::Right => claim.screen.x + claim.screen.width - claim.rect.width,
        },
        y: claim.screen.y,
        width: claim.rect.width,
        height: claim.screen.height,
    }
}

/// The shell moves only the edge a taskbar is on, which leaves the strip too narrow or too wide.
#[cfg(any(test, windows))]
fn at_width(side: Side, offered: Rect, width: i32) -> Rect {
    Rect {
        x: match side {
            Side::Left => offered.x,
            Side::Right => offered.x + offered.width - width,
        },
        width,
        ..offered
    }
}

/// `_NET_WM_STRUT_PARTIAL`, measured from the edges of the desktop and not of the screen. Nothing where
/// another screen lies beyond the edge: a strut there would take that whole screen with it.
#[cfg(any(test, target_os = "linux"))]
fn strut(claim: &Claim, screens: &[Rect]) -> Option<[i32; 12]> {
    let (rect, right_of) = (claim.rect, |r: &Rect| r.x + r.width);
    let beyond = screens.iter().any(|screen| {
        let level = screen.y < rect.y + rect.height && rect.y < screen.y + screen.height;
        level
            && match claim.side {
                Side::Left => screen.x < claim.screen.x,
                Side::Right => right_of(screen) > right_of(&claim.screen),
            }
    });
    if beyond {
        return None;
    }
    let desktop = screens.iter().map(right_of).max()?;
    let (top, bottom) = (rect.y, rect.y + rect.height - 1);
    let mut strut = [0; 12];
    match claim.side {
        Side::Left => (strut[0], strut[4], strut[5]) = (right_of(&rect), top, bottom),
        Side::Right => (strut[1], strut[6], strut[7]) = (desktop - rect.x, top, bottom),
    }
    Some(strut)
}

#[cfg(windows)]
pub struct Native {
    app: AppHandle,
    /// The window the shell knows as a bar, as a number: a handle is not `Send`.
    bar: Option<isize>,
}

#[cfg(windows)]
impl Native {
    fn new(app: &AppHandle) -> Self {
        Self {
            app: app.clone(),
            bar: None,
        }
    }

    fn ask(bar: isize, message: u32, edge: u32, rect: Rect) -> (usize, Rect) {
        use windows::Win32::Foundation::{HWND, RECT};
        use windows::Win32::UI::Shell::{SHAppBarMessage, APPBARDATA};
        let mut data = APPBARDATA {
            cbSize: std::mem::size_of::<APPBARDATA>() as u32,
            hWnd: HWND(bar as *mut std::ffi::c_void),
            uCallbackMessage: callback(),
            uEdge: edge,
            rc: RECT {
                left: rect.x,
                top: rect.y,
                right: rect.x + rect.width,
                bottom: rect.y + rect.height,
            },
            ..Default::default()
        };
        let said = unsafe { SHAppBarMessage(message, &mut data) };
        let rc = data.rc;
        (
            said,
            Rect {
                x: rc.left,
                y: rc.top,
                width: rc.right - rc.left,
                height: rc.bottom - rc.top,
            },
        )
    }

    fn offered(bar: isize, claim: &Claim) -> Rect {
        use windows::Win32::UI::Shell::ABM_QUERYPOS;
        let (_, offered) = Self::ask(bar, ABM_QUERYPOS, edge(claim.side), strip(claim));
        at_width(claim.side, offered, claim.rect.width)
    }
}

#[cfg(windows)]
fn edge(side: Side) -> u32 {
    use windows::Win32::UI::Shell::{ABE_LEFT, ABE_RIGHT};
    match side {
        Side::Left => ABE_LEFT,
        Side::Right => ABE_RIGHT,
    }
}

/// The shell posts this to the window when a taskbar moves. Nothing listens, because `dock::follow`
/// looks for itself, but it must not be a number that already means something to the window.
#[cfg(windows)]
fn callback() -> u32 {
    use windows::{core::w, Win32::UI::WindowsAndMessaging::RegisterWindowMessageW};
    static MESSAGE: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *MESSAGE.get_or_init(|| unsafe { RegisterWindowMessageW(w!("OrbiterRailAppBar")) })
}

#[cfg(windows)]
impl Edge for Native {
    fn take(&mut self, claim: &Claim) -> Result<Rect, String> {
        use windows::Win32::UI::Shell::{ABM_NEW, ABM_SETPOS};
        let bar = match self.bar {
            Some(bar) => bar,
            None => {
                let main = self
                    .app
                    .get_webview_window("main")
                    .ok_or("the Orbiter window is not open")?;
                let bar = main.hwnd().map_err(|e| e.to_string())?.0 as isize;
                if Self::ask(bar, ABM_NEW, edge(claim.side), claim.rect).0 == 0 {
                    return Err("Windows would not register it as an app bar".into());
                }
                self.bar = Some(bar);
                bar
            }
        };
        let place = Self::offered(bar, claim);
        let (said, given) = Self::ask(bar, ABM_SETPOS, edge(claim.side), place);
        if said == 0 {
            return Err("Windows would not give the app bar a place".into());
        }
        Ok(at_width(claim.side, given, claim.rect.width))
    }

    fn free(&mut self) {
        use windows::Win32::UI::Shell::ABM_REMOVE;
        if let Some(bar) = self.bar.take() {
            Self::ask(bar, ABM_REMOVE, 0, Rect::new(0, 0, 0, 0));
        }
    }

    fn moved(&self, claim: &Claim, given: Rect) -> bool {
        self.bar
            .is_some_and(|bar| Self::offered(bar, claim) != given)
    }
}

/// The property sits on the window and leaves with it, so a crash strands nothing.
#[cfg(target_os = "linux")]
pub struct Native {
    app: AppHandle,
}

#[cfg(target_os = "linux")]
impl Native {
    fn new(app: &AppHandle) -> Self {
        Self { app: app.clone() }
    }
}

#[cfg(target_os = "linux")]
impl Native {
    /// `None` takes the properties away.
    fn write(app: &AppHandle, strut: Option<[i32; 12]>) {
        use gtk::{gdk, prelude::*};
        let surface = app
            .get_webview_window("main")
            .and_then(|main| main.gtk_window().ok())
            .and_then(|window| window.window());
        let Some(surface) = surface.filter(|_| !crate::dock::wayland()) else {
            return;
        };
        let longs = strut.map(|strut| strut.map(|value| value.max(0) as std::ffi::c_ulong));
        // The second for a window manager that never learnt the first, which has the same four to start.
        for (name, length) in [("_NET_WM_STRUT_PARTIAL", 12), ("_NET_WM_STRUT", 4)] {
            let name = gdk::Atom::intern(name);
            match &longs {
                Some(longs) => gdk::property_change(
                    &surface,
                    &name,
                    &gdk::Atom::intern("CARDINAL"),
                    32,
                    gdk::PropMode::Replace,
                    gdk::ChangeData::ULongs(&longs[..length]),
                ),
                None => gdk::property_delete(&surface, &name),
            }
        }
    }
}

#[cfg(target_os = "linux")]
impl Edge for Native {
    fn take(&mut self, claim: &Claim) -> Result<Rect, String> {
        // layer.rs asks for its own, and any other Wayland compositor has no way to be asked.
        if crate::dock::wayland() {
            return Ok(claim.rect);
        }
        let monitors = self.app.available_monitors().map_err(|e| e.to_string())?;
        let screens: Vec<Rect> = monitors.iter().map(Rect::screen).collect();
        let strut = strut(claim, &screens);
        let (app, claim) = (self.app.clone(), *claim);
        // Once the window is up: openbox moves one that appears at 0,0 clear of any strut there, and does
        // not ask whose it is.
        gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(120), move || {
            let held = |room: &mut Reservation<Native>| room.held.map(|(held, _)| held);
            if with(&app, held).flatten() == Some(claim) {
                Self::write(&app, strut);
            }
        });
        Ok(claim.rect)
    }

    fn free(&mut self) {
        let app = self.app.clone();
        let _ = self.app.run_on_main_thread(move || Self::write(&app, None));
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
pub struct Native;

#[cfg(not(any(windows, target_os = "linux")))]
impl Native {
    fn new(_: &AppHandle) -> Self {
        Self
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
impl Edge for Native {
    fn take(&mut self, claim: &Claim) -> Result<Rect, String> {
        Ok(claim.rect)
    }

    fn free(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    const SCREEN: Rect = Rect {
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
    };
    const AREA: Rect = Rect {
        x: 0,
        y: 0,
        width: 1920,
        height: 1032,
    };

    /// A shell with a taskbar on the left that may come and go, and one bar of ours.
    #[derive(Default)]
    struct Shell {
        taskbar: i32,
        bar: Option<(Side, Rect)>,
        refuses: bool,
        log: Vec<&'static str>,
    }

    impl Shell {
        fn work_area(&self) -> Rect {
            let mut area = Rect {
                x: self.taskbar,
                width: SCREEN.width - self.taskbar,
                ..AREA
            };
            match self.bar {
                Some((Side::Left, bar)) => {
                    let to = bar.x + bar.width;
                    area.width -= to - area.x;
                    area.x = to;
                }
                Some((Side::Right, bar)) => area.width = bar.x - area.x,
                None => {}
            }
            area
        }

        fn offer(&self, claim: &Claim) -> Rect {
            let mut strip = strip(claim);
            strip.height = AREA.height;
            if claim.side == Side::Left {
                strip.x += self.taskbar;
                strip.width -= self.taskbar;
            }
            at_width(claim.side, strip, claim.rect.width)
        }
    }

    struct Fake(Rc<RefCell<Shell>>);

    impl Edge for Fake {
        fn take(&mut self, claim: &Claim) -> Result<Rect, String> {
            let mut shell = self.0.borrow_mut();
            if shell.refuses {
                return Err("no".into());
            }
            let given = shell.offer(claim);
            shell.log.push("take");
            shell.bar = Some((claim.side, given));
            Ok(given)
        }

        fn free(&mut self) {
            let mut shell = self.0.borrow_mut();
            shell.log.push("free");
            shell.bar = None;
        }

        fn moved(&self, claim: &Claim, given: Rect) -> bool {
            self.0.borrow().offer(claim) != given
        }
    }

    fn shell() -> (Rc<RefCell<Shell>>, Reservation<Fake>) {
        let shell = Rc::new(RefCell::new(Shell::default()));
        (shell.clone(), Reservation::new(Fake(shell)))
    }

    fn claim(side: Side) -> Claim {
        let x = if side == Side::Left { 0 } else { 1520 };
        Claim {
            side,
            rect: Rect::new(x, 0, 400, 1032),
            screen: SCREEN,
        }
    }

    #[test]
    fn opening_takes_the_room_and_collapsing_gives_all_of_it_back() {
        for side in [Side::Left, Side::Right] {
            let (shell, mut room) = shell();
            assert_eq!(room.hold(claim(side)), claim(side).rect);
            assert_eq!(shell.borrow().work_area().width, 1520, "{side:?}");
            room.release();
            assert_eq!(shell.borrow().work_area(), AREA, "{side:?}");
            room.release();
            assert_eq!(shell.borrow().log, ["take", "free"], "once each");
            room.hold(claim(side));
            assert_eq!(shell.borrow().work_area().width, 1520, "and again");
        }
    }

    #[test]
    fn our_own_room_never_moves_the_rail() {
        for side in [Side::Left, Side::Right] {
            let (shell, mut room) = shell();
            room.hold(claim(side));
            for _ in 0..5 {
                let area = room.without(shell.borrow().work_area());
                assert_eq!(area, AREA, "{side:?}");
                assert_eq!(room.hold(claim(side)), claim(side).rect);
            }
            assert_eq!(shell.borrow().log, ["take"], "held, not asked for again");
        }
    }

    #[test]
    fn an_area_that_has_not_caught_up_is_left_as_it_is() {
        let (_, mut room) = shell();
        room.hold(claim(Side::Right));
        assert_eq!(room.without(AREA), AREA);
        let other = Rect::new(1920, 0, 1280, 1024);
        assert_eq!(room.without(other), other, "another screen");
        room.release();
        let narrow = Rect::new(0, 0, 1520, 1032);
        assert_eq!(room.without(narrow), narrow, "nothing held, nothing added");
    }

    #[test]
    fn a_change_of_side_moves_the_one_bar() {
        let (shell, mut room) = shell();
        room.hold(claim(Side::Right));
        room.hold(claim(Side::Left));
        assert_eq!(shell.borrow().work_area(), Rect::new(400, 0, 1520, 1032));
        room.release();
        assert_eq!(shell.borrow().work_area(), AREA);
        assert_eq!(shell.borrow().log, ["take", "take", "free"]);
    }

    #[test]
    fn a_taskbar_that_comes_to_the_edge_keeps_it() {
        let (shell, mut room) = shell();
        room.hold(claim(Side::Left));
        assert!(!room.moved());
        shell.borrow_mut().taskbar = 60;
        assert!(room.moved());
        assert_eq!(room.hold(claim(Side::Left)), Rect::new(60, 0, 400, 1032));
        assert!(!room.moved());
        let area = shell.borrow().work_area();
        assert_eq!(area.x, 460);
        assert_eq!(room.without(area), Rect::new(60, 0, 1860, 1032));
    }

    #[test]
    fn nothing_is_stranded_by_a_refusal_or_by_quitting() {
        let (shell, mut room) = shell();
        room.hold(claim(Side::Right));
        shell.borrow_mut().refuses = true;
        assert_eq!(room.hold(claim(Side::Left)), claim(Side::Left).rect);
        assert_eq!(shell.borrow().bar, None, "the old room went with it");
        room.release();
        assert_eq!(shell.borrow().log, ["take", "free"]);

        shell.borrow_mut().refuses = false;
        room.hold(claim(Side::Right));
        drop(room);
        assert_eq!(shell.borrow().work_area(), AREA);
    }

    #[test]
    fn a_window_manager_that_pushes_the_rail_out_of_its_room_is_not_asked_twice() {
        for (side, out) in [(Side::Left, 400), (Side::Right, 1120)] {
            let (shell, mut room) = shell();
            let rect = room.hold(claim(side));
            assert!(!room.pushed_out(rect, 8));
            let nudged = Rect {
                x: rect.x + 3,
                ..rect
            };
            assert!(!room.pushed_out(nudged, 8), "a border, not a refusal");
            assert!(room.pushed_out(Rect { x: out, ..rect }, 8), "{side:?}");
            assert_eq!(shell.borrow().bar, None);
            assert_eq!(room.hold(claim(side)), claim(side).rect);
            assert_eq!(shell.borrow().log, ["take", "free"]);
        }
    }

    #[test]
    fn a_strut_is_measured_from_the_desktop_and_never_takes_another_screen() {
        let right = Rect::new(1920, 200, 1280, 1024);
        let one = [SCREEN];
        assert_eq!(
            strut(&claim(Side::Left), &one).unwrap()[..8],
            [400, 0, 0, 0, 0, 1031, 0, 0]
        );
        assert_eq!(
            strut(&claim(Side::Right), &one).unwrap()[..8],
            [0, 400, 0, 0, 0, 0, 0, 1031]
        );
        let two = [SCREEN, right];
        assert!(strut(&claim(Side::Left), &two).is_some());
        assert_eq!(
            strut(&claim(Side::Right), &two),
            None,
            "a screen lies beyond"
        );
        let there = Claim {
            side: Side::Right,
            rect: Rect::new(2800, 200, 400, 1024),
            screen: right,
        };
        assert_eq!(
            strut(&there, &two).unwrap()[..8],
            [0, 400, 0, 0, 0, 0, 200, 1223]
        );
        // One above the other: the wider one's edge is the desktop's, the narrower one's is not.
        let below = Rect::new(0, 1080, 1280, 1024);
        assert!(strut(&claim(Side::Right), &[SCREEN, below]).is_some());
        let inner = Claim {
            side: Side::Right,
            rect: Rect::new(880, 1080, 400, 1024),
            screen: below,
        };
        assert_eq!(strut(&inner, &[SCREEN, below]).unwrap()[1], 1040);
    }
}
