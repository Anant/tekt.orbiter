//! The collapsed rail: a small opaque handle flush with the edge the rail docks to (#368).
//!
//! It is a window of its own because the rail's cannot shrink below `minWidth`, and it is exactly as
//! large as what is drawn, so nothing beside it is ever in the way of a click. It never takes the
//! keyboard and holds no screen space. Whether it is `up` is what the person last did with it. Whether
//! it shows also depends on the rail, on what is in front, and on the setting.

use crate::dock::{self, Side};
use crate::front::Front;
use crate::settings_window::{self, Rect};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex, MutexGuard,
};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

/// Logical pixels. Windows gets the wider one: a frame thinner than that is not reliably kept.
const REST: f64 = if cfg!(windows) { 8. } else { 4. };
const HOVER: f64 = 24.;
const HEIGHT: f64 = 48.;
/// How far a press travels before it is a drag and not a click.
const TRAVEL: f64 = 4.;
/// How often what is in front is looked at. No desktop reports it to an app that is not in front.
const TICK: Duration = Duration::from_millis(400);
/// Ticks between looks at the work area.
const FOLLOW: u32 = 5;
/// How long a browser's word that it has a handle holds. It says so again every 20 s while it does
/// (browser-extension/sliver.js), so one that crashed or lost its extension is not believed for long.
const LEASE: Duration = Duration::from_secs(45);
const HANDLES: usize = 64;

/// Which browser tabs have an Orbiter Link handle in sight, by the browser's name and the tab.
#[derive(Default)]
struct Handles(HashMap<(String, i64), Instant>);

impl Handles {
    fn say(&mut self, browser: &str, tab: i64, up: bool, now: Instant) {
        self.0.retain(|_, until| *until > now);
        let key = (browser.to_string(), tab);
        if !up {
            self.0.remove(&key);
        } else if self.0.len() < HANDLES || self.0.contains_key(&key) {
            self.0.insert(key, now + LEASE);
        }
    }

    /// `chrome.exe` is Chrome and Chromium both, and a browser that did not say its name could be any.
    fn in_browser(&self, name: &str, now: Instant) -> bool {
        let plain = |name: &str| matches!(name, "Chrome" | "Chromium");
        self.0.iter().any(|((browser, _), until)| {
            *until > now
                && (browser == name || browser.is_empty() || (plain(browser) && plain(name)))
        })
    }

    fn any(&self, now: Instant) -> bool {
        self.0.values().any(|until| *until > now)
    }

