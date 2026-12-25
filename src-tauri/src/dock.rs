//! The rail stands against the left or right edge of a screen's work area, full height (#367).
//!
//! Placed from here and not from the webview: it has to be right before the window is shown, and the
//! edge has to be exact in the screen's own pixels. The opt-in floating robot is still placed by
//! src/placement.mjs, and everything here stands down for it.

use crate::reserve;
use crate::settings_window::Rect;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Mutex, MutexGuard,
};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, Monitor, WebviewWindow};

/// Logical pixels. `RAIL_WIDTH` in browser-extension/rail.js, which the browser panel is designed to.
const RAIL_WIDTH: f64 = 400.;
/// `minWidth` and `minHeight` in tauri.conf.json. Less than this is refused.
const MIN: (f64, f64) = (300., 180.);
/// How far off a reported place may be and still be the one asked for. GTK reports a few pixels out.
const SLACK: f64 = if cfg!(target_os = "linux") { 8. } else { 1. };
/// Quiet time that ends a drag, once no mouse button is down.
const SETTLE: Duration = Duration::from_millis(150);
/// How often a held header is looked at. The pointer is read as it lets go, before it can move on.
pub const HOLD: Duration = Duration::from_millis(10);
/// How often the work area is read while the rail is up. Nothing reports a taskbar that moved.
const FOLLOW: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Left,
    #[default]
    Right,
}

/// Where the rail was last put, in physical pixels of a screen with this scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Docked {
    pub rect: Rect,
    pub area: Rect,
    pub scale: f64,
    /// The screen's top-left, which tells it from the others.
    origin: (i32, i32),
}

#[derive(Default)]
struct State {
    side: Side,
    floating: bool,
    /// Since when the rail is on the screen, or about to be. Only then does it keep space there.
    up: Option<Instant>,
    at: Option<Docked>,
    /// A place the window manager gave instead of the one asked for. Asked again once, never twice.
    refused: Option<Rect>,
    drag: Drag,
}

/// A drag by the rail's own header, from the press to the release. Where it is dropped is where the
/// pointer lets go: a full-height window can still be mostly on the screen it came from.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Drag {
    #[default]
    None,
    Held {
        from: Rect,
    },
    Dropped {
        from: Rect,
        at: Option<(f64, f64)>,
    },
}

impl Drag {
    fn release(&mut self, at: Option<(f64, f64)>) {
        if let Self::Held { from } = *self {
            *self = Self::Dropped { from, at };
        }
    }

    /// Where a window that has come to rest was dropped. Nowhere, if it is where it was taken: that
    /// was a click, or a drag called off with Escape.
    fn landed(self, reported: Rect) -> Option<(f64, f64)> {
        match self {
            Self::Dropped { from, at } if from != reported => at,
            _ => None,
        }
    }
}

impl State {
    /// Whether a window at rest at `reported` has to be put back. `dropped` is the top-left of the
    /// screen a drag ended on, which counts even when the window has hardly left its place.
    fn astray(&mut self, reported: Rect, dropped: Option<(i32, i32)>) -> bool {
        let home = self.at.filter(|at| near(at.rect, reported, at.scale));
        if home.is_some_and(|at| dropped.is_none_or(|origin| origin == at.origin)) {
            self.refused = None;
            return false;
        }
        self.refused.replace(reported) != Some(reported) || dropped.is_some()
    }
}

#[derive(Default)]
pub struct Dock {
    state: Mutex<State>,
    moves: AtomicU64,
    settling: AtomicBool,
    following: AtomicBool,
    /// On Wayland, whether the rail is a layer surface (layer.rs). Decided once, before it first shows.
    layered: AtomicBool,
}

