//! Real Windows desktop checks. The interactive suite runs only when
//! `ORBITER_E2E_OS=1`. Ordinary `cargo test` on Windows stays on the
//! deterministic path so a headless or unfocused runner cannot flake CI.

use super::drive::WindowsDesktop;
use super::{native, packaged, shell};
use crate::assist::drive::input::{Event, EVENT_TAG};
use crate::assist::drive::{Desktop, Effect, Stop};
use crate::assist::frame_encode::encode_png;
use crate::os::a11y_tree::{native as ui_tree_reader, TreeLimits, UiNode, MAX_TIMEOUT};
use crate::os::capture::Exclusions;
use crate::os::launcher::{self, AppLauncher};
use crate::os::switcher::{self, WindowInfo};
use crate::os::{Capture, CaptureTarget};
use crate::session::CancelToken;
use freefall_lines::{parse_line, Command, Parsed};
use std::thread;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetForegroundWindow, IsWindow, PostMessageW, SetForegroundWindow, ShowWindow,
    SW_RESTORE, WM_CLOSE,
};

const MARKER: &str = "orbiter-e2e-notepad";
const WAIT: Duration = Duration::from_secs(12);

fn interactive() -> bool {
    std::env::var("ORBITER_E2E_OS").ok().as_deref() == Some("1")
}

fn exclusions() -> Exclusions {
    let list = Exclusions::default();
    list.set(Vec::<String>::new());
    list
}

fn limits() -> TreeLimits {
    TreeLimits {
        max_depth: 16,
        max_nodes: 800,
        timeout_ms: MAX_TIMEOUT.as_millis() as u64,
    }
}

fn collect_text(node: &UiNode, out: &mut String) {
    if !node.name.is_empty() {
        out.push_str(&node.name);
        out.push('\n');
    }
    if let Some(value) = &node.value {
        out.push_str(value);
        out.push('\n');
    }
    for child in &node.children {
        collect_text(child, out);
    }
}

fn tree_text(window: u64) -> String {
    let reader = ui_tree_reader(exclusions()).expect("Windows UI Automation reader");
    let tree = reader
        .read_window(window, limits())
        .unwrap_or_else(|e| panic!("UI Automation could not read window {window}: {e}"));
    let mut text = String::new();
    collect_text(&tree.root, &mut text);
    assert!(
        !text.trim().is_empty(),
        "UI Automation returned an empty tree for window {window} ({})",
        tree.app_id
    );
    text
}

fn image_stem(app_id: &str) -> String {
    app_id
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(app_id)
        .trim_end_matches(".exe")
        .trim_end_matches(".EXE")
        .to_ascii_lowercase()
}

fn matches_app(window: &WindowInfo, names: &[&str]) -> bool {
    let stem = image_stem(&window.app_id);
    let shown = window.app_name.to_ascii_lowercase();
    names
        .iter()
        .any(|name| stem == *name || shown == *name || stem.contains(name) || shown.contains(name))
}

fn wait_for_window(names: &[&str], before: &[u64]) -> WindowInfo {
    let switcher = switcher::native().expect("Windows window switcher");
    let start = Instant::now();
    loop {
        let windows = switcher
            .list()
            .unwrap_or_else(|e| panic!("listing windows failed: {e}"));
        if let Some(found) = windows.iter().find(|window| {
            !before.contains(&window.id)
                && (matches_app(window, names)
                    || names.contains(&"calculator")
                        && image_stem(&window.app_id) == "applicationframehost")
        }) {
            return found.clone();
        }
        // Calculator on Windows 10/11 is often hosted by ApplicationFrameHost.
        // A Store window that was already open is ignored by the `before` set; a
        // newly appeared host after launching Calculator is the one we asked for.
        if names.contains(&"calculator") {
            if let Some(found) = windows.iter().find(|window| {
                !before.contains(&window.id) && image_stem(&window.app_id) == "applicationframehost"
            }) {
                return found.clone();
            }
        }
        if start.elapsed() >= WAIT {
            let seen: Vec<String> = windows
                .iter()
                .map(|w| format!("{}:{}", w.app_name, w.app_id))
                .collect();
            panic!(
                "no window for {names:?} appeared within {}s; visible windows: {}",
                WAIT.as_secs(),
                seen.join(", ")
            );
        }
        thread::sleep(Duration::from_millis(150));
    }
}