    /// Whether the desktop's handle stands down for what is in front. Where the desktop does not say
    /// what that is, a browser handle in sight anywhere is enough: one handle too few, never two.
    fn cover(&self, front: Option<&Front>, now: Instant) -> bool {
        match front {
            Some(front) => {
                front.fullscreen
                    || front
                        .browser
                        .is_some_and(|browser| self.in_browser(browser, now))
            }
            None => self.any(now),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    up: bool,
    /// How far down each screen's work area it stands, from 0 to 1, so a change of resolution keeps it.
    screens: HashMap<String, f64>,
}

#[derive(Default)]
struct State {
    file: PathBuf,
    /// The setting. "Always hide" turns it off, Settings turns it on.
    on: bool,
    saved: Saved,
    hover: bool,
    held: bool,
    covered: bool,
    shown: Option<Rect>,
    handles: Handles,
}

impl State {
    fn showing(&self, rail_up: bool, floating: bool) -> bool {
        self.on && self.saved.up && !rail_up && !floating && (self.held || !self.covered)
    }

    fn save(&self) {
        let written = serde_json::to_vec(&self.saved)
            .map_err(|e| e.to_string())
            .and_then(|bytes| std::fs::write(&self.file, bytes).map_err(|e| e.to_string()));
        if let Err(error) = written {
            eprintln!("Could not save where the edge handle is: {error}");
        }
    }
}

#[derive(Default)]
pub struct Sliver {
    state: Mutex<State>,
    watching: AtomicBool,
}

impl Sliver {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn place(area: Rect, scale: f64, side: Side, down: f64, hover: bool) -> Rect {
    let width = dock::px(if hover { HOVER } else { REST }, scale);
    let height = dock::px(HEIGHT, scale).min(area.height);
    let free = f64::from(area.height - height);
    Rect {
        x: match side {
            Side::Left => area.x,
            Side::Right => area.x + area.width - width,
        },
        y: area.y + (free * down.clamp(0., 1.)).round() as i32,
        width,
        height,
    }
}

/// The share of the way down that puts the top at `y`.
fn share(area: Rect, scale: f64, y: i32) -> f64 {
    let free = area.height - dock::px(HEIGHT, scale).min(area.height);
    if free <= 0 {
        return 0.5;
    }
    (f64::from(y - area.y) / f64::from(free)).clamp(0., 1.)
}

/// Built here and not at launch by Tauri, because a desktop without edges has no use for it.
pub fn setup(app: &AppHandle, settings: &serde_json::Value, file: PathBuf) {
    if !dock::has_edges(app) {
        return;
    }
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == "sliver");
    let built = config
        .ok_or_else(|| "tauri.conf.json has no sliver window".to_string())
        .and_then(|config| {
            tauri::WebviewWindowBuilder::from_config(app, config)
                .and_then(|builder| builder.build())
                .map_err(|e| e.to_string())
        })
        .and_then(|window| native::prepare(&window));
    if let Err(error) = built {
        eprintln!("No edge handle: {error}");
        return;
    }
    let saved = std::fs::read(&file)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    {
        let sliver = app.state::<Sliver>();
        let mut state = sliver.lock();
        state.on = settings.get("edgeSliver") != Some(&serde_json::Value::Bool(false));
        state.saved = saved;
        state.file = file;
    }
    #[cfg(not(target_os = "linux"))]
    app.on_menu_event(|app, event| pick(app, event.id.as_ref()));
    watch(app);
}

/// The rail was collapsed: from now on the handle stands in for it.
pub fn collapse(app: &AppHandle) {
    set_up(app, true);
}

/// Hidden until the next time the rail is collapsed.
pub fn put_away(app: &AppHandle) {
    set_up(app, false);
}

fn set_up(app: &AppHandle, up: bool) {
    {
        let sliver = app.state::<Sliver>();
        let mut state = sliver.lock();
        if state.saved.up != up {
            state.saved.up = up;
            if !state.file.as_os_str().is_empty() {
                state.save();
            }
        }
    }
    rail_away(app);
}

/// The rail has just gone, which the window itself may not say yet.
pub fn rail_away(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        sync(&handle, false);
        watch(&handle);
    });
}

/// The rail is about to show.
pub fn rail_back(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || sync(&handle, true));
}

/// The rail changed side, by its own control or this one's menu.
pub fn follow_side(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || sync(&handle, dock::rail_up(&handle)));
}

/// A browser says whether one of its tabs has a handle in sight.
pub fn browser_handle(app: &AppHandle, browser: &str, tab: i64, up: bool) {
    app.state::<Sliver>()
        .lock()
        .handles
        .say(browser, tab, up, Instant::now());
}

/// The webview owns the setting and says so here whenever it changes.
#[tauri::command]
pub fn set_sliver(app: AppHandle, on: bool) {
    app.state::<Sliver>().lock().on = on;
    sync(&app, dock::rail_up(&app));
    watch(&app);
}

#[derive(Clone, Serialize)]
pub struct Look {
    side: Side,
    /// Whether a press is followed from here. A Wayland client is not told where the pointer is.
    tracked: bool,
}

fn look(app: &AppHandle) -> Look {
    Look {
        side: dock::side(app),
        tracked: !dock::wayland(),
    }
}

#[tauri::command]
pub fn sliver_look(app: AppHandle) -> Look {
    look(&app)
}

#[tauri::command]
pub fn sliver_hover(app: AppHandle, on: bool) {
    app.state::<Sliver>().lock().hover = on;
    sync(&app, dock::rail_up(&app));
}