impl Dock {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[derive(Clone, Copy)]
enum On {
    /// The screen in use: under the pointer, or holding the focused window where that is all there is.
    Active,
    /// The screen the rail is on.
    Here,
}

pub fn px(logical: f64, scale: f64) -> i32 {
    (logical * scale).round() as i32
}

fn rail(area: Rect, scale: f64, side: Side) -> Rect {
    let width = px(RAIL_WIDTH, scale).min(area.width).max(px(MIN.0, scale));
    Rect {
        x: match side {
            Side::Left => area.x,
            Side::Right => (area.x + area.width - width).max(area.x),
        },
        y: area.y,
        width,
        height: area.height.max(px(MIN.1, scale)),
    }
}

/// The edge a window that was moved is meant for. The far edge of a window pulled wider does not
/// move, so resizing the rail never flips it.
fn nearer_side(area: Rect, window: Rect, now: Side) -> Side {
    let left = (window.x - area.x).abs();
    let right = (area.x + area.width - window.x - window.width).abs();
    match left.cmp(&right) {
        std::cmp::Ordering::Less => Side::Left,
        std::cmp::Ordering::Greater => Side::Right,
        std::cmp::Ordering::Equal => now,
    }
}

/// macOS and GTK report a window in pixels of its own screen's scale. The same place in another's.
#[cfg(any(test, not(windows)))]
fn rescaled(rect: Rect, own: f64, other: f64) -> Rect {
    let to = |value: i32| (f64::from(value) / own * other).round() as i32;
    Rect {
        x: to(rect.x),
        y: to(rect.y),
        width: to(rect.width),
        height: to(rect.height),
    }
}

/// Windows has one space of pixels for every screen.
#[cfg(windows)]
fn on_scale(rect: Rect, _: f64, _: f64) -> Rect {
    rect
}

#[cfg(not(windows))]
fn on_scale(rect: Rect, own: f64, other: f64) -> Rect {
    rescaled(rect, own, other)
}

/// On Wayland only the size a window reports means anything, so its place is never what is wrong.
fn placed_by_compositor(asked: Option<Docked>, reported: Rect) -> Rect {
    asked.map_or(reported, |at| Rect {
        x: at.rect.x,
        y: at.rect.y,
        ..reported
    })
}

fn near(asked: Rect, reported: Rect, scale: f64) -> bool {
    let slack = px(SLACK, scale);
    [
        asked.x - reported.x,
        asked.y - reported.y,
        asked.width - reported.width,
        asked.height - reported.height,
    ]
    .iter()
    .all(|off| off.abs() <= slack)
}

/// The saved choice, for the first time the window is shown, which can be before the webview is up.
fn choice(settings: &Value) -> (Side, bool) {
    let side = settings
        .get("dockSide")
        .and_then(|side| Side::deserialize(side).ok())
        .unwrap_or_default();
    let floating = settings.get("floatingRobot") == Some(&Value::Bool(true));
    (side, floating)
}

/// `tray`: a layer surface cannot wait minimised in a taskbar, so without a tray there would be no
/// way back to it.
pub fn setup(app: &AppHandle, settings: &Value, tray: bool) {
    let (side, floating) = choice(settings);
    wayland();
    reserve::setup(app);
    #[cfg(target_os = "linux")]
    if let Some(window) = gtk_main(app) {
        use gtk::prelude::GtkWindowExt;
        // Openbox moves a window that asks for 0,0 clear of any strut there, our own among them, unless
        // it asks by static gravity. With no frame around it the two gravities are the same place.
        window.set_gravity(gtk::gdk::Gravity::Static);
        if tray && !floating && crate::layer::available() {
            crate::layer::adopt(&window, true);
            app.state::<Dock>().layered.store(true, Ordering::Release);
        }
    }
    #[cfg(not(target_os = "linux"))]
    let _ = tray;
    {
        let mut state = app.state::<Dock>().inner().lock();
        state.side = side;
        state.floating = floating;
    }
    put(app, On::Here);
}

/// The webview owns the setting and says so here whenever it changes.
#[tauri::command]
pub fn set_dock(app: AppHandle, side: Side, floating: bool) {
    let changed = {
        let mut state = app.state::<Dock>().inner().lock();
        let changed = state.side != side || state.floating != floating;
        state.side = side;
        state.floating = floating;
        if floating {
            state.at = None;
            state.drag = Drag::None;
        }
        changed
    };
    if !changed {
        return;
    }
    if floating {
        reserve::release(&app);
    } else {
        let up = rail_up(&app).then(Instant::now);
        app.state::<Dock>().inner().lock().up = up;
        put(&app, On::Here);
        settings_aside(&app);
        follow(&app);
    }
    crate::sliver::follow_side(&app);
}

/// The other side, from the edge handle's menu.
pub fn flip(app: &AppHandle) {
    let side = match side(app) {
        Side::Left => Side::Right,
        Side::Right => Side::Left,
    };
    app.state::<Dock>().inner().lock().side = side;
    let _ = app.emit_to("main", "dock-side", side);
    crate::sliver::follow_side(app);
}

pub fn side(app: &AppHandle) -> Side {
    app.state::<Dock>().inner().lock().side
}

/// The rail is going away: collapsed, hidden, minimised. Its screen space goes at once.
pub fn put_away(app: &AppHandle) {
    app.state::<Dock>().inner().lock().up = None;
    reserve::release(app);
}

pub fn rail_up(app: &AppHandle) -> bool {
    app.get_webview_window("main")
        .is_some_and(|main| on_screen(&main))
}

/// The screen the rail is on, or was when it went away.
pub fn stands_on(app: &AppHandle) -> Option<Monitor> {
    here(app, &app.get_webview_window("main")?)
}

/// Whether a window can be put against a screen edge here.
pub fn has_edges(app: &AppHandle) -> bool {
    !wayland() || layered(app)
}

/// Whether the compositor holds the rail to its edge. It cannot float then: a layer surface is no longer
/// an ordinary window, and only a restart makes it one.
pub fn layered(app: &AppHandle) -> bool {
    app.state::<Dock>().layered.load(Ordering::Acquire)
}

#[cfg(target_os = "linux")]
fn gtk_main(app: &AppHandle) -> Option<gtk::ApplicationWindow> {
    app.get_webview_window("main")?.gtk_window().ok()
}

/// The header was pressed and the native drag is about to start. The release is watched for from here,
/// because no event tells of it, and by the time the window is quiet the pointer may be elsewhere.
#[tauri::command]
pub fn dock_drag(app: AppHandle) {
    if !is_on(&app) || wayland() {
        return;
    }
    let from = app
        .get_webview_window("main")
        .and_then(|window| reported(&window));
    let Some(from) = from else {
        return;
    };
    let before = std::mem::replace(
        &mut app.state::<Dock>().inner().lock().drag,
        Drag::Held { from },
    );
    if matches!(before, Drag::Held { .. }) {
        return;
    }
    std::thread::spawn(move || {
        let at = loop {
            match hold(&app) {
                Some((true, _)) => std::thread::sleep(HOLD),
                Some((false, at)) => break at,
                None => break None,
            }
        };
        app.state::<Dock>().inner().lock().drag.release(at);
        wait_for_quiet(&app);
    });
}

/// Whether the button is still down, then where the pointer is.
#[cfg(not(target_os = "linux"))]
pub fn hold(_: &AppHandle) -> Option<(bool, Option<(f64, f64)>)> {
    Some((button_down(), pointer()))
}

/// GTK answers only on the main thread. Nothing, when the app is on its way out.
#[cfg(target_os = "linux")]
pub fn hold(app: &AppHandle) -> Option<(bool, Option<(f64, f64)>)> {
    let (tell, told) = std::sync::mpsc::channel();
    app.run_on_main_thread(move || {
        let _ = tell.send((button_down(), pointer()));
    })
    .ok()?;
    told.recv().ok()
}

/// Where the rail is, unless the floating robot is on.
pub fn docked(app: &AppHandle) -> Option<Docked> {
    app.state::<Dock>().inner().lock().at
}

pub fn is_on(app: &AppHandle) -> bool {
    !app.state::<Dock>().inner().lock().floating
}

/// Called before the window is shown. One that was away comes up on the screen in use; one that is
/// only buried stays on its own.
pub fn before_show(app: &AppHandle, away: bool) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        crate::sliver::rail_back(&handle);
        if !is_on(&handle) {
            return;
        }
        let was_up = {
            let dock = handle.state::<Dock>();
            let mut state = dock.lock();
            state.up.replace(Instant::now()).is_some()
        };
        if away {
            put(&handle, On::Active);
        } else if !was_up || docked(&handle).is_none() {
            put(&handle, On::Here);
        }
        follow(&handle);
    });
}