fn snapshot_ids() -> Vec<u64> {
    switcher::native()
        .expect("Windows window switcher")
        .list()
        .unwrap_or_default()
        .into_iter()
        .map(|w| w.id)
        .collect()
}

fn focus(window: &WindowInfo) {
    let hwnd = HWND(window.id as *mut _);
    unsafe {
        let _ = ShowWindow(hwnd, SW_RESTORE);
        if !SetForegroundWindow(hwnd).as_bool() {
            switcher::native()
                .expect("Windows window switcher")
                .focus_window(window, &|| true)
                .unwrap_or_else(|e| panic!("could not focus {}: {e}", window.app_name));
        }
    }
    thread::sleep(Duration::from_millis(200));
}

fn close_window(id: u64) {
    let hwnd = HWND(id as *mut _);
    unsafe {
        if IsWindow(Some(hwnd)).as_bool() {
            let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(4) {
        unsafe {
            if !IsWindow(Some(hwnd)).as_bool() {
                return;
            }
        }
        thread::sleep(Duration::from_millis(50));
    }
}

struct OpenApp {
    window: WindowInfo,
}

impl Drop for OpenApp {
    fn drop(&mut self) {
        close_window(self.window.id);
    }
}

fn launch(query: &str, names: &[&str]) -> OpenApp {
    let before = snapshot_ids();
    let launcher = launcher::native().expect("Windows application launcher");
    launcher
        .launch(query)
        .unwrap_or_else(|e| panic!("launching {query:?} failed: {e}"));
    let window = wait_for_window(names, &before);
    focus(&window);
    OpenApp { window }
}

fn type_text(window: &WindowInfo, text: &str) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let mut desktop = WindowsDesktop {
        pid: window.pid,
        window: window.id,
        parameters: |_command: &Command| -> Result<(Effect, String), Stop> {
            Ok((Effect::Other, "e2e".into()))
        },
    };
    // The production path: resolve the focused element once, then hand that target to every
    // keystroke so a focus change stops the rest instead of typing into another window.
    let command = match parse_line(&format!("type {text:?}"), None, None, 0, None, true) {
        Some(Parsed::Command(command)) => command,
        other => panic!("Drive could not parse the typing command: {other:?}"),
    };
    let target = desktop
        .resolve(&command, false)
        .unwrap_or_else(|e| panic!("Drive could not resolve {}: {e}", window.app_name));
    for ch in text.chars() {
        desktop
            .post(&Event::Type(ch), EVENT_TAG, Some(&target))
            .unwrap_or_else(|e: Stop| {
                panic!("Drive stopped typing {ch:?} into {}: {e}", window.app_name)
            });
        thread::sleep(Duration::from_millis(15));
    }
}

fn capture_window(window: &WindowInfo) {
    let mut capture = super::assist_capture(exclusions());
    capture
        .enable_assist()
        .unwrap_or_else(|e| panic!("Windows Graphics Capture would not start: {e}"));
    let target = CaptureTarget::Window(window.id);
    capture.permit(target.clone());
    let frame = capture
        .capture(&target, &CancelToken::new())
        .unwrap_or_else(|e| panic!("WGC captured no frame of {}: {e}", window.app_name));
    assert!(
        frame.width > 0 && frame.height > 0,
        "WGC frame of {} was {}x{}",
        window.app_name,
        frame.width,
        frame.height
    );
    let png = encode_png(&frame).unwrap_or_else(|e| panic!("PNG encode failed: {e}"));
    assert!(
        png.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]),
        "encoded frame of {} is not a PNG",
        window.app_name
    );
}

fn wait_for_text(window: u64, needle: &str) {
    let start = Instant::now();
    loop {
        let text = tree_text(window);
        if text.contains(needle) {
            return;
        }
        if start.elapsed() >= WAIT {
            panic!(
                "UI Automation never showed {needle:?} in window {window}; last tree began: {}",
                text.chars().take(400).collect::<String>()
            );
        }
        thread::sleep(Duration::from_millis(200));
    }
}