#[tauri::command]
pub fn sliver_open(app: AppHandle) {
    crate::show_window(&app);
}

const SIDE: &str = "sliver:side";
const HIDE: &str = "sliver:hide";
const OFF: &str = "sliver:off";

fn pick(app: &AppHandle, id: &str) {
    match id {
        SIDE => dock::flip(app),
        HIDE => put_away(app),
        OFF => {
            app.state::<Sliver>().lock().on = false;
            sync(app, false);
            let _ = app.emit_to("main", "sliver-off", ());
        }
        _ => {}
    }
}

#[tauri::command]
pub fn sliver_menu(app: AppHandle, window: WebviewWindow) -> Result<(), String> {
    let flip = match dock::side(&app) {
        Side::Left => "Move to the right edge",
        Side::Right => "Move to the left edge",
    };
    let items = [(SIDE, flip), (HIDE, "Hide for now"), (OFF, "Always hide")];
    native::menu(&app, &window, items)
}

#[cfg(not(target_os = "linux"))]
pub fn tauri_menu(
    app: &AppHandle,
    window: &WebviewWindow,
    items: [(&'static str, &str); 3],
) -> Result<(), String> {
    use tauri::menu::{Menu, MenuItem};
    let show = || {
        let menu = Menu::new(app)?;
        for (id, label) in items {
            menu.append(&MenuItem::with_id(app, id, label, true, None::<&str>)?)?;
        }
        window.popup_menu(&menu)
    };
    show().map_err(|e| e.to_string())
}

/// The handle was pressed. It moves up and down with the pointer and never sideways, and a press that
/// went nowhere opens the rail.
#[tauri::command]
pub fn sliver_press(app: AppHandle) {
    let Some(from) = begin(&app) else {
        return;
    };
    std::thread::spawn(move || {
        let mut start = None;
        let mut dragged = false;
        loop {
            let Some((down, at)) = dock::hold(&app) else {
                break;
            };
            let y = at.map(|(_, y)| y);
            let start = *start.get_or_insert(y);
            if let (Some(y), Some(start)) = (y, start) {
                dragged |= (y - start).abs() * dock::per_unit(1.) >= TRAVEL;
                if dragged {
                    let handle = app.clone();
                    let _ = app.run_on_main_thread(move || drag(&handle, from, y - start));
                }
            }
            if !down {
                break;
            }
            std::thread::sleep(dock::HOLD);
        }
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            end(&handle, dragged);
            if !dragged {
                crate::show_window(&handle);
            }
        });
    });
}

/// The same, said by the page where the pointer is not known here: how far the handle still is from
/// under it, in points.
#[tauri::command]
pub fn sliver_nudge(app: AppHandle, by: f64) {
    let shown = app.state::<Sliver>().lock().shown;
    if let Some(shown) = shown {
        app.state::<Sliver>().lock().held = true;
        drag(&app, shown.y, by);
    }
}

#[tauri::command]
pub fn sliver_drop(app: AppHandle) {
    end(&app, true);
}

fn begin(app: &AppHandle) -> Option<i32> {
    let sliver = app.state::<Sliver>();
    let mut state = sliver.lock();
    let shown = state.shown.filter(|_| !state.held)?;
    state.held = true;
    Some(shown.y)
}

fn drag(app: &AppHandle, from: i32, by: f64) {
    let Some((key, area, scale)) = screen(app) else {
        return;
    };
    let y = from + (by * dock::per_unit(scale)).round() as i32;
    app.state::<Sliver>()
        .lock()
        .saved
        .screens
        .insert(key, share(area, scale, y));
    sync(app, false);
}

fn end(app: &AppHandle, moved: bool) {
    {
        let sliver = app.state::<Sliver>();
        let mut state = sliver.lock();
        state.held = false;
        if moved {
            state.save();
        }
    }
    // The pointer may have left while the handle was held.
    if moved {
        sync(app, dock::rail_up(app));
    }
}

