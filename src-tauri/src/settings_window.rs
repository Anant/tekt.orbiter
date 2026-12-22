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
                if let Some(monitor) = main.current_monitor()? {
                    let area = monitor.work_area();
                    let scale = monitor.scale_factor();
                    let size = area.size.to_logical::<f64>(scale);
                    let (w, h) =
                        app.state::<Frames>()
                            .size(&screen(&monitor), size.width, size.height);
                    window.set_size(tauri::LogicalSize::new(w, h))?;
                    window.set_position(tauri::PhysicalPosition::new(
                        area.position.x + ((size.width - w) * scale / 2.).round() as i32,
                        area.position.y + ((size.height - h) * scale / 2.).round() as i32,
                    ))?;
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