/// The move shortcut. The rail keeps its side and changes screen. The shortcut's handler may run on
/// a thread of its own, and GTK answers only on the main one.
pub fn to_active(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let said = if active(&handle).is_none() {
            Err("Could not tell which screen you are using, so Orbiter stayed where it was.".into())
        } else {
            put(&handle, On::Active);
            crate::show_quietly(&handle)
                .map_err(|error| format!("Orbiter was moved, but it could not be shown: {error}"))
        };
        if let Err(said) = said {
            let _ = handle.emit_to("main", "dock-notice", said);
        }
    });
}

fn put(app: &AppHandle, on: On) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    if !is_on(app) {
        return;
    }
    let monitor = match on {
        On::Active => active(app).or_else(|| here(app, &window)),
        On::Here => here(app, &window),
    };
    match monitor {
        Some(monitor) => stand(app, &window, &monitor),
        None => eprintln!("Could not dock Orbiter: no screen was reported"),
    }
}

fn stand(app: &AppHandle, window: &WebviewWindow, monitor: &Monitor) {
    let (area, scale) = (reserve::free_area(app, monitor), monitor.scale_factor());
    let (side, up) = {
        let state = app.state::<Dock>().inner().lock();
        (state.side, state.up.is_some())
    };
    let mut rect = rail(area, scale, side);
    if layered(app) {
        // The compositor gives it the height that its own bars leave.
    } else if wayland() {
        // The compositor places it, does not say where its own bars are, and may maximise a
        // window that reaches the full height of the screen.
        rect.height = (rect.height - px(80., scale)).max(px(MIN.1, scale));
    } else if up {
        // Not under the lock: Windows can send the window its own messages before this returns.
        rect = reserve::hold(
            app,
            reserve::Claim {
                side,
                rect,
                screen: Rect::screen(monitor),
            },
        );
    }
    let at = Docked {
        rect,
        area,
        scale,
        origin: (monitor.position().x, monitor.position().y),
    };
    app.state::<Dock>().inner().lock().at = Some(at);
    #[cfg(target_os = "linux")]
    if layered(app) {
        if let Some(window) = gtk_main(app) {
            crate::layer::rail(&window, side, RAIL_WIDTH as i32);
        }
    }
    if let Err(error) = place(window, at) {
        eprintln!("Could not dock Orbiter: {error}");
    }
}