/// The screen the rail collapsed on.
fn screen(app: &AppHandle) -> Option<(String, Rect, f64)> {
    let monitor = dock::stands_on(app)?;
    Some((
        settings_window::screen(&monitor),
        crate::reserve::free_area(app, &monitor),
        monitor.scale_factor(),
    ))
}

/// Puts the handle where it belongs, or away. On the main thread, like everything that asks a window.
fn sync(app: &AppHandle, rail_up: bool) {
    let Some(window) = app.get_webview_window("sliver") else {
        return;
    };
    let side = dock::side(app);
    let wanted = {
        let sliver = app.state::<Sliver>();
        let state = sliver.lock();
        state
            .showing(rail_up, !dock::is_on(app))
            .then(|| (state.hover || state.held, state.saved.screens.clone()))
    };
    let stand = wanted.and_then(|(hover, screens)| {
        let (key, area, scale) = screen(app)?;
        let down = screens.get(&key).copied().unwrap_or(0.5);
        let rect = place(area, scale, side, down, hover);
        // The handle is always on top, and Settings must never have an Orbiter window over it.
        let reach = place_of_hover(rect, area, scale, side);
        (!settings_window::under(app, reach, scale)).then_some((rect, scale, area))
    });
    let shown = stand.map(|(rect, ..)| rect);
    let before = std::mem::replace(&mut app.state::<Sliver>().lock().shown, shown);
    let said = match stand {
        Some((rect, scale, area)) => native::show(&window, side, rect, scale, area),
        None if before.is_some() => {
            app.state::<Sliver>().lock().hover = false;
            native::hide(&window)
        }
        None => Ok(()),
    };
    if let Err(error) = said {
        eprintln!("Could not place the edge handle: {error}");
    }
    let _ = app.emit_to("sliver", "sliver-look", look(app));
}

fn place_of_hover(rect: Rect, area: Rect, scale: f64, side: Side) -> Rect {
    Rect {
        y: rect.y,
        height: rect.height,
        ..place(area, scale, side, 0., true)
    }
}

/// While the handle is wanted, watches for a browser with its own, for full screen, and for a work area
/// that changes. Ends when the rail is back or the handle is not wanted.
fn watch(app: &AppHandle) {
    let sliver = app.state::<Sliver>();
    {
        let state = sliver.lock();
        if !state.on || !state.saved.up || app.get_webview_window("sliver").is_none() {
            return;
        }
    }
    if sliver.watching.swap(true, Ordering::AcqRel) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let mut ticks = 0u32;
        while app.state::<Sliver>().watching.load(Ordering::Acquire) {
            std::thread::sleep(TICK);
            ticks = ticks.wrapping_add(1);
            let front = crate::front::now();
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || {
                let sliver = handle.state::<Sliver>();
                let changed = {
                    let mut state = sliver.lock();
                    if !state.on || !state.saved.up || dock::rail_up(&handle) {
                        sliver.watching.store(false, Ordering::Release);
                        return;
                    }
                    let covered = state.handles.cover(front.as_ref(), Instant::now());
                    let strayed = state.hover && !state.held && left(state.shown, &handle);
                    if strayed {
                        state.hover = false;
                    }
                    std::mem::replace(&mut state.covered, covered) != covered || strayed
                };
                if changed || ticks % FOLLOW == 0 {
                    sync(&handle, false);
                }
            });
        }
    });
}

/// Whether the pointer is off the handle. A page under a window that shrank may not be told it left.
fn left(shown: Option<Rect>, app: &AppHandle) -> bool {
    let (Some(rect), Some((x, y))) = (shown, dock::pointer()) else {
        return false;
    };
    let scale = dock::stands_on(app).map_or(1., |monitor| monitor.scale_factor());
    let at = Rect::new(
        (x * dock::per_unit(scale)) as i32,
        (y * dock::per_unit(scale)) as i32,
        1,
        1,
    );
    !at.overlaps(&rect)
}

