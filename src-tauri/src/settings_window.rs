//! Settings is a preloaded window. Keep per-monitor dimensions hot too.
use std::{collections::HashMap, path::PathBuf, sync::Mutex};
use tauri::{AppHandle, Emitter, Manager};

type Sizes = HashMap<String, (f64, f64)>;
struct Frames {
    file: PathBuf,
    sizes: Mutex<Sizes>,
}

pub fn screen(m: &tauri::Monitor) -> String {
    format!(
        "{:?}@{},{}:{}",
        m.name(),
        m.position().x,
        m.position().y,
        m.scale_factor()
    )
}

impl Frames {
    fn size(&self, key: &str, width: f64, height: f64) -> (f64, f64) {
        let sizes = self.sizes.lock().unwrap_or_else(|e| e.into_inner());
        let (w, h) = sizes.get(key).copied().unwrap_or((780., 560.));
        (
            w.max(300.).min(width - 48.).max(1.),
            h.max(180.).min(height - 80.).max(1.),
        )
    }
}

pub fn setup(app: &AppHandle, file: PathBuf) {
    let sizes = std::fs::read(&file)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    app.manage(Frames {
        file,
        sizes: Mutex::new(sizes),
    });
    // GTK dispatches keyboard events before the webview. Avoid queueing this
    // shortcut behind software WebGL on machines without GPU acceleration.
    #[cfg(target_os = "linux")]
    if let Some(window) = app
        .get_webview_window("main")
        .and_then(|w| w.gtk_window().ok())
    {
        use gtk::{gdk, glib::Propagation, prelude::*};
        let handle = app.clone();
        window.connect_key_press_event(move |_, event| {
            let modifiers = event.state() & gtk::accelerator_get_default_mod_mask();
            if event.keyval() == gdk::keys::constants::comma
                && modifiers == gdk::ModifierType::CONTROL_MASK
            {
                open(&handle);
                return Propagation::Stop;
            }
            Propagation::Proceed
        });
    }
}

pub fn remember(window: &tauri::Window) {
    if window.is_maximized().unwrap_or(true) || window.is_minimized().unwrap_or(true) {
        return;
    }
    let (Ok(Some(m)), Ok(size)) = (window.current_monitor(), window.inner_size()) else {
        return;
    };
    let size = size.to_logical::<f64>(m.scale_factor());
    let frames = window.state::<Frames>();
    let mut sizes = frames.sizes.lock().unwrap_or_else(|e| e.into_inner());
    sizes.insert(screen(&m), (size.width, size.height));
    if let Ok(bytes) = serde_json::to_vec(&*sizes) {
        if let Err(error) = std::fs::write(&frames.file, bytes) {
            eprintln!("Could not save settings window dimensions: {error}");
        }
    }
}

pub fn open(app: &AppHandle) {
    if let Err(error) = show_settings(app.clone()) {
        eprintln!("Could not show Settings: {error}");
        return;
    }
    let _ = app.emit_to("main", "open-view", "settings");
}

/// Logical pixels left between Orbiter and Settings when they stand side by side.
const GAP: f64 = 12.;
const SLIVER: f64 = 24.;
/// The header, the voice row under it, and how much of that row has to stay in sight.
/// browser-extension/rail.css and src/styles.css.
const HEADER: f64 = 44.;
const VOICE_ROW: f64 = 52.;
const INDICATOR: f64 = 160.;

/// Whether windows and screens are compared in points. macOS reports each in pixels of the scale of the
/// screen it is on, so a 2x screen and the 1x one beside it number the same places differently.
const POINTS: bool = cfg!(target_os = "macos");

/// Pixels to a unit of the space `shared` puts everything in.
fn unit(scale: f64, points: bool) -> f64 {
    if points {
        1.
    } else {
        scale
    }
}