/// Windows shares one physical space between screens. A move onto a screen with another scale makes
/// Windows resize the window, and can shift it, so the size follows the move and the place is said
/// again.
#[cfg(windows)]
fn place(window: &WebviewWindow, Docked { rect, .. }: Docked) -> tauri::Result<()> {
    let at = tauri::PhysicalPosition::new(rect.x, rect.y);
    if window.is_maximized()? {
        // The rail can be placed for the microphone, which never takes the keyboard (#377).
        crate::os::windows::quiet::QuietWindow::new(window.hwnd()?.0 as isize).unmaximise();
    }
    window.set_position(at)?;
    window.set_size(tauri::PhysicalSize::new(rect.width, rect.height))?;
    window.set_position(at)
}

/// macOS and GTK share one space of points, and turn a physical value into it with the scale of the
/// screen the window is leaving. Points say it right. The size goes first: a window manager keeps a
/// window on the screen by the size it has when it is moved.
#[cfg(not(windows))]
fn place(window: &WebviewWindow, at: Docked) -> tauri::Result<()> {
    let ((x, y), (width, height)) = points(at);
    if window.is_maximized()? {
        window.unmaximize()?;
    }
    window.set_size(tauri::LogicalSize::new(width, height))?;
    if wayland() {
        return Ok(());
    }
    window.set_position(tauri::LogicalPosition::new(x, y))
}

#[cfg(any(test, not(windows)))]
fn points(Docked { rect, scale, .. }: Docked) -> ((f64, f64), (f64, f64)) {
    let point = |value: i32| f64::from(value) / scale;
    (
        (point(rect.x), point(rect.y)),
        (point(rect.width), point(rect.height)),
    )
}

fn here(app: &AppHandle, window: &WebviewWindow) -> Option<Monitor> {
    if on_screen(window) {
        if let Ok(Some(monitor)) = window.current_monitor() {
            return Some(monitor);
        }
    }
    // A hidden window has no screen on GTK. It is still the one it was put on.
    let kept =
        docked(app).and_then(|at| {
            window.available_monitors().ok()?.into_iter().find(|m| {
                (m.position().x, m.position().y) == at.origin && m.scale_factor() == at.scale
            })
        });
    kept.or_else(|| window.primary_monitor().ok().flatten())
        .or_else(|| window.available_monitors().ok()?.into_iter().next())
}

fn active(app: &AppHandle) -> Option<Monitor> {
    let focus = || crate::screen::focus().map(|point| (point.x, point.y));
    screen_at(app, pointer().or_else(focus)?)
}

fn screen_at(app: &AppHandle, (x, y): (f64, f64)) -> Option<Monitor> {
    app.monitor_from_point(x, y).ok().flatten()
}

/// Pixels of a screen with this scale to one unit of `pointer`.
pub fn per_unit(scale: f64) -> f64 {
    if cfg!(windows) {
        1.
    } else {
        scale
    }
}

/// In the space `monitor_from_point` takes: physical pixels on Windows, points elsewhere.
#[cfg(not(target_os = "linux"))]
pub fn pointer() -> Option<(f64, f64)> {
    crate::screen::pointer().map(|point| (point.x, point.y))
}

#[cfg(target_os = "linux")]
pub fn pointer() -> Option<(f64, f64)> {
    if wayland() {
        return None;
    }
    use gtk::gdk::prelude::*;
    let (_, x, y) = gtk::gdk::Display::default()?
        .default_seat()?
        .pointer()?
        .position();
    Some((f64::from(x), f64::from(y)))
}

/// A Wayland client neither places its window nor learns where it is. GDK answers on the main thread and
/// panics on any other, so `setup` asks once for the threads that come after it.
#[cfg(target_os = "linux")]
pub fn wayland() -> bool {
    use gtk::gdk::prelude::DisplayExtManual;
    static WAYLAND: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *WAYLAND.get_or_init(|| {
        gtk::gdk::Display::default().is_some_and(|display| display.backend().is_wayland())
    })
}