/// Win32 straight, past tao: its `show` is `SW_SHOW`, which takes the keyboard, and its next change to
/// a window it did not show itself hides that window.
#[cfg(windows)]
mod native {
    pub use super::tauri_menu as menu;
    use super::{Rect, Side, WebviewWindow};
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, ShowWindow, HWND_TOPMOST, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE,
    };

    pub fn prepare(window: &WebviewWindow) -> Result<(), String> {
        let hwnd = window.hwnd().map_err(|e| e.to_string())?;
        let square = DWMWCP_DONOTROUND;
        // Windows 10 has no such attribute and no round corners.
        let _ = unsafe {
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                std::ptr::from_ref(&square).cast(),
                std::mem::size_of_val(&square) as u32,
            )
        };
        Ok(())
    }

    /// Said again at every look, which also puts it back above a taskbar or another window on top.
    pub fn show(
        window: &WebviewWindow,
        _: Side,
        rect: Rect,
        _: f64,
        _: Rect,
    ) -> Result<(), String> {
        let hwnd = window.hwnd().map_err(|e| e.to_string())?;
        unsafe {
            SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                rect.x,
                rect.y,
                rect.width,
                rect.height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )
        }
        .map_err(|e| e.to_string())
    }

    pub fn hide(window: &WebviewWindow) -> Result<(), String> {
        let hwnd = window.hwnd().map_err(|e| e.to_string())?;
        // The return is whether it was visible before.
        let _ = unsafe { ShowWindow(hwnd, SW_HIDE) };
        Ok(())
    }
}

#[cfg(target_os = "linux")]
mod native {
    use super::{AppHandle, Rect, Side, WebviewWindow};
    use gtk::{
        gdk::{Gravity, Rectangle, WindowTypeHint},
        prelude::*,
    };

    /// A dock is the one kind of window every X11 window manager leaves where it is put, above the
    /// rest and off the taskbar.
    pub fn prepare(window: &WebviewWindow) -> Result<(), String> {
        let window = window.gtk_window().map_err(|e| e.to_string())?;
        window.set_type_hint(WindowTypeHint::Dock);
        window.set_accept_focus(false);
        window.set_focus_on_map(false);
        crate::layer::adopt(&window, false);
        Ok(())
    }

    /// GTK takes the pointer for a menu only on behalf of a press, and the one this came from was the
    /// webview's, some messages ago.
    fn press(surface: &gtk::gdk::Window) -> gtk::gdk::Event {
        use gtk::glib::translate::ToGlibPtrMut;
        let mut event = gtk::gdk::Event::new(gtk::gdk::EventType::ButtonPress);
        let seat = surface.display().default_seat();
        event.set_device(seat.and_then(|seat| seat.pointer()).as_ref());
        let raw: *mut gtk::gdk::ffi::GdkEvent = event.to_glib_none_mut().0;
        // With no time on it, letting go of the button closes the menu.
        unsafe { (*raw).button.time = (gtk::glib::monotonic_time() / 1000) as u32 };
        event
    }