/// A place on a screen of this scale, in the one space all screens share.
fn shared(rect: Rect, scale: f64, points: bool) -> Rect {
    let by = unit(scale, points) / scale;
    let to = |value: i32| (f64::from(value) * by).round() as i32;
    Rect {
        x: to(rect.x),
        y: to(rect.y),
        width: to(rect.width),
        height: to(rect.height),
    }
}

/// Said in points on macOS: a pixel is turned into one by the scale of the screen the window is on now.
fn move_to(window: &tauri::WebviewWindow, (x, y): (i32, i32)) -> tauri::Result<()> {
    if POINTS {
        window.set_position(tauri::LogicalPosition::new(x, y))
    } else {
        window.set_position(tauri::PhysicalPosition::new(x, y))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Rect {
    pub fn new(x: i32, y: i32, width: u32, height: u32) -> Self {
        Self {
            x,
            y,
            width: width as i32,
            height: height as i32,
        }
    }

    /// In the shared space.
    fn of(window: &tauri::WebviewWindow) -> tauri::Result<Self> {
        let (at, size) = (window.outer_position()?, window.outer_size()?);
        let rect = Self::new(at.x, at.y, size.width, size.height);
        Ok(shared(rect, window.scale_factor()?, POINTS))
    }

    /// In the screen's own pixels.
    pub fn work_area(monitor: &tauri::Monitor) -> Self {
        let area = monitor.work_area();
        Self::new(
            area.position.x,
            area.position.y,
            area.size.width,
            area.size.height,
        )
    }

    /// The whole of it, bars and all, in its own pixels.
    pub fn screen(monitor: &tauri::Monitor) -> Self {
        let (at, size) = (monitor.position(), monitor.size());
        Self::new(at.x, at.y, size.width, size.height)
    }

    pub fn overlaps(&self, other: &Self) -> bool {
        self.x < other.x + other.width
            && other.x < self.x + self.width
            && self.y < other.y + other.height
            && other.y < self.y + self.height
    }

    /// Whether this, lying over `main`, leaves nothing useful of it to see. GTK counts an invisible
    /// border in `main`, so an edge sticking out by less than `SLIVER` is not something to see.
    fn hides(&self, main: &Self, scale: f64) -> bool {
        self.hides_all_but(main, scale, SLIVER)
    }

    /// The same for the voice row, under the header at the top of `main`. Enough of its width has to
    /// show to read as a live microphone.
    fn hides_indicator(&self, main: &Self, scale: f64) -> bool {
        let row = Self {
            y: main.y + (HEADER * scale).round() as i32,
            height: (VOICE_ROW * scale).round() as i32,
            ..*main
        };
        self.hides_all_but(&row, scale, INDICATOR)
    }

    fn hides_all_but(&self, part: &Self, scale: f64, width: f64) -> bool {
        let (across, down) = (
            (width * scale).round() as i32,
            (SLIVER * scale).round() as i32,
        );
        self.x <= part.x + across
            && self.x + self.width >= part.x + part.width - across
            && self.y <= part.y + down
            && self.y + self.height >= part.y + part.height - down
    }
}

/// Settings, when it is on the screen to be seen.
pub fn on_screen(app: &AppHandle) -> Option<tauri::WebviewWindow> {
    app.get_webview_window("settings").filter(|settings| {
        settings.is_visible().unwrap_or(false) && !settings.is_minimized().unwrap_or(false)
    })
}

/// Whether Settings is where this is, in pixels of a screen with this scale.
pub fn under(app: &AppHandle, rect: Rect, scale: f64) -> bool {
    on_screen(app)
        .and_then(|settings| Rect::of(&settings).ok())
        .is_some_and(|settings| settings.overlaps(&shared(rect, scale, POINTS)))
}

/// Settings opened first stands in the middle of the screen, where Orbiter then comes up as well.
/// It steps aside, since it is the one kept on top; left alone when the two are already clear, and
/// when it is maximised, which is the user's choice of size. Says whether Settings may be raised:
/// not when that would hide Orbiter. With `place` off both stay where they are: the microphone
/// coming on is no reason to move either (#377).
pub fn make_room(app: &AppHandle, place: bool) -> bool {
    let (Some(settings), Some(main)) = (on_screen(app), app.get_webview_window("main")) else {
        return false;
    };
    // The rail holds its edge and Settings steps off it, no further than it has to.
    if let Some(at) = crate::dock::docked(app) {
        let step = || -> tauri::Result<bool> {
            let rail = shared(at.rect, at.scale, POINTS);
            let mut theirs = Rect::of(&settings)?;
            if place && !settings.is_maximized()? {
                let area = shared(at.area, at.scale, POINTS);
                if let Some(to) = aside(area, rail, theirs, unit(at.scale, POINTS)) {
                    (theirs.x, theirs.y) = to;
                    move_to(&settings, to)?;
                }
            }
            Ok(!theirs.hides(&rail, unit(at.scale, POINTS)))
        };
        return step().unwrap_or_else(|error| {
            eprintln!("Could not move Settings off the rail: {error}");
            true
        });
    }
    let step = || -> tauri::Result<bool> {
        let (mut ours, mut theirs) = (Rect::of(&main)?, Rect::of(&settings)?);
        let Some(monitor) = main.current_monitor()?.filter(|_| ours.overlaps(&theirs)) else {
            return Ok(true);
        };
        if place && !settings.is_maximized()? {
            // Judged by where they are sent: GTK reports the old places until it has moved them.
            (ours, theirs.x, theirs.y) = beside(&main, &monitor, (theirs.width, theirs.height))?;
            move_to(&settings, (theirs.x, theirs.y))?;
        }
        Ok(!theirs.hides(&ours, unit(monitor.scale_factor(), POINTS)))
    };
    step().unwrap_or_else(|error| {
        eprintln!("Could not move Settings beside Orbiter: {error}");
        true
    })
}

/// Whether Settings is up and could lie over Orbiter without hiding the microphone indicator.
pub fn clear_of_indicator(app: &AppHandle) -> bool {
    let (Some(settings), Some(main)) = (on_screen(app), app.get_webview_window("main")) else {
        return false;
    };
    let clear = || -> tauri::Result<bool> {
        let scale = unit(main.scale_factor()?, POINTS);
        Ok(!Rect::of(&settings)?.hides_indicator(&Rect::of(&main)?, scale))
    };
    clear().unwrap_or(false)
}

/// How far left or right Orbiter has to go for Settings to stand clear of it. Zero when a side
/// already has room, and when the screen cannot hold both: there Settings overlaps, on top.
fn nudge(area: Rect, main: Rect, w: i32, gap: i32) -> i32 {
    let right = area.x + area.width - (main.x + main.width) - gap;
    let left = main.x - area.x - gap;
    if right >= w || left >= w || area.width < main.width + gap + w {
        0
    } else if right >= left {
        right - w
    } else {
        w - left
    }
}

/// Where Settings opens: beside Orbiter where a side has room, against the
/// roomier edge where neither does, and centred when Orbiter is not on screen.
fn place(area: Rect, main: Option<Rect>, (w, h): (i32, i32), gap: i32) -> (i32, i32) {
    let within = |value: i32, low: i32, high: i32| value.min(high).max(low);
    let Some(main) = main else {
        return (
            area.x + (area.width - w) / 2,
            area.y + (area.height - h) / 2,
        );
    };
    let right = area.x + area.width - (main.x + main.width) - gap;
    let left = main.x - area.x - gap;
    let x = if right >= w || right >= left {
        main.x + main.width + gap
    } else {
        main.x - gap - w
    };
    (
        within(x, area.x, area.x + area.width - w),
        within(main.y, area.y, area.y + area.height - h),
    )
}

/// Settings off the docked rail by the shortest way that keeps it on the screen. Where the screen
/// cannot hold both it takes the edge across from the rail, and overlaps as little as it can.
fn clear(area: Rect, rail: Rect, settings: Rect, gap: i32) -> (i32, i32) {
    let across = area.x + area.width - settings.width;
    let x = if rail.x > area.x {
        settings.x.min(rail.x - gap - settings.width)
    } else {
        settings.x.max(rail.x + rail.width + gap).min(across)
    };
    let down = area.y + area.height - settings.height;
    (x.max(area.x), settings.y.min(down).max(area.y))
}

/// Where Settings goes to clear the rail, when it is over it.
fn aside(area: Rect, rail: Rect, settings: Rect, scale: f64) -> Option<(i32, i32)> {
    let gap = (GAP * scale).round() as i32;
    settings
        .overlaps(&rail)
        .then(|| clear(area, rail, settings, gap))
}

/// Moves Orbiter over when that is what it takes. Says where it now is, and where Settings goes.
fn beside(
    main: &tauri::WebviewWindow,
    monitor: &tauri::Monitor,
    size: (i32, i32),
) -> tauri::Result<(Rect, i32, i32)> {
    let scale = monitor.scale_factor();
    let gap = (GAP * unit(scale, POINTS)).round() as i32;
    let area = shared(Rect::work_area(monitor), scale, POINTS);
    let mut at = Rect::of(main)?;
    let by = nudge(area, at, size.0, gap);
    if by != 0 {
        at.x += by;
        move_to(main, (at.x, at.y))?;
    }
    let (x, y) = place(area, Some(at), size, gap);
    Ok((at, x, y))
}

/// The webview and its settings are warm. Apply the frame and reveal it in
/// one native turn so no intermediate size flashes on a scaled display.
#[tauri::command]
pub fn show_settings(app: tauri::AppHandle) -> Result<(), String> {
    let window = app
        .get_webview_window("settings")
        .ok_or("Settings unavailable")?;
    let show = || -> tauri::Result<()> {
        if !window.is_visible()? {
            if let Some(main) = app.get_webview_window("main") {
                let monitor = match main.current_monitor()? {
                    Some(monitor) => Some(monitor),
                    None => main.primary_monitor()?,
                };
                if let Some(monitor) = monitor {
                    let area = monitor.work_area();
                    let scale = monitor.scale_factor();
                    let size = area.size.to_logical::<f64>(scale);
                    let (w, h) =
                        app.state::<Frames>()
                            .size(&screen(&monitor), size.width, size.height);
                    window.set_size(tauri::LogicalSize::new(w, h))?;
                    let per = unit(scale, POINTS);
                    let size = ((w * per).round() as i32, (h * per).round() as i32);
                    let up = main.is_visible()? && !main.is_minimized()?;
                    let area = shared(Rect::work_area(&monitor), scale, POINTS);
                    let to = if let Some(at) = crate::dock::docked(&app).filter(|_| up) {
                        let area = shared(at.area, at.scale, POINTS);
                        let rail = shared(at.rect, at.scale, POINTS);
                        let (x, y) = place(area, None, size, 0);
                        let centred = Rect::new(x, y, size.0 as u32, size.1 as u32);
                        aside(area, rail, centred, unit(at.scale, POINTS)).unwrap_or((x, y))
                    } else if up {
                        let (_, x, y) = beside(&main, &monitor, size)?;
                        (x, y)
                    } else {
                        place(area, None, size, 0)
                    };
                    move_to(&window, to)?;
                }
            }
            window.show()?;
        }
        if window.is_minimized()? {
            window.unminimize()?;
        }
        window.set_focus()
    };
    show().map_err(|error| error.to_string())
}

#[test]
fn settings_frames_are_independent_and_clamped() {
    let frames = Frames {
        file: PathBuf::new(),
        sizes: Mutex::new(Sizes::from([("desk".into(), (910., 710.))])),
    };
    assert_eq!(frames.size("laptop", 1280., 680.), (780., 560.));
    assert_eq!(frames.size("desk", 1920., 1040.), (910., 710.));
    assert_eq!(frames.size("desk", 768., 580.), (720., 500.));
}

#[test]
fn settings_is_not_raised_where_it_would_hide_orbiter_or_a_live_microphone() {
    let main = Rect::new(650, 265, 620, 540);
    let maximised = Rect::new(0, 30, 1920, 1010);
    assert!(maximised.hides(&main, 1.));
    assert!(maximised.hides_indicator(&main, 1.));
    // Flush against the edge, where GTK's invisible border hangs over it.
    assert!(maximised.hides(&Rect::new(1310, 510, 620, 540), 1.));
    // Maximised on the other monitor.
    assert!(!Rect::new(1920, 0, 1920, 1080).hides(&main, 1.));
    assert!(!Rect::new(1920, 0, 1920, 1080).hides_indicator(&main, 1.));

    // 1366x768, where the two overlap and Settings is on top: the tabs and the indicator show.
    let (small, beside) = (Rect::new(373, 114, 620, 540), Rect::new(585, 134, 780, 560));
    assert!(!beside.hides(&small, 1.));
    assert!(!beside.hides_indicator(&small, 1.));
    // Dragged on until too little of the voice row shows, though the foot of the panel still does.
    let over = Rect::new(500, 60, 780, 400);
    assert!(!over.hides(&small, 1.));
    assert!(over.hides_indicator(&small, 1.));
    // Over the foot of the panel only.
    assert!(!Rect::new(300, 300, 780, 560).hides_indicator(&small, 1.));
    // The same picture at 200%.
    let twice = |r: Rect| Rect::new(r.x * 2, r.y * 2, r.width as u32 * 2, r.height as u32 * 2);
    assert!(!twice(beside).hides_indicator(&twice(small), 2.));
    assert!(twice(over).hides_indicator(&twice(small), 2.));
}

#[test]
fn settings_open_beside_orbiter_and_never_off_the_screen() {
    let area = Rect::new(0, 30, 1920, 1010);
    let size = (780, 560);
    let at = |main| place(area, main, size, 12);
    let apart = |main: Rect, (x, _): (i32, i32)| x >= main.x + main.width || x + 780 <= main.x;

    assert_eq!(at(None), (570, 255));
    // Both centred is the case that hides one behind the other.
    let centred = Rect::new(650, 265, 620, 540);
    assert!(centred.overlaps(&Rect::new(570, 255, 780, 560)));
    assert!(!centred.overlaps(&Rect::new(1270, 265, 780, 560)));
    let left = Rect::new(100, 100, 620, 540);
    assert_eq!(at(Some(left)), (732, 100));
    assert!(apart(left, at(Some(left))));
    let right = Rect::new(1290, 460, 620, 540);
    assert_eq!(at(Some(right)), (498, 460));
    assert!(apart(right, at(Some(right))));
    // Low on the screen, Settings is lifted until its foot is in the work area.
    assert_eq!(at(Some(Rect::new(100, 700, 620, 340))).1, 480);

    // Centred, neither side holds it but the screen does: Orbiter gives way just enough.
    assert_eq!(nudge(area, centred, 780, 12), -142);
    let moved = Rect::new(650 - 142, 265, 620, 540);
    assert_eq!(at(Some(moved)), (1140, 265));
    assert!(apart(moved, at(Some(moved))));
    let low = Rect::new(760, 265, 620, 540);
    let moved = Rect::new(760 + nudge(area, low, 780, 12), 265, 620, 540);
    assert!(apart(moved, at(Some(moved))));
    assert!(moved.x + moved.width <= 1920);
    assert_eq!(nudge(area, left, 780, 12), 0);

    // Neither side holds it, nor does the screen: the roomier edge, still whole inside the work area.
    let small = Rect::new(-1280, 0, 1280, 700);
    assert_eq!(nudge(small, Rect::new(-1200, 50, 620, 540), 780, 12), 0);
    assert_eq!(
        place(small, Some(Rect::new(-1200, 50, 620, 540)), size, 12),
        (-780, 50)
    );
    assert_eq!(
        place(small, Some(Rect::new(-640, 50, 620, 540)), size, 12),
        (-1280, 50)
    );
}

#[test]
fn settings_steps_off_the_docked_rail_and_the_rail_never_gives_way() {
    let area = Rect::new(0, 0, 1366, 728);
    let settings = Rect::new(293, 84, 780, 560);
    let (left, right) = (Rect::new(0, 0, 400, 728), Rect::new(966, 0, 400, 728));
    assert!(settings.overlaps(&left) && settings.overlaps(&right));
    // Just far enough, and no higher or lower than it was.
    assert_eq!(clear(area, right, settings, 12), (174, 84));
    assert_eq!(clear(area, left, settings, 12), (412, 84));
    // Dragged somewhere clear already, it is not asked to move; asked anyway, it stays.
    let away = Rect::new(20, 90, 780, 560);
    assert_eq!(clear(area, right, away, 12), (20, 90));
    // Low on the screen it is lifted until its foot is in the work area.
    assert_eq!(clear(area, right, Rect::new(293, 400, 780, 560), 12).1, 168);

    // Too narrow for both: against the far edge, whole.
    let small = Rect::new(-1024, 40, 1024, 700);
    let at = Rect::new(-900, 100, 780, 560);
    assert_eq!(
        clear(small, Rect::new(-400, 40, 400, 700), at, 12),
        (-1024, 100)
    );
    assert_eq!(
        clear(small, Rect::new(-1024, 40, 400, 700), at, 12),
        (-780, 100)
    );
    // At 200% everything doubles.
    let twice = |r: Rect| Rect::new(r.x * 2, r.y * 2, r.width as u32 * 2, r.height as u32 * 2);
    assert_eq!(
        clear(twice(area), twice(right), twice(settings), 24),
        (348, 168)
    );
}

#[test]
fn settings_on_a_screen_of_another_scale_is_only_moved_when_it_is_over_the_rail() {
    // macOS: a 2x screen of 1440x900 points, rail docked right, and a 1x screen to its right. Each is
    // reported in its own pixels.
    let area = Rect::new(0, 50, 2880, 1750);
    let rail = Rect::new(2080, 50, 800, 1750);
    let settings = Rect::new(2000, 200, 780, 560);
    assert!(
        settings.overlaps(&rail),
        "in unlike pixels they seem to meet"
    );

    let (area_pt, rail_pt) = (shared(area, 2., true), shared(rail, 2., true));
    assert_eq!(rail_pt, Rect::new(1040, 25, 400, 875));
    assert_eq!(unit(2., true), 1.);
    assert_eq!(
        aside(area_pt, rail_pt, shared(settings, 1., true), 1.),
        None
    );

    // Over the rail on the 2x screen it does step off, to a place in points that is on that screen.
    let over = shared(Rect::new(1000, 200, 1560, 1120), 2., true);
    assert_eq!(over, Rect::new(500, 100, 780, 560));
    assert_eq!(aside(area_pt, rail_pt, over, 1.), Some((248, 100)));

    // The other way about: the rail on the left of the 1x screen, Settings across the join and
    // reported at 2x. The pixels are a screen apart, the windows are not.
    let area = Rect::new(1440, 0, 1920, 1080);
    let rail = Rect::new(1440, 0, 400, 1080);
    let settings = Rect::new(2200, 200, 1560, 1120);
    assert!(!settings.overlaps(&rail));
    let points = shared(settings, 2., true);
    assert_eq!(
        aside(shared(area, 1., true), shared(rail, 1., true), points, 1.),
        Some((1852, 100))
    );

    // Windows and X11 already have one space, and nothing about them changes.
    assert_eq!(shared(settings, 2., false), settings);
    assert_eq!(unit(1.5, false), 1.5);
}