#[cfg(not(target_os = "linux"))]
pub fn wayland() -> bool {
    false
}

fn on_screen(window: &WebviewWindow) -> bool {
    window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(false)
}

/// The place and size the window says it has. GTK counts a border in the outer size.
fn reported(window: &WebviewWindow) -> Option<Rect> {
    let (at, size) = (window.outer_position().ok()?, window.inner_size().ok()?);
    Some(Rect::new(at.x, at.y, size.width, size.height))
}

fn settings_aside(app: &AppHandle) {
    if app
        .get_webview_window("main")
        .is_some_and(|main| on_screen(&main))
    {
        crate::settings_window::make_room(app, true);
    }
}

/// Every move, resize and change of scale of the main window comes here, our own among them.
pub fn moved(window: &tauri::Window, event: &tauri::WindowEvent) {
    use tauri::WindowEvent::{Focused, Moved, Resized, ScaleFactorChanged};
    if window.label() != "main"
        || !matches!(
            event,
            Moved(_) | Resized(_) | ScaleFactorChanged { .. } | Focused(true)
        )
    {
        return;
    }
    let app = window.app_handle();
    if !is_on(app) {
        return;
    }
    if matches!(event, Resized(_)) && window.is_minimized().unwrap_or(false) {
        put_away(app);
        crate::sliver::rail_away(app);
        return;
    }
    if matches!(event, Focused(true)) {
        // From the taskbar it comes back without passing `before_show`.
        let back = app.state::<Dock>().inner().lock().up.is_none() && rail_up(app);
        if back {
            before_show(app, false);
        }
        follow(app);
    }
    let dock = app.state::<Dock>();
    dock.moves.fetch_add(1, Ordering::Relaxed);
    wait_for_quiet(app);
}

/// One thread for a whole drag, however many events it sends.
fn wait_for_quiet(app: &AppHandle) {
    if app.state::<Dock>().settling.swap(true, Ordering::AcqRel) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let dock = app.state::<Dock>();
        let mut seen = dock.moves.load(Ordering::Relaxed);
        loop {
            std::thread::sleep(SETTLE);
            let now = dock.moves.load(Ordering::Relaxed);
            if now == seen {
                break;
            }
            seen = now;
        }
        dock.settling.store(false, Ordering::Release);
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || settle(&handle));
    });
}

/// A rail that was dragged, tiled or resized goes back against the nearer edge.
fn settle(app: &AppHandle) {
    let dock = app.state::<Dock>();
    let Some(window) = app
        .get_webview_window("main")
        .filter(|window| on_screen(window))
    else {
        dock.lock().drag = Drag::None;
        return;
    };
    // A drag or a resize held still is not over.
    if matches!(dock.lock().drag, Drag::Held { .. }) || button_down() {
        wait_for_quiet(app);
        return;
    }
    // The compositor anchors a layer surface, and nothing drags one away.
    if layered(app) {
        return;
    }
    let drag = std::mem::take(&mut dock.lock().drag);
    let (Some(reported), Ok(own)) = (reported(&window), window.scale_factor()) else {
        return;
    };
    // Only a drag of the header goes by the pointer. A resize, a tile or a move from elsewhere goes
    // by the window.
    let dropped = drag.landed(reported).and_then(|at| screen_at(app, at));
    {
        let mut state = dock.lock();
        if state.floating {
            return;
        }
        let reported = if wayland() {
            placed_by_compositor(state.at, reported)
        } else {
            state
                .at
                .map_or(reported, |at| on_scale(reported, own, at.scale))
        };
        let origin = dropped.as_ref().map(|m| (m.position().x, m.position().y));
        if !state.astray(reported, origin) {
            return;
        }
    }
    if dropped.is_none() && reserve::pushed_out(app, reported, px(SLACK, own)) {
        eprintln!("The window manager put Orbiter outside the space it kept, so it keeps none now");
    }
    let Some(monitor) = dropped.or_else(|| here(app, &window)) else {
        return;
    };
    if wayland() {
        stand(app, &window, &monitor);
        return;
    }
    let area = reserve::free_area(app, &monitor);
    let flipped = {
        let mut state = dock.lock();
        let there = on_scale(reported, own, monitor.scale_factor());
        let side = nearer_side(area, there, state.side);
        (std::mem::replace(&mut state.side, side) != side).then_some(side)
    };
    stand(app, &window, &monitor);
    settings_aside(app);
    if let Some(side) = flipped {
        let _ = app.emit_to("main", "dock-side", side);
    }
}