    /// Not Tauri's own popup. That one waits in a loop for the menu to say it closed, which on Wayland it
    /// does not when a click elsewhere closed it, and the handle is never answered again.
    pub fn menu(
        app: &AppHandle,
        window: &WebviewWindow,
        items: [(&'static str, &str); 3],
    ) -> Result<(), String> {
        let window = window.gtk_window().map_err(|e| e.to_string())?;
        let surface = window.window().ok_or("The edge handle is not on screen")?;
        let menu = gtk::Menu::new();
        // The window keeps it for as long as it is open.
        menu.set_attach_widget(Some(&window));
        for (id, label) in items {
            let item = gtk::MenuItem::with_label(label);
            let app = app.clone();
            item.connect_activate(move |_| super::pick(&app, id));
            menu.append(&item);
        }
        menu.show_all();
        let middle = Rectangle::new(0, surface.height() / 2, surface.width(), 1);
        menu.popup_at_rect(
            &surface,
            &middle,
            Gravity::SouthWest,
            Gravity::NorthWest,
            Some(&press(&surface)),
        );
        // Closed by the compositor, which GTK does not take for closing the menu. Until told, it goes on
        // holding the pointer.
        if let Some(popup) = menu.toplevel() {
            popup.connect_unmap_event(move |_, _| {
                menu.popdown();
                gtk::glib::Propagation::Proceed
            });
        }
        Ok(())
    }

    pub fn show(
        window: &WebviewWindow,
        side: Side,
        rect: Rect,
        scale: f64,
        area: Rect,
    ) -> Result<(), String> {
        let window = window.gtk_window().map_err(|e| e.to_string())?;
        let point = |value: i32| (f64::from(value) / scale).round() as i32;
        let (width, height) = (point(rect.width), point(rect.height));
        // A window that is not resizable has the size it requests. It is not resizable because GTK
        // would make all of something this thin a resize border.
        window.set_size_request(width, height);
        if crate::layer::available() {
            crate::layer::sliver(&window, side, point(rect.y - area.y));
        } else {
            let (x, y) = (point(rect.x), point(rect.y));
            window.move_(x, y);
            // In one step, or a handle on the right grows over the edge before it moves back.
            if let Some(surface) = window.window() {
                surface.move_resize(x, y, width, height);
            }
        }
        if !window.is_visible() {
            window.show_all();
        }
        Ok(())
    }

    pub fn hide(window: &WebviewWindow) -> Result<(), String> {
        window.gtk_window().map_err(|e| e.to_string())?.hide();
        Ok(())
    }
}

#[cfg(target_os = "macos")]
mod native {
    pub use super::tauri_menu as menu;
    use super::{Rect, Side, WebviewWindow};

    pub fn prepare(_: &WebviewWindow) -> Result<(), String> {
        Ok(())
    }

    /// In points, as in `dock::place`. A window that cannot become key is shown without taking it.
    pub fn show(
        window: &WebviewWindow,
        _: Side,
        rect: Rect,
        scale: f64,
        _: Rect,
    ) -> Result<(), String> {
        let point = |value: i32| f64::from(value) / scale;
        let put = || -> tauri::Result<()> {
            window.set_size(tauri::LogicalSize::new(
                point(rect.width),
                point(rect.height),
            ))?;
            window.set_position(tauri::LogicalPosition::new(point(rect.x), point(rect.y)))?;
            if !window.is_visible()? {
                window.show()?;
            }
            Ok(())
        };
        put().map_err(|e| e.to_string())
    }

    pub fn hide(window: &WebviewWindow) -> Result<(), String> {
        window.hide().map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Rect = Rect {
        x: 1920,
        y: 40,
        width: 2560,
        height: 1400,
    };

    #[test]
    fn it_is_flush_no_larger_than_it_looks_and_opens_inward() {
        for scale in [1., 1.25, 1.5, 2.] {
            for down in [0., 0.3, 1.] {
                let rest = |side| place(AREA, scale, side, down, false);
                let hover = |side| place(AREA, scale, side, down, true);
                assert_eq!(rest(Side::Left).x, AREA.x);
                assert_eq!(hover(Side::Left).x, AREA.x);
                for rect in [rest(Side::Right), hover(Side::Right)] {
                    assert_eq!(rect.x + rect.width, AREA.x + AREA.width);
                }
                for side in [Side::Left, Side::Right] {
                    let (rest, hover) = (rest(side), hover(side));
                    let width = f64::from(rest.width) / scale;
                    assert!((3.5..=8.5).contains(&width), "{width}");
                    assert_eq!(rest.height, dock::px(48., scale));
                    assert_eq!(hover.width, dock::px(24., scale));
                    assert_eq!((hover.y, hover.height), (rest.y, rest.height));
                    assert!(rest.y >= AREA.y);
                    assert!(rest.y + rest.height <= AREA.y + AREA.height);
                }
            }
        }
    }

    #[test]
    fn a_drag_goes_up_and_down_and_stops_at_the_ends() {
        let at = |y| place(AREA, 1., Side::Right, share(AREA, 1., y), true);
        for y in [40, 41, 700, 1391, 1392] {
            assert_eq!(at(y).y, y);
            assert_eq!(at(y).x, at(700).x);
        }
        assert_eq!(at(-500).y, 40);
        assert_eq!(at(9000).y, 1392);
        // The same place on a screen whose resolution changed, and on one too short for it.
        let half = Rect {
            height: 700,
            ..AREA
        };
        assert_eq!(place(half, 1., Side::Left, 1., false).y, 40 + 700 - 48);
        let short = Rect { height: 30, ..AREA };
        assert_eq!(place(short, 1., Side::Left, 0.9, false).height, 30);
        assert_eq!(share(short, 1., 50), 0.5);
    }

    #[test]
    fn it_shows_only_for_a_collapsed_rail_and_only_where_wanted() {
        let state = |on, up| State {
            on,
            saved: Saved {
                up,
                ..Saved::default()
            },
            ..State::default()
        };
        assert!(state(true, true).showing(false, false));
        assert!(!state(true, true).showing(true, false), "the rail is open");
        assert!(!state(true, true).showing(false, true), "floating robot");
        assert!(!state(true, false).showing(false, false), "hidden for now");
        assert!(!state(false, true).showing(false, false), "always hidden");
        let mut covered = state(true, true);
        covered.covered = true;
        assert!(!covered.showing(false, false));
        covered.held = true;
        assert!(covered.showing(false, false), "not from under a drag");
    }

    fn front(browser: Option<&'static str>) -> Option<Front> {
        Some(Front {
            browser,
            fullscreen: false,
        })
    }

    #[test]
    fn the_two_handles_never_show_at_once() {
        let now = Instant::now();
        let mut handles = Handles::default();
        let cover = |handles: &Handles, app, at| handles.cover(front(app).as_ref(), at);
        assert!(!cover(&handles, Some("Chrome"), now), "no handle there");

        handles.say("Chrome", 7, true, now);
        assert!(cover(&handles, Some("Chrome"), now));
        assert!(cover(&handles, Some("Chromium"), now), "chrome.exe is both");
        assert!(
            !cover(&handles, Some("Firefox"), now),
            "another browser in front"
        );
        assert!(!cover(&handles, None, now), "no browser in front");
        assert!(handles.cover(None, now), "nobody says what is in front");

        // Two windows of one browser: one tab going away leaves the other's word standing.
        handles.say("Chrome", 8, true, now);
        handles.say("Chrome", 7, false, now);
        assert!(cover(&handles, Some("Chrome"), now));
        handles.say("Chrome", 8, false, now);
        assert!(!cover(&handles, Some("Chrome"), now));
        assert!(!handles.cover(None, now));

        handles.say("", 1, true, now);
        assert!(cover(&handles, Some("Edge"), now), "a browser with no name");
    }

    #[test]
    fn a_browser_that_stops_saying_so_is_not_believed_for_ever() {
        let now = Instant::now();
        let mut handles = Handles::default();
        handles.say("Edge", 1, true, now);
        let edge = front(Some("Edge"));
        assert!(handles.cover(edge.as_ref(), now + Duration::from_secs(40)));
        assert!(!handles.cover(edge.as_ref(), now + LEASE));
        for tab in 0..1000 {
            handles.say("Edge", tab, true, now);
        }
        assert_eq!(handles.0.len(), HANDLES);
        handles.say("Edge", 5000, true, now + LEASE);
        assert_eq!(handles.0.len(), 1, "the old ones made room");
    }

    #[test]
    fn full_screen_puts_it_away_whatever_is_in_front() {
        let full = Front {
            browser: None,
            fullscreen: true,
        };
        assert!(Handles::default().cover(Some(&full), Instant::now()));
    }

    #[test]
    fn a_saved_file_from_any_version_is_read() {
        let read = |text| serde_json::from_str::<Saved>(text).unwrap();
        assert_eq!(read("{}"), Saved::default());
        let kept = read(r#"{"up":true,"screens":{"a":0.25},"later":1}"#);
        assert!(kept.up);
        assert_eq!(kept.screens["a"], 0.25);
    }
}