#[test]
fn windows_os_adapters_answer_without_opening_an_app() {
    let launcher = launcher::native().expect("Windows application launcher");
    let apps = launcher
        .list()
        .unwrap_or_else(|e| panic!("the Windows application catalog failed: {e}"));
    assert!(
        apps.iter().any(|app| {
            let name = app.name.to_ascii_lowercase();
            let id = app.id.to_ascii_lowercase();
            name.contains("notepad") || id.contains("notepad")
        }),
        "the Windows catalog listed {} apps and none of them was Notepad",
        apps.len()
    );
    let resolved = launcher
        .resolve("Notepad")
        .unwrap_or_else(|e| panic!("resolving Notepad failed: {e}"));
    assert!(
        resolved.name.to_ascii_lowercase().contains("notepad")
            || resolved.id.to_ascii_lowercase().contains("notepad"),
        "Notepad resolved to {} ({})",
        resolved.name,
        resolved.id
    );

    let switcher = switcher::native().expect("Windows window switcher");
    switcher
        .list()
        .unwrap_or_else(|e| panic!("listing windows failed: {e}"));

    let capture = super::assist_capture(exclusions());
    assert!(
        !capture.assist_enabled(),
        "capture must stay off until assist is enabled"
    );

    let frame = crate::os::CaptureFrame {
        width: 1,
        height: 1,
        bgra: vec![0, 0, 255, 255],
    };
    let png = encode_png(&frame).expect("synthetic PNG");
    assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));
}

#[test]
fn typing_stops_when_the_target_window_is_not_in_front() {
    // A real window of another process with a readable executable, so the identity lookup passes
    // and the refusal can only come from the front-window comparison. Pid 4 has no image path and
    // stops as `Stale` before that comparison is reached.
    let front = unsafe { GetForegroundWindow() };
    let mut hwnds: Vec<HWND> = Vec::new();
    unsafe {
        EnumWindows(
            Some(shell::collect),
            LPARAM(&mut hwnds as *mut Vec<HWND> as isize),
        )
    }
    .expect("EnumWindows");
    let win = hwnds
        .into_iter()
        .filter(|&h| h != front)
        .map(shell::win)
        .find(|w| {
            w.pid != 0
                && w.pid != std::process::id()
                && native::process_image_name(w.pid).is_ok_and(|i| !packaged::is_frame_host(&i))
        })
        .expect("no window of another process with a readable executable to pin");
    let mut desktop = WindowsDesktop {
        pid: win.pid,
        window: win.window,
        parameters: |_command: &Command| -> Result<(Effect, String), Stop> {
            Ok((Effect::Other, "e2e".into()))
        },
    };
    let target = crate::assist::drive::Target {
        app: format!("pid {}", win.pid),
        window: win.window.to_string(),
        element: String::new(),
        parameters: "e2e".into(),
        effect: Effect::Other,
    };
    assert_eq!(
        desktop.post(&Event::Type('x'), EVENT_TAG, Some(&target)),
        Err(Stop::Changed)
    );
}

#[test]
fn interactive_notepad_launch_uia_capture_and_drive_type() {
    if !interactive() {
        return;
    }
    let app = launch("Notepad", &["notepad"]);
    let before = tree_text(app.window.id);
    assert!(
        !before.is_empty(),
        "Notepad opened but UI Automation read nothing"
    );
    capture_window(&app.window);
    focus(&app.window);
    type_text(&app.window, MARKER);
    wait_for_text(app.window.id, MARKER);
}

#[test]
fn interactive_calculator_launch_and_drive_arithmetic() {
    if !interactive() {
        return;
    }
    let launcher = launcher::native().expect("Windows application launcher");
    let query = if launcher.resolve("Calculator").is_ok() {
        "Calculator"
    } else if launcher.resolve("Calc").is_ok() {
        "Calc"
    } else {
        // Calculator is a Store app on some images. Notepad is the required path.
        return;
    };
    let app = launch(query, &["calculator", "calc", "calculatorapp"]);
    capture_window(&app.window);
    focus(&app.window);
    type_text(&app.window, "5*5=");
    wait_for_text(app.window.id, "25");
}