/// While the rail is up, keeps it to a work area that changes: a taskbar moved, resized or shown, a
/// new resolution, a screen unplugged. Stops when the window goes away.
fn follow(app: &AppHandle) {
    if app.state::<Dock>().following.swap(true, Ordering::AcqRel) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        while app.state::<Dock>().following.load(Ordering::Acquire) {
            std::thread::sleep(FOLLOW);
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || {
                let dock = handle.state::<Dock>();
                let window = handle
                    .get_webview_window("main")
                    .filter(|window| on_screen(window) && is_on(&handle));
                let Some(window) = window else {
                    // GTK shows a window some time after it is asked to.
                    let coming = dock.lock().up.is_some_and(|up| up.elapsed() < FOLLOW);
                    if !coming || !is_on(&handle) {
                        dock.following.store(false, Ordering::Release);
                        put_away(&handle);
                    }
                    return;
                };
                if dock.settling.load(Ordering::Acquire) || button_down() {
                    return;
                }
                let Some(monitor) = here(&handle, &window) else {
                    return;
                };
                let now = (
                    reserve::free_area(&handle, &monitor),
                    monitor.scale_factor(),
                );
                if docked(&handle).map(|at| (at.area, at.scale)) != Some(now)
                    || reserve::moved(&handle)
                {
                    stand(&handle, &window, &monitor);
                    settings_aside(&handle);
                }
            });
        }
    });
}

#[cfg(windows)]
fn button_down() -> bool {
    #[link(name = "user32")]
    extern "system" {
        fn GetAsyncKeyState(key: i32) -> i16;
    }
    // VK_LBUTTON and VK_RBUTTON are the physical buttons, and a left-handed user drags with the right.
    [1, 2]
        .iter()
        .any(|key| unsafe { GetAsyncKeyState(*key) } < 0)
}

#[cfg(target_os = "macos")]
fn button_down() -> bool {
    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGEventSourceButtonState(state: i32, button: u32) -> bool;
    }
    // The combined session state, and the left button.
    unsafe { CGEventSourceButtonState(0, 0) }
}

