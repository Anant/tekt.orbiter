//! Settings is a preloaded window. Keep per-monitor dimensions hot too.
use std::{collections::HashMap, path::PathBuf, sync::Mutex};
use tauri::{AppHandle, Emitter, Manager};

type Sizes = HashMap<String, (f64, f64)>;
struct Frames {
    file: PathBuf,
    sizes: Mutex<Sizes>,
}

fn screen(m: &tauri::Monitor) -> String {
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

#[derive(Clone, Copy)]
struct Rect {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

impl Rect {
    fn new(x: i32, y: i32, width: u32, height: u32) -> Self {
        Self {
            x,
            y,
            width: width as i32,
            height: height as i32,
        }
    }

    fn of(window: &tauri::WebviewWindow) -> tauri::Result<Self> {
        let (at, size) = (window.outer_position()?, window.outer_size()?);
        Ok(Self::new(at.x, at.y, size.width, size.height))
    }

    fn work_area(monitor: &tauri::Monitor) -> Self {
        let area = monitor.work_area();
        Self::new(
            area.position.x,
            area.position.y,
            area.size.width,
            area.size.height,
        )
    }

    fn overlaps(&self, other: &Self) -> bool {
        self.x < other.x + other.width
            && other.x < self.x + self.width
            && self.y < other.y + other.height
            && other.y < self.y + self.height
    }
}

/// Settings, when it is on the screen to be seen.
pub fn on_screen(app: &AppHandle) -> Option<tauri::WebviewWindow> {
    app.get_webview_window("settings").filter(|settings| {
        settings.is_visible().unwrap_or(false) && !settings.is_minimized().unwrap_or(false)
    })
}

/// Settings opened first stands in the middle of the screen, where Orbiter then comes up as well.
/// It steps aside, since it is the one kept on top; left alone when the two are already clear.
pub fn make_room(app: &AppHandle) {
    let (Some(settings), Some(main)) = (on_screen(app), app.get_webview_window("main")) else {
        return;
    };
    if settings.is_maximized().unwrap_or(true) {
        return;
    }
    let step = || -> tauri::Result<()> {
        let (ours, theirs) = (Rect::of(&main)?, Rect::of(&settings)?);
        let Some(monitor) = main.current_monitor()?.filter(|_| ours.overlaps(&theirs)) else {
            return Ok(());
        };
        let (x, y) = beside(&main, &monitor, (theirs.width, theirs.height))?;
        settings.set_position(tauri::PhysicalPosition::new(x, y))
    };
    if let Err(error) = step() {
        eprintln!("Could not move Settings beside Orbiter: {error}");
    }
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

/// Where Settings opens, in physical pixels: beside Orbiter where a side has room, against the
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

/// Moves Orbiter over when that is what it takes, and says where Settings goes.
fn beside(
    main: &tauri::WebviewWindow,
    monitor: &tauri::Monitor,
    size: (i32, i32),
) -> tauri::Result<(i32, i32)> {
    let gap = (GAP * monitor.scale_factor()).round() as i32;
    let (area, mut at) = (Rect::work_area(monitor), Rect::of(main)?);
    let by = nudge(area, at, size.0, gap);
    if by != 0 {
        at.x += by;
        main.set_position(tauri::PhysicalPosition::new(at.x, at.y))?;
    }
    Ok(place(area, Some(at), size, gap))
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
                    let size = ((w * scale).round() as i32, (h * scale).round() as i32);
                    let (x, y) = if main.is_visible()? && !main.is_minimized()? {
                        beside(&main, &monitor, size)?
                    } else {
                        place(Rect::work_area(&monitor), None, size, 0)
                    };
                    window.set_position(tauri::PhysicalPosition::new(x, y))?;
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