#[cfg(target_os = "linux")]
fn button_down() -> bool {
    use gtk::gdk::{prelude::*, Display, ModifierType, Screen};
    // The compositor takes the pointer for a move or a resize, and GTK never hears of the release.
    if wayland() {
        return false;
    }
    let held = || {
        let pointer = Display::default()?.default_seat()?.pointer()?;
        let root = Screen::default()?.root_window()?;
        Some(root.device_position(&pointer).3)
    };
    held().is_some_and(|mask| mask.contains(ModifierType::BUTTON1_MASK))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const SCALES: [f64; 6] = [1., 1.25, 1.5, 1.75, 2., 2.25];

    fn right_of(rect: Rect) -> i32 {
        rect.x + rect.width
    }

    fn inside(area: Rect, rect: Rect) -> bool {
        rect.x >= area.x
            && rect.y >= area.y
            && right_of(rect) <= right_of(area)
            && rect.y + rect.height <= area.y + area.height
    }

    /// A screen at `origin` and what a taskbar on each side leaves of it, bar last.
    fn screens(origin: (i32, i32), size: (i32, i32), bar: i32) -> [(Rect, Rect); 4] {
        let (x, y) = origin;
        let (w, h) = size;
        let rect = |x, y, width, height| Rect {
            x,
            y,
            width,
            height,
        };
        [
            (rect(x, y, w, h - bar), rect(x, y + h - bar, w, bar)),
            (rect(x, y + bar, w, h - bar), rect(x, y, w, bar)),
            (rect(x + bar, y, w - bar, h), rect(x, y, bar, h)),
            (rect(x, y, w - bar, h), rect(x + w - bar, y, bar, h)),
        ]
    }

    #[test]
    fn the_rail_is_flush_full_height_and_clear_of_the_taskbar_on_every_screen() {
        // The second and third stand left of and above the primary, where coordinates are negative.
        let layouts = [
            ((0, 0), (1920, 1080)),
            ((-2560, 0), (2560, 1440)),
            ((320, -768), (1366, 768)),
            ((1920, 200), (3840, 2160)),
        ];
        for scale in SCALES {
            for (origin, size) in layouts {
                for (area, bar) in screens(origin, size, px(48., scale)) {
                    for side in [Side::Left, Side::Right] {
                        let rail = rail(area, scale, side);
                        let at = format!("{side:?} {area:?} at {scale}");
                        assert!(inside(area, rail), "{at}: {rail:?}");
                        assert!(!rail.overlaps(&bar), "{at}: over the taskbar");
                        assert_eq!((rail.y, rail.height), (area.y, area.height), "{at}");
                        assert_eq!(rail.width, px(400., scale), "{at}");
                        match side {
                            Side::Left => assert_eq!(rail.x, area.x, "{at}"),
                            Side::Right => assert_eq!(right_of(rail), right_of(area), "{at}"),
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_screen_narrower_than_the_rail_never_gets_less_than_the_window_minimum() {
        let area = Rect::new(100, 0, 360, 700);
        assert_eq!(rail(area, 1., Side::Right), area);
        let slim = Rect::new(100, 0, 240, 120);
        assert_eq!(
            rail(slim, 1., Side::Right),
            Rect::new(100, 0, 300, 180),
            "pinned to the left, where its own controls stay in reach"
        );
    }

    #[test]
    fn points_and_pixels_name_the_same_place() {
        // A 2x screen beside a 1x one, as macOS reports it: each in its own scale.
        let area = Rect::new(2880, 50, 3840, 2110);
        let docked = Docked {
            rect: rail(area, 2., Side::Right),
            area,
            scale: 2.,
            origin: (2880, 0),
        };
        assert_eq!(docked.rect, Rect::new(5920, 50, 800, 2110));
        assert_eq!(points(docked), ((2960., 25.), (400., 1055.)));
    }

    #[test]
    fn a_dragged_rail_takes_the_nearer_edge_and_a_resized_one_keeps_its_own() {
        let area = Rect::new(0, 0, 1920, 1040);
        let at = |x, width| Rect::new(x, 0, width, 1040);
        for now in [Side::Left, Side::Right] {
            assert_eq!(nearer_side(area, at(300, 400), now), Side::Left);
            assert_eq!(nearer_side(area, at(1200, 400), now), Side::Right);
            // Hanging off either side.
            assert_eq!(nearer_side(area, at(-200, 400), now), Side::Left);
            assert_eq!(nearer_side(area, at(1700, 400), now), Side::Right);
            // In the middle, and maximised: no edge is nearer.
            assert_eq!(nearer_side(area, at(760, 400), now), now);
            assert_eq!(nearer_side(area, at(0, 1920), now), now);
        }
        // Pulled out past the middle by its inner edge.
        assert_eq!(nearer_side(area, at(520, 1400), Side::Right), Side::Right);
        assert_eq!(nearer_side(area, at(0, 1400), Side::Left), Side::Left);
        // Tiled by Windows onto the other half.
        assert_eq!(nearer_side(area, at(0, 960), Side::Right), Side::Left);
        // On a screen whose coordinates are negative.
        let left = Rect::new(-1920, 0, 1920, 1040);
        assert_eq!(nearer_side(left, at(-500, 400), Side::Left), Side::Right);
    }

    /// A rail docked right on a 1920x1080 screen, with another screen of the same size to its right.
    fn docked_right() -> State {
        let area = Rect::new(0, 0, 1920, 1040);
        State {
            at: Some(Docked {
                rect: rail(area, 1., Side::Right),
                area,
                scale: 1.,
                origin: (0, 0),
            }),
            ..State::default()
        }
    }

    #[test]
    fn a_quick_drag_to_another_screen_lands_where_the_pointer_let_go() {
        let mut state = docked_right();
        let from = state.at.unwrap().rect;
        let next = Rect::new(1920, 0, 1920, 1040);
        state.drag = Drag::Held { from };
        // Taken near the right end of the header, carried 40 pixels and let go without a pause. Most
        // of the rail is still on the first screen, which is the one the window itself would name.
        let reported = Rect {
            x: from.x + 40,
            ..from
        };
        assert_eq!(state.drag.landed(reported), None, "still held");
        state.drag.release(Some((1935., 20.)));
        let dropped = std::mem::take(&mut state.drag).landed(reported);
        assert_eq!(dropped, Some((1935., 20.)));
        assert!(state.astray(reported, Some((next.x, next.y))));
        assert_eq!(nearer_side(next, reported, state.side), Side::Left);

        // Hardly moved, but let go on the other screen: that is still where it was meant to go.
        let mut state = docked_right();
        let hardly = Rect {
            x: from.x + 1,
            ..from
        };
        assert!(state.astray(hardly, Some((next.x, next.y))));
        assert!(!docked_right().astray(hardly, Some((0, 0))));
    }

    #[test]
    fn a_click_an_escape_and_a_resize_do_not_go_by_the_pointer() {
        let from = docked_right().at.unwrap().rect;
        // Let go over the other screen, with the window back where it was taken.
        let mut drag = Drag::Held { from };
        drag.release(Some((1935., 20.)));
        assert_eq!(drag.landed(from), None);
        // A release nobody was waiting for, as after a resize or a move of our own.
        let mut drag = Drag::None;
        drag.release(Some((1935., 20.)));
        assert_eq!(drag, Drag::None);
        let wider = Rect {
            x: from.x - 200,
            width: from.width + 200,
            ..from
        };
        assert_eq!(drag.landed(wider), None);
        let mut state = docked_right();
        assert!(state.astray(wider, None), "put back once");
        assert!(!state.astray(wider, None), "and not argued with");
        // Dropped there by hand, it is a new request.
        assert!(state.astray(wider, Some((0, 0))));
        assert!(!state.astray(wider, None));
        assert!(!state.astray(from, None));
        assert!(
            state.astray(wider, None),
            "asked again once it had gone home"
        );
    }

    #[test]
    fn a_window_on_a_screen_of_another_scale_is_measured_in_that_screens_pixels() {
        // Dropped from a 2x screen of 1440 points onto a 1x one right of it, and still reported at 2x.
        let reported = Rect::new(2160, 0, 800, 1800);
        let there = rescaled(reported, 2., 1.);
        assert_eq!(there, Rect::new(1080, 0, 400, 900));
        let area = Rect::new(1440, 0, 1920, 1080);
        assert_eq!(nearer_side(area, there, Side::Right), Side::Left);
        // Near the far edge of a 2x screen left of a 1x one, whichever way it is said.
        let far = Rect::new(1000, 0, 400, 900);
        let area = Rect::new(0, 0, 2880, 1800);
        assert_eq!(
            nearer_side(area, rescaled(far, 1., 2.), Side::Left),
            Side::Right
        );
        assert_eq!(rescaled(far, 1.5, 1.5), far);
    }

    #[test]
    fn a_rail_resized_by_a_wayland_compositor_goes_back_to_its_size_and_keeps_its_place() {
        let mut state = docked_right();
        state.at.as_mut().unwrap().rect.height = 960;
        let asked = state.at.unwrap().rect;
        // Wayland says every window is at the origin.
        let seen = |width, height| placed_by_compositor(state.at, Rect::new(0, 0, width, height));
        let (home, wide, short, tiled) = (
            seen(400, 960),
            seen(700, 960),
            seen(400, 500),
            seen(960, 1040),
        );
        assert_eq!((home, wide.x, wide.y), (asked, asked.x, asked.y));
        assert!(!state.astray(home, None), "the place alone is never wrong");
        assert!(state.astray(wide, None));
        assert!(!state.astray(home, None), "the size was taken");
        assert!(state.astray(short, None));
        // A tiling compositor that insists is asked once.
        assert!(state.astray(tiled, None));
        assert!(!state.astray(tiled, None));
        assert!(!state.astray(tiled, None));
    }

    #[test]
    fn a_report_a_few_pixels_out_is_not_a_move() {
        let asked = Rect::new(1520, 0, 400, 1040);
        assert!(near(asked, asked, 1.));
        let slack = SLACK as i32;
        assert!(near(
            asked,
            Rect {
                x: 1520 - slack,
                ..asked
            },
            1.
        ));
        assert!(!near(
            asked,
            Rect {
                x: 1520 - slack - 1,
                ..asked
            },
            1.
        ));
        assert!(!near(
            asked,
            Rect {
                height: 540,
                ..asked
            },
            1.
        ));
        assert!(near(
            asked,
            Rect {
                x: 1520 - 2 * slack,
                ..asked
            },
            2.
        ));
    }

    #[test]
    fn the_saved_side_is_read_and_the_floating_robot_stays_off_unless_it_was_chosen() {
        assert_eq!(choice(&json!({})), (Side::Right, false));
        assert_eq!(choice(&json!({ "dockSide": "left" })), (Side::Left, false));
        assert_eq!(
            choice(&json!({ "dockSide": "right" })),
            (Side::Right, false)
        );
        for broken in [json!("top"), json!(1), json!(null), json!({})] {
            assert_eq!(choice(&json!({ "dockSide": broken })).0, Side::Right);
        }
        // Saved by a build from before #366, which had the robot on and nothing about floating.
        assert_eq!(choice(&json!({ "robot": true })), (Side::Right, false));
        assert_eq!(
            choice(&json!({ "dockSide": "left", "floatingRobot": true })),
            (Side::Left, true)
        );
        assert!(!choice(&json!({ "floatingRobot": "true" })).1);
    }

    #[test]
    fn the_webview_and_rust_spell_the_sides_the_same() {
        assert_eq!(json!([Side::Left, Side::Right]), json!(["left", "right"]));
    }
}
