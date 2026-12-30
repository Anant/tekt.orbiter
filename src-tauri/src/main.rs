#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod assist;
mod browsers;
mod claude_desktop;
mod clients;
mod disclosure;
mod dock;
mod export;
mod front;
mod handoff;
mod index;
mod install_page;
#[cfg(target_os = "linux")]
mod layer;
mod link_browser;
mod mcp;
mod message_text;
mod model_clients;
mod model_commands;
mod os;
mod os_secrets;
mod paths;
mod providers;
mod ptt;
mod renames;
mod reserve;
mod routines;
mod screen;
mod service;
mod session;
mod settings_snapshot;
mod settings_window;
mod sliver;
mod source_browser;
mod store;
mod stt;
mod terminal;
mod update_channel;
mod update_manifest;
#[cfg(test)]
mod version;
mod voice;
mod voice_host;
mod voice_settings;
mod workspace_api;

use os::Hotkey;
use rusqlite::Connection;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{Emitter, Manager, State};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

struct Database(Arc<Mutex<Connection>>);

#[derive(Serialize, Clone, Default)]
struct Capabilities {
    os: &'static str,
    arch: &'static str,
    /// Linux: `x11`, `wayland` or `unknown`; other platforms: `native`.
    session: String,
    desktop: String,
    /// Whether the window can be put against a screen edge. On Wayland only layer shell lets it.
    docks: bool,
    /// Docked by layer shell, and so unable to float before a restart.
    layered: bool,
    tray: bool,
    shortcut: bool,
    shortcut_label: &'static str,
    move_shortcut: bool,
    move_shortcut_label: &'static str,
    terminals: Vec<terminal::TerminalInfo>,
    default_terminal: Option<&'static str>,
}

struct CapabilityState(Mutex<Capabilities>);

/// Which windows are held on top because the microphone is open.
#[derive(Default)]
struct HeldOnTop(Mutex<Held>);

#[derive(Default, Clone, Copy, PartialEq, Debug)]
struct Held {
    main: bool,
    settings: bool,
}

/// Principle 8: while the microphone is open its indicator stays in sight, over a maximised window
/// too. Settings goes over Orbiter only when it is not Orbiter that is in use, and only where that
/// leaves the indicator showing.
fn held_on_top(live: bool, main_focused: bool, settings_clear: bool) -> Held {
    Held {
        main: live,
        settings: live && !main_focused && settings_clear,
    }
}

struct PushToTalkHotkey(Mutex<Option<Box<dyn Hotkey>>>);

/// Each OS's own adapter (#332). This used to ask for the Windows one everywhere, so the macOS
/// tap and the X11 grab were never reached. Wayland gives an app no global key, so it gets none
/// and keeps click-to-talk; Settings says that instead of offering a chord that cannot fire.
fn talk_hotkey(app: &tauri::AppHandle) -> Option<Box<dyn Hotkey>> {
    if cfg!(target_os = "windows") {
        os::windows::plugin_hotkey(app)
    } else if cfg!(target_os = "macos") {
        os::macos::hotkey()
    } else {
        match os::linux::Session::current() {
            os::linux::Session::X11 => os::linux::hotkey(os::linux::Session::X11),
            _ => None,
        }
    }
}
struct PushToTalkId(Mutex<Option<os::HotkeyId>>);

/// Whether Find on All is on screen. The webview sets this through `set_all_search_open`
/// because a panel change does not blur the window. Hide and blur clear it too.
/// A second shortcut press hides the window only while this is set.
struct SummonState(AtomicBool);

fn set_summon_open_all(app: &tauri::AppHandle, open_all: bool) {
    if let Some(state) = app.try_state::<SummonState>() {
        state.0.store(open_all, Ordering::Relaxed);
    }
}

/// The webview reports whether Find on All is actually showing. A Chats, Projects,
/// or Bots scope is not All, so the next shortcut opens All instead of hiding.
#[tauri::command]
fn set_all_search_open(app: tauri::AppHandle, open: bool) -> Result<(), String> {
    if app.try_state::<SummonState>().is_none() {
        return Err("The shortcut could not record whether All search is open.".into());
    }
    set_summon_open_all(&app, open);
    Ok(())
}

const SHORTCUT_LABEL: &str = if cfg!(target_os = "macos") {
    "Cmd + Shift + Space"
} else {
    "Ctrl + Shift + Space"
};

/// Not the summon chord (Shift+Space), and not Cmd+Option+M, which minimises every window of
/// the front app. Alt is free of the in-window search chords, which ignore it on purpose.
const MOVE_SHORTCUT_LABEL: &str = if cfg!(target_os = "macos") {
    "Cmd + Option + Shift + M"
} else {
    "Ctrl + Alt + Shift + M"
};

fn command_modifier() -> Modifiers {
    if cfg!(target_os = "macos") {
        Modifiers::SUPER
    } else {
        Modifiers::CONTROL
    }
}

fn summon_shortcut() -> Shortcut {
    Shortcut::new(Some(command_modifier() | Modifiers::SHIFT), Code::Space)
}

fn move_shortcut() -> Shortcut {
    Shortcut::new(
        Some(command_modifier() | Modifiers::ALT | Modifiers::SHIFT),
        Code::KeyM,
    )
}

#[derive(Serialize, Clone)]
struct PushToTalkView {
    enabled: bool,
    chord: String,
    mode: ptt::TalkMode,
    effective_mode: ptt::TalkMode,
    supports_release: bool,
    registered: bool,
    available: bool,
    /// The mic button's tooltip, for the mode the gesture actually uses.
    hint: String,
}

/// The chord drives the same hold and tap-to-lock gesture as the mic button (#276). It used to
/// only log, which is why push-to-talk did nothing in 0.3.0-dev.1.
fn talk_sink(app: &tauri::AppHandle) -> os::Sink<os::HotkeyEvent> {
    let app = app.clone();
    Arc::new(move |event| {
        let Some(host) = app.try_state::<voice_host::VoiceHost>() else {
            eprintln!(
                "Push-to-talk {:?} arrived before voice was ready",
                event.edge
            );
            return;
        };
        let link = voice_host::window_link(&app);
        if let Err(error) = host.edge(event.edge, &link) {
            eprintln!("Push-to-talk {:?}: {error}", event.edge);
        }
        link.status(host.status());
    })
}

fn bind_push_to_talk(app: &tauri::AppHandle) -> Result<(), String> {
    let db = app.state::<Database>();
    let settings = {
        let conn = db.0.lock().map_err(|e| e.to_string())?;
        ptt::load(&conn).map_err(|e| e.to_string())?
    };
    apply_push_to_talk(app, &ptt::PushToTalkSettings::default(), &settings, false)
}

fn apply_push_to_talk(
    app: &tauri::AppHandle,
    current: &ptt::PushToTalkSettings,
    next: &ptt::PushToTalkSettings,
    persist: bool,
) -> Result<(), String> {
    let hotkey_state = app.state::<PushToTalkHotkey>();
    let mut slot = hotkey_state.0.lock().map_err(|e| e.to_string())?;
    let id_state = app.state::<PushToTalkId>();
    let mut live = ptt::LiveBinding {
        id: *id_state.0.lock().map_err(|e| e.to_string())?,
        chord: None,
    };
    let supports_release = slot.as_ref().is_some_and(|h| h.supports_release());
    let events = talk_sink(app);
    let db = app.state::<Database>();
    let result = ptt::commit(
        slot.as_mut().map(|h| h.as_mut() as &mut dyn Hotkey),
        &mut live,
        current,
        next,
        events,
        |settings| {
            if !persist {
                return Ok(());
            }
            let conn =
                db.0.lock()
                    .map_err(|e| ptt::PttError::Storage(e.to_string()))?;
            ptt::save(&conn, settings)
        },
    );
    *id_state.0.lock().map_err(|e| e.to_string())? = live.id;
    let kept = if result.is_ok() { next } else { current };
    if let Some(host) = app.try_state::<voice_host::VoiceHost>() {
        host.set_mode(kept.mode.effective(supports_release));
    }
    result.map_err(|e| e.to_string())
}

#[tauri::command]
fn push_to_talk_settings(
    db: State<Database>,
    hotkey: State<PushToTalkHotkey>,
    registered: State<PushToTalkId>,
) -> Result<PushToTalkView, String> {
    let settings = {
        let conn = db.0.lock().map_err(|e| e.to_string())?;
        ptt::load(&conn).map_err(|e| e.to_string())?
    };
    let slot = hotkey.0.lock().map_err(|e| e.to_string())?;
    let supports_release = slot.as_ref().is_some_and(|h| h.supports_release());
    let available = slot.is_some();
    let registered = registered.0.lock().map_err(|e| e.to_string())?.is_some();
    let effective_mode = settings.mode.effective(supports_release);
    Ok(PushToTalkView {
        enabled: settings.enabled,
        chord: settings.chord.label(),
        mode: settings.mode,
        effective_mode,
        supports_release,
        registered,
        available,
        hint: ptt::talk_hint(&settings.chord, effective_mode),
    })
}

#[tauri::command]
fn set_push_to_talk_settings(
    app: tauri::AppHandle,
    db: State<Database>,
    chord: String,
    mode: String,
    enabled: bool,
) -> Result<PushToTalkView, String> {
    let parsed = ptt::parse_chord(&chord).map_err(|e| e.to_string())?;
    let mode = match mode.as_str() {
        "hold" => ptt::TalkMode::Hold,
        "toggle" => ptt::TalkMode::Toggle,
        other => {
            return Err(format!(
                "the push-to-talk mode {other} is not hold or toggle"
            ))
        }
    };
    let current = {
        let conn = db.0.lock().map_err(|e| e.to_string())?;
        ptt::load(&conn).map_err(|e| e.to_string())?
    };
    let next = ptt::PushToTalkSettings {
        enabled,
        chord: parsed,
        mode,
    };
    apply_push_to_talk(&app, &current, &next, true)?;
    settings_snapshot::refresh(&app);
    push_to_talk_settings(app.state(), app.state(), app.state())
}

fn linux_session() -> String {
    let kind = std::env::var("XDG_SESSION_TYPE")
        .unwrap_or_default()
        .to_lowercase();
    if kind == "wayland" || std::env::var_os("WAYLAND_DISPLAY").is_some() {
        "wayland".into()
    } else if kind == "x11" || std::env::var_os("DISPLAY").is_some() {
        "x11".into()
    } else {
        "unknown".into()
    }
}

fn base_capabilities() -> Capabilities {
    let session = if cfg!(target_os = "linux") {
        linux_session()
    } else {
        "native".into()
    };
    Capabilities {
        os: std::env::consts::OS,
        arch: std::env::consts::ARCH,
        session,
        desktop: std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default(),
        shortcut_label: SHORTCUT_LABEL,
        move_shortcut_label: MOVE_SHORTCUT_LABEL,
        terminals: terminal::detect(),
        default_terminal: terminal::default_terminal().map(|t| t.id()),
        ..Default::default()
    }
}

#[tauri::command]
fn capabilities(state: State<CapabilityState>) -> Result<Capabilities, String> {
    state.0.lock().map(|c| c.clone()).map_err(|e| e.to_string())
}

#[tauri::command]
fn screen_pointer() -> Option<screen::ScreenPoint> {
    screen::pointer()
}

#[tauri::command]
fn focused_point() -> Option<screen::ScreenPoint> {
    screen::focus()
}

/// Shows a window the tray hid. The webview is not allowed to show or unminimize itself, and
/// this must not emit `open-launcher` — the move shortcut places the window, it does not open Find.
#[tauri::command]
fn reveal_pill(app: tauri::AppHandle) -> Result<(), String> {
    show_quietly(&app)
}

/// How the window is put away, and so what becomes of the edge handle.
#[derive(Clone, Copy, Debug, PartialEq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
enum Away {
    /// Down to the handle: the collapse button, Escape, the summon shortcut.
    Collapse,
    /// Out of sight: the close button in the header and the tray.
    Hide,
    /// Back to what there was before it was called up, with the handle or without.
    Back,
}

#[tauri::command]
fn hide_window(app: tauri::AppHandle, away: Away) {
    hide_companion(&app, away);
}

/// Shows and raises the window without taking the keyboard where the platform allows it.
/// macOS has no show that does not make the window key.
pub(crate) fn show_quietly(app: &tauri::AppHandle) -> Result<(), String> {
    let Some(window) = app.get_webview_window("main") else {
        return Err("The companion window is not open.".into());
    };
    let minimized = window.is_minimized().unwrap_or(false);
    let away = minimized || !window.is_visible().unwrap_or(false);
    #[cfg(windows)]
    {
        // A minimised window has no place to give it until it is back.
        if !minimized {
            dock::before_show(app, away);
        }
        quiet(&window)?.show()?;
        if minimized {
            dock::before_show(app, away);
        }
    }
    #[cfg(not(windows))]
    {
        #[cfg(target_os = "linux")]
        focus_on_map(app, false);
        if minimized {
            window.unminimize().map_err(|e| e.to_string())?;
        }
        dock::before_show(app, away);
        if !window.is_visible().unwrap_or(false) {
            window.show().map_err(|e| e.to_string())?;
        }
    }
    bring_forward(app, false);
    Ok(())
}

#[cfg(windows)]
fn quiet(window: &tauri::WebviewWindow) -> Result<os::windows::quiet::QuietWindow, String> {
    let hwnd = window.hwnd().map_err(|e| e.to_string())?;
    Ok(os::windows::quiet::QuietWindow::new(hwnd.0 as isize))
}

/// Tauri's own always-on-top takes the keyboard on Windows (`os/windows/quiet.rs`).
fn keep_on_top(window: &tauri::WebviewWindow, on: bool) -> Result<(), String> {
    #[cfg(windows)]
    return quiet(window)?.set_topmost(on);
    #[cfg(not(windows))]
    window.set_always_on_top(on).map_err(|e| e.to_string())
}

/// GTK maps the window after `show` has returned and reads this then, so every show says which it
/// wants beforehand and nothing puts it back afterwards.
#[cfg(target_os = "linux")]
fn focus_on_map(app: &tauri::AppHandle, focus: bool) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        use gtk::prelude::GtkWindowExt;
        if let Some(window) = handle
            .get_webview_window("main")
            .and_then(|w| w.gtk_window().ok())
        {
            window.set_focus_on_map(focus);
        }
    });
}

/// Applies `held_on_top` as the microphone opens and closes, and as either window moves meanwhile.
pub(crate) fn hold_indicator(app: &tauri::AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let live = voice_host::listening(&handle);
        let state = handle.state::<HeldOnTop>();
        let mut held = state.0.lock().unwrap_or_else(|e| e.into_inner());
        // Every drag of either window comes through here.
        if !live && *held == Held::default() {
            return;
        }
        let window = |label: &str| handle.get_webview_window(label);
        let next = held_on_top(
            live,
            window("main").is_some_and(|w| w.is_focused().unwrap_or(false)),
            settings_window::clear_of_indicator(&handle),
        );
        let before = std::mem::replace(&mut *held, next);
        drop(held);
        // Settings last: the one changed last ends up above the other.
        for (label, was, on) in [
            ("main", before.main, next.main),
            ("settings", before.settings, next.settings),
        ] {
            if let Some(window) = window(label).filter(|_| was != on) {
                if let Err(error) = keep_on_top(&window, on) {
                    eprintln!("Could not keep the microphone indicator in sight: {error}");
                }
            }
        }
    });
}

/// Where nothing can hold the window in sight, the microphone closes instead.
fn guard_indicator(window: &tauri::Window, event: &tauri::WindowEvent) {
    use tauri::WindowEvent::{Focused, Moved, Resized};
    if !matches!(event, Focused(_) | Moved(_) | Resized(_)) {
        return;
    }
    let app = window.app_handle();
    if window.label() == "main" && voice_host::listening(app) {
        // A Wayland compositor ignores always-on-top, and does not say what covers a window.
        let unheld = matches!(event, Focused(false))
            && cfg!(target_os = "linux")
            && linux_session() == "wayland";
        if unheld || window.is_minimized().unwrap_or(false) {
            voice_host::stop_capture(app);
        }
    }
    hold_indicator(app);
}

/// Brings the shown window to the front of the ordinary ones, and Settings, when it is open, beside
/// and above it: summoning Orbiter must not cover its own Settings, nor come up unseen behind it.
/// Settings that would hide it, maximised for one, stays below and keeps its size. Shown
/// without focus, Orbiter comes up where the user last put it and neither window is moved (#377).
fn bring_forward(app: &tauri::AppHandle, focus: bool) {
    #[cfg(target_os = "linux")]
    {
        // `show` and `set_focus` are queued. Straight after them the window is not mapped yet, a
        // focus is dropped, and a raise of Settings would land before the raise of this one.
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(120), move || {
                use gtk::prelude::*;
                let shown = |label: &str| {
                    handle
                        .get_webview_window(label)
                        .and_then(|w| w.gtk_window().ok())
                        .filter(|w| w.is_visible())
                };
                let Some(main) = shown("main") else {
                    return;
                };
                if focus && !main.is_active() {
                    main.present();
                } else if let Some(surface) = main.window() {
                    surface.raise();
                }
                if settings_window::make_room(&handle, focus) {
                    if let Some(surface) = shown("settings").and_then(|w| w.window()) {
                        surface.raise();
                    }
                }
            });
        });
    }
    #[cfg(not(target_os = "linux"))]
    {
        // Tauri has no raise that leaves the keyboard alone. On top and straight back again leaves a
        // window at the front, where anything clicked later still covers it. One held there for the
        // microphone stays.
        let held = *app
            .state::<HeldOnTop>()
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let raise = |window: &tauri::WebviewWindow, held: bool| {
            let _ = keep_on_top(window, true);
            let _ = keep_on_top(window, held);
        };
        // Focus raises a window too, but it can be refused, which over a maximised Settings would
        // leave nothing to see.
        let above = settings_window::make_room(app, focus);
        if let Some(main) = app.get_webview_window("main").filter(|_| !focus || !above) {
            raise(&main, held.main);
        }
        if let Some(settings) = settings_window::on_screen(app).filter(|_| above) {
            raise(&settings, held.settings);
        }
    }
}

#[tauri::command]
fn load_data(db: State<Database>) -> Result<String, String> {
    let db = db.0.lock().map_err(|e| e.to_string())?;
    store::load_json(&db)
}

/// Saves the window's workspace without discarding what it has not seen.
///
/// The companion service also writes here, and the window builds its JSON before taking the lock,
/// so a plain overwrite loses any entry the service saved in between — which is how an imported
/// chat could reappear without the project it belonged to. Entries in storage that the window
/// neither sent nor says it removed are therefore kept.
#[tauri::command]
fn save_data(
    json: String,
    removed: Vec<String>,
    db: State<Database>,
    app: tauri::AppHandle,
) -> Result<(), String> {
    let value: serde_json::Value = serde_json::from_str(&json).map_err(|e| e.to_string())?;
    if !value["items"].is_array() {
        return Err("Invalid workspace data".into());
    }
    {
        let db = db.0.lock().map_err(|e| e.to_string())?;
        // Rows replace the single JSON cell, so the 2 MB ceiling on that cell is gone with it.
        store::save_window(&db, &value, &removed)?;
    }
    voice_host::sync_consent_from_store(&app);
    Ok(())
}

/// The port and this launch's token, over IPC, which only Orbiter's own windows can call.
#[tauri::command]
fn workspace_access(api: State<Option<Arc<workspace_api::Api>>>) -> Option<workspace_api::Access> {
    api.inner().as_ref().map(|api| api.access())
}

#[tauri::command]
fn service_info(
    app: tauri::AppHandle,
    service: State<Option<Arc<service::Service>>>,
) -> Option<service::ServiceInfo> {
    service.inner().as_ref().map(|s| service::info(&app, s))
}

#[tauri::command]
fn index_status(db: State<Database>) -> Result<store::IndexStatus, String> {
    let db = db.0.lock().map_err(|e| e.to_string())?;
    store::index_status(&db)
}

/// Find asks the same ranked index HTTP and MCP use. The window keeps folder matching.
#[tauri::command]
fn search_index(
    query: String,
    provider: String,
    scope: String,
    sort: String,
    db: State<Database>,
) -> Result<Vec<String>, String> {
    let db = db.0.lock().map_err(|e| e.to_string())?;
    let exclude_bots = scope == "project";
    let kind = match scope.as_str() {
        "chat" | "project" | "bot" => Some(scope),
        _ => None,
    };
    let hits = index::search(
        &db,
        &index::SearchQuery {
            text: query,
            provider: if provider.is_empty() || provider == "all" {
                None
            } else {
                Some(provider)
            },
            kind,
            exclude_bots,
            include_folder: true,
            sort: if sort == "alpha" {
                index::Sort::Alpha
            } else {
                index::Sort::Recent
            },
            ..index::SearchQuery::default()
        },
    )?;
    Ok(hits.into_iter().map(|hit| hit.id).collect())
}

/// Which providers may store message text, and how much is stored. Off for all by default.
#[tauri::command]
fn message_text_status(db: State<Database>) -> Result<Vec<message_text::ProviderText>, String> {
    let db = db.0.lock().map_err(|e| e.to_string())?;
    message_text::status(&db)
}

/// One provider at a time. Turning it off deletes that provider's text and keeps its chats.
#[tauri::command]
fn message_text_set(
    provider: String,
    on: bool,
    db: State<Database>,
) -> Result<Vec<message_text::ProviderText>, String> {
    let db = db.0.lock().map_err(|e| e.to_string())?;
    message_text::set_provider(&db, &provider, on).map_err(|fail| fail.message)
}

#[tauri::command]
fn recall(query: String, db: State<Database>) -> Result<message_text::Recall, String> {
    let db = db.0.lock().map_err(|e| e.to_string())?;
    message_text::recall(&db, &query, None, message_text::RECALL_LIMIT).map_err(|fail| fail.message)
}

#[tauri::command]
fn start_pairing(service: State<Option<Arc<service::Service>>>) -> Result<u64, String> {
    service
        .inner()
        .as_ref()
        .map(|s| service::open_pairing(s))
        .ok_or_else(|| "The companion service is not running.".to_string())
}

#[tauri::command]
fn stop_pairing(service: State<Option<Arc<service::Service>>>) {
    if let Some(service) = service.inner().as_ref() {
        service::close_pairing(service);
    }
}

/// Holds a Find prompt for Orbiter Link. The returned link is the chat with a one-time id; the
/// caller opens it. Nothing here opens a page.
#[tauri::command]
fn prime_handoff(
    app: tauri::AppHandle,
    service: State<Option<Arc<service::Service>>>,
    provider: String,
    url: String,
    prompt: String,
) -> Result<handoff::Queued, String> {
    let service = service
        .inner()
        .as_ref()
        .ok_or_else(|| "The companion service is not running.".to_string())?;
    service::hand_off(&app, service, &provider, &url, &prompt)
}

#[tauri::command]
fn prime_withdraw(service: State<Option<Arc<service::Service>>>, id: String) -> &'static str {
    match service.inner().as_ref() {
        Some(service) => service::withdraw_hand_off(service, &id),
        None => "gone",
    }
}

#[tauri::command]
fn rename_browser(origin: String, label: String, db: State<Database>) -> Result<(), String> {
    let db = db.0.lock().map_err(|error| error.to_string())?;
    service::rename_paired(&db, &origin, &label)
}

#[tauri::command]
fn unpair_browsers(
    app: tauri::AppHandle,
    service: State<Option<Arc<service::Service>>>,
) -> Result<(), String> {
    if let Some(service) = service.inner().as_ref() {
        service::close_pairing(service);
    }
    // Rotating the token is what actually revokes access; clearing the list alone would not.
    service::rotate_token(&app)
}

/// The install page is the one loopback address the window may open. Everything else stays
/// on an official provider host, so a command cannot be pointed at an arbitrary local port.
fn openable_url(url: &str) -> Result<String, String> {
    if matches!(
        url,
        "https://openrouter.ai/keys" | "https://platform.openai.com/api-keys"
    ) {
        return Ok(url.into());
    }
    if let Some(page) = service::install_page_url(url) {
        Ok(page)
    } else {
        Ok(providers::validate_official_url(url)?.to_string())
    }
}

#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    open::that_detached(openable_url(&url)?).map_err(|e| e.to_string())
}

/// Browsers this computer can launch. Names only: the path is not a preference.
#[derive(Serialize)]
struct ListedBrowser {
    name: String,
}

/// Source browsers Link recorded on indexed items. Names and profiles only.
/// A chat with no row is absent. Pairing keys are not items.
#[tauri::command]
fn source_browsers(db: State<Database>) -> Result<Vec<source_browser::ListedSource>, String> {
    let db = db.0.lock().map_err(|e| e.to_string())?;
    source_browser::list_items(&db)
}

#[tauri::command]
fn installed_browsers() -> Vec<ListedBrowser> {
    let mut listed = Vec::new();
    for browser in browsers::detect(browsers::current_os(), &browsers::Live) {
        if listed
            .iter()
            .any(|row: &ListedBrowser| row.name == browser.name)
        {
            continue;
        }
        listed.push(ListedBrowser { name: browser.name });
    }
    listed
}

/// Opens a provider link in a named browser. A browser that is not installed opens in the
/// system default instead, and the result says so.
#[tauri::command]
fn open_in_browser(
    url: String,
    browser: browsers::BrowserChoice,
) -> Result<browsers::Opened, String> {
    let target = openable_url(&url)?;
    let (name, profile) = browser.name_and_profile();
    browsers::open_installed(name, profile, &target)
}

#[tauri::command]
fn check_claude_desktop() -> Result<claude_desktop::ClaudeReport, String> {
    claude_desktop::check_default()
}

/// Check Claude Desktop's stdio config and repair it. A timestamped backup is written before
/// any change. A malformed file is left unchanged. The pairing token is not written.
#[tauri::command]
fn connect_claude_desktop() -> Result<claude_desktop::ClaudeReport, String> {
    claude_desktop::repair_default()
}

/// The copyable MCP URL and connection JSON. The token stays out of every file: it is only
/// returned here, for the Preferences action that copies the connection.
#[tauri::command]
fn mcp_link(service: State<Option<Arc<service::Service>>>) -> Result<service::McpLink, String> {
    let service = service
        .inner()
        .as_ref()
        .ok_or_else(|| "The companion service is not running.".to_string())?;
    service::mcp_link(service)
}

#[tauri::command]
fn open_folder(folder: String) -> Result<(), String> {
    open::that_detached(paths::project_folder(&folder)?).map_err(|e| e.to_string())
}

#[tauri::command]
async fn pick_folder(window: tauri::WebviewWindow) -> Result<Option<String>, String> {
    let picked = rfd::AsyncFileDialog::new()
        .set_parent(&dialog_parent(&window))
        .pick_folder()
        .await;
    Ok(picked.map(|handle| handle.path().to_string_lossy().into_owned()))
}

#[tauri::command]
async fn export_backup(
    window: tauri::WebviewWindow,
    json: String,
) -> Result<Option<String>, String> {
    serde_json::from_str::<serde_json::Value>(&json)
        .map_err(|_| "The backup is not valid JSON.".to_string())?;
    let dialog = rfd::AsyncFileDialog::new()
        .set_parent(&dialog_parent(&window))
        // The name in the dialog is new. Import accepts the same JSON under the older orbit-backup.json name.
        .set_file_name("orbiter-backup.json")
        .add_filter("Orbiter backup", &["json"]);
    let Some(handle) = dialog.save_file().await else {
        return Ok(None);
    };
    std::fs::write(handle.path(), json).map_err(|e| e.to_string())?;
    Ok(Some(handle.path().to_string_lossy().into_owned()))
}

fn export_filter(format: &str) -> (&'static str, &'static [&'static str]) {
    match format {
        "csv" => ("CSV", &["csv"]),
        "markdown" | "md" => ("Markdown", &["md"]),
        _ => ("Orbiter backup", &["json"]),
    }
}

#[tauri::command]
async fn export_index(
    window: tauri::WebviewWindow,
    format: String,
    db: State<'_, Database>,
) -> Result<Option<String>, String> {
    let document = {
        let db = db.0.lock().map_err(|e| e.to_string())?;
        store::load_value(&db)?
    };
    let exported_at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| since.as_millis() as i64)
        .unwrap_or(0);
    let (name, body) = export::export_index(&document, &format, exported_at)?;
    let (filter_name, extensions) = export_filter(&format);
    let dialog = rfd::AsyncFileDialog::new()
        .set_parent(&dialog_parent(&window))
        .set_file_name(&name)
        .add_filter(filter_name, extensions);
    let Some(handle) = dialog.save_file().await else {
        return Ok(None);
    };
    std::fs::write(handle.path(), body).map_err(|e| e.to_string())?;
    Ok(Some(handle.path().to_string_lossy().into_owned()))
}

#[tauri::command]
fn restore_index(json: String, db: State<'_, Database>) -> Result<serde_json::Value, String> {
    let db = db.0.lock().map_err(|e| e.to_string())?;
    let report = export::restore(&db, &json)?;
    Ok(serde_json::json!({
        "added": report.added,
        "filled": report.filled,
        "kept": report.kept,
        "notice": export::restore_notice(&report),
        "document": store::load_value(&db)?,
    }))
}

/// Settings asks the main webview to export, so the caller is not always the window in use.
fn dialog_parent(window: &tauri::WebviewWindow) -> tauri::WebviewWindow {
    window
        .get_webview_window("settings")
        .filter(|settings| settings.is_focused().unwrap_or(false))
        .unwrap_or_else(|| window.clone())
}

#[tauri::command]
async fn client_status(provider: String) -> Result<clients::ClientReport, String> {
    let client = clients::Client::from_provider(&provider).ok_or("Unknown coding tool.")?;
    tauri::async_runtime::spawn_blocking(move || clients::report(client, &provider).0)
        .await
        .map_err(|e| e.to_string())
}

#[derive(Serialize)]
struct LaunchResult {
    /// `launched` or `needs_setup`. `needs_setup` never starts the client.
    status: &'static str,
    message: String,
    client: clients::ClientReport,
}

fn needs_setup(client: clients::ClientReport, message: String) -> LaunchResult {
    LaunchResult {
        status: "needs_setup",
        message,
        client,
    }
}

fn launch_blocking(
    app: tauri::AppHandle,
    provider: String,
    folder: String,
) -> Result<LaunchResult, String> {
    let client = clients::Client::from_provider(&provider).ok_or("Unknown coding tool.")?;
    let dir = if folder.trim().is_empty() {
        paths::home_dir().ok_or("Could not find your home folder.")?
    } else {
        paths::project_folder(&folder)?
    };
    let (report, tool) = clients::report(client, &provider);
    let name = client.name();
    let Some(tool) = tool else {
        return Ok(needs_setup(report, format!("{name} is not installed. Install the official client, sign in with your subscription, then try again. The web version is available now.")));
    };
    match &report.auth {
        clients::AuthState::Subscription { .. } => {}
        clients::AuthState::ApiBilling { .. } => {
            return Ok(needs_setup(report, format!("{name} is signed in with an API key or another billed provider. Orbiter only launches it on a subscription sign-in. Sign out and sign in with your subscription, or use the web version.")))
        }
        clients::AuthState::SignedOut => {
            return Ok(needs_setup(report, format!("{name} is installed but not signed in. Sign in with your subscription in the tool, then try again.")))
        }
        clients::AuthState::Unknown { .. } => {
            return Ok(needs_setup(report, format!("Orbiter could not confirm that {name} uses your subscription, so it did not start it. Check its sign-in status, or use the web version.")))
        }
    }
    let job = terminal::Job {
        tool: &tool,
        args: &[],
        dir: &dir,
        path_env: clients::child_path(&tool),
    };
    let plan = if cfg!(target_os = "macos") {
        let script_dir = app
            .path()
            .app_cache_dir()
            .map_err(|e| e.to_string())?
            .join("launchers");
        let nonce = format!(
            "{:x}{:x}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        );
        terminal::mac_plan(terminal::Terminal::TerminalApp, &job, &script_dir, &nonce)?
    } else if cfg!(windows) {
        terminal::windows_plan(&job, true)?
    } else {
        let term = terminal::default_terminal().ok_or("No supported terminal was found. Install GNOME Terminal, Konsole, xfce4-terminal, kitty, Alacritty, WezTerm or xterm.")?;
        terminal::linux_plan(term, &job)?
    };
    terminal::spawn(&plan)?;
    Ok(LaunchResult {
        status: "launched",
        message: format!("{name} opened in a terminal using your subscription sign-in."),
        client: report,
    })
}

#[tauri::command]
async fn launch_code(
    app: tauri::AppHandle,
    provider: String,
    folder: String,
) -> Result<LaunchResult, String> {
    tauri::async_runtime::spawn_blocking(move || launch_blocking(app, provider, folder))
        .await
        .map_err(|e| e.to_string())?
}

pub(crate) fn show_window(app: &tauri::AppHandle) -> Option<tauri::WebviewWindow> {
    // Activating from a second launch or the Dock can turn the menu-bar companion into a regular app.
    #[cfg(target_os = "macos")]
    let _ = app.set_activation_policy(tauri::ActivationPolicy::Accessory);
    let window = app.get_webview_window("main")?;
    #[cfg(target_os = "linux")]
    focus_on_map(app, true);
    let away = !window.is_visible().unwrap_or(false) || window.is_minimized().unwrap_or(false);
    let _ = window.unminimize();
    dock::before_show(app, away);
    let _ = window.show();
    let _ = window.set_focus();
    bring_forward(app, true);
    Some(window)
}

fn reveal(app: &tauri::AppHandle) {
    if let Some(window) = show_window(app) {
        set_summon_open_all(app, true);
        let _ = window.emit("open-launcher", ());
    }
}

fn show_view(app: &tauri::AppHandle, view: &str) {
    if view == "settings" {
        settings_window::open(app);
        return;
    }
    if let Some(window) = show_window(app) {
        set_summon_open_all(app, false);
        let _ = window.emit("open-view", view);
    }
}

/// What Ctrl/Cmd+Shift+Space does. A hidden or minimised window is summoned onto All.
/// While the window is focused, a press opens All search unless it is already showing,
/// in which case the press hides the window. `already_open_all` is the webview's last
/// report, not a guess from the last summon. A visible window without focus is raised: it is an
/// ordinary window, so it may be buried under others, and hiding it would look like nothing happened.
#[derive(PartialEq, Debug)]
enum Summon {
    Reveal,
    OpenAll,
    Hide,
}

fn summon(visible: bool, minimized: bool, focused: bool, already_open_all: bool) -> Summon {
    if !visible || minimized || !focused {
        Summon::Reveal
    } else if already_open_all {
        Summon::Hide
    } else {
        Summon::OpenAll
    }
}

fn summon_log_line(
    decision: &Summon,
    visible: bool,
    minimized: bool,
    focused: bool,
    already_open_all: bool,
) -> String {
    format!(
        "Global shortcut ({SHORTCUT_LABEL}): {decision:?} (visible={visible}, minimized={minimized}, focused={focused}, already_open_all={already_open_all})"
    )
}

// Keep the primary webview (and its workspace listeners) alive while the
// preloaded Settings window exists. Explicit Quit still exits the process.
fn hide_companion(app: &tauri::AppHandle, away: Away) {
    set_summon_open_all(app, false);
    // Principle 8: the window is what shows the microphone is live, so it takes the capture with it.
    voice_host::stop_capture(app);
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let has_tray = app
        .try_state::<CapabilityState>()
        .and_then(|state| state.0.lock().ok().map(|caps| caps.tray))
        .unwrap_or(false);
    let hidden = has_tray && window.hide().is_ok();
    // Tauri does not know about a window voice showed, and leaves it up.
    #[cfg(windows)]
    let hidden = hidden && quiet(&window).map(|window| window.hide()).is_ok();
    if !hidden {
        // An unmapped window has no taskbar entry to bring it back.
        let _ = window.set_skip_taskbar(false);
        let _ = window.minimize();
    }
    dock::put_away(app);
    match away {
        Away::Collapse => sliver::collapse(app),
        Away::Hide => sliver::put_away(app),
        Away::Back => sliver::rail_away(app),
    }
}

fn toggle(app: &tauri::AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let visible = window.is_visible().unwrap_or(false);
    let minimized = window.is_minimized().unwrap_or(false);
    let focused = window.is_focused().unwrap_or(false);
    let already_open_all = app
        .try_state::<SummonState>()
        .is_some_and(|state| state.0.load(Ordering::Relaxed));
    let decision = summon(visible, minimized, focused, already_open_all);
    // #196: every press names the decision, so a grab that did nothing is not this line.
    eprintln!(
        "{}",
        summon_log_line(&decision, visible, minimized, focused, already_open_all)
    );
    match decision {
        Summon::Hide => hide_companion(app, Away::Collapse),
        Summon::OpenAll => {
            set_summon_open_all(app, true);
            let _ = window.emit("open-launcher", ());
        }
        Summon::Reveal => reveal(app),
    }
}

/// Parses a boolean answer from `dbus-send --print-reply` (`boolean true`) or `gdbus` (`(true,)`).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn parse_dbus_bool(output: &str) -> Option<bool> {
    let mut tokens = output.split_whitespace();
    while let Some(token) = tokens.next() {
        if token == "boolean" {
            return match tokens.next() {
                Some("true") => Some(true),
                Some("false") => Some(false),
                _ => None,
            };
        }
    }
    let trimmed = output.trim();
    if trimmed == "(true,)" || trimmed == "(<true>,)" {
        return Some(true);
    }
    if trimmed == "(false,)" || trimmed == "(<false>,)" {
        return Some(false);
    }
    None
}

/// Whether a Linux StatusNotifier host is available to render an AppIndicator tray icon.
/// `None` means the probe tool could not run, so the tray is not falsely disabled.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn status_notifier_host_available(
    watcher_has_owner: Option<bool>,
    host_registered: Option<bool>,
) -> bool {
    match watcher_has_owner {
        Some(false) => false,
        Some(true) => host_registered != Some(false),
        None => true,
    }
}

fn effective_tray(tray_built: bool, host_available: bool) -> bool {
    tray_built && host_available
}

fn should_skip_taskbar(tray: bool, shortcut: bool) -> bool {
    tray && shortcut
}

#[cfg(target_os = "linux")]
fn probe_watcher_owner() -> Option<bool> {
    use std::process::{Command, Stdio};
    let output = Command::new("dbus-send")
        .args([
            "--session",
            "--reply-timeout=1000",
            "--dest=org.freedesktop.DBus",
            "--type=method_call",
            "--print-reply",
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus.NameHasOwner",
            "string:org.kde.StatusNotifierWatcher",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    match output {
        Ok(out) if out.status.success() => parse_dbus_bool(&String::from_utf8_lossy(&out.stdout)),
        Ok(_) => Some(false),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let gdbus = Command::new("gdbus")
                .args([
                    "call",
                    "--session",
                    "--timeout",
                    "1",
                    "--dest",
                    "org.freedesktop.DBus",
                    "--object-path",
                    "/org/freedesktop/DBus",
                    "--method",
                    "org.freedesktop.DBus.NameHasOwner",
                    "org.kde.StatusNotifierWatcher",
                ])
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .output()
                .ok()?;
            if gdbus.status.success() {
                parse_dbus_bool(&String::from_utf8_lossy(&gdbus.stdout))
            } else {
                Some(false)
            }
        }
        Err(_) => None,
    }
}

#[cfg(target_os = "linux")]
fn probe_host_registered() -> Option<bool> {
    use std::process::{Command, Stdio};
    let output = Command::new("dbus-send")
        .args([
            "--session",
            "--reply-timeout=1000",
            "--dest=org.kde.StatusNotifierWatcher",
            "--type=method_call",
            "--print-reply",
            "/StatusNotifierWatcher",
            "org.freedesktop.DBus.Properties.Get",
            "string:org.kde.StatusNotifierWatcher",
            "string:IsStatusNotifierHostRegistered",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    match output {
        Ok(out) if out.status.success() => parse_dbus_bool(&String::from_utf8_lossy(&out.stdout)),
        Ok(_) => None,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let gdbus = Command::new("gdbus")
                .args([
                    "call",
                    "--session",
                    "--timeout",
                    "1",
                    "--dest",
                    "org.kde.StatusNotifierWatcher",
                    "--object-path",
                    "/StatusNotifierWatcher",
                    "--method",
                    "org.freedesktop.DBus.Properties.Get",
                    "org.kde.StatusNotifierWatcher",
                    "IsStatusNotifierHostRegistered",
                ])
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .output()
                .ok()?;
            if gdbus.status.success() {
                parse_dbus_bool(&String::from_utf8_lossy(&gdbus.stdout))
            } else {
                None
            }
        }
        Err(_) => None,
    }
}

#[cfg(target_os = "linux")]
fn linux_status_notifier_host_available() -> bool {
    let watcher = probe_watcher_owner();
    let host = if watcher == Some(true) {
        probe_host_registered()
    } else {
        None
    };
    status_notifier_host_available(watcher, host)
}

#[cfg(target_os = "linux")]
fn schedule_tray_host_recheck(app: tauri::AppHandle) {
    let _ = std::thread::Builder::new()
        .name("orbit-tray-host".into())
        .spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(4));
            if !linux_status_notifier_host_available() {
                return;
            }
            let skip = {
                let Some(state) = app.try_state::<CapabilityState>() else {
                    return;
                };
                let Ok(mut caps) = state.0.lock() else {
                    return;
                };
                caps.tray = true;
                should_skip_taskbar(caps.tray, caps.shortcut)
            };
            eprintln!("StatusNotifier host appeared: tray available");
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_skip_taskbar(skip);
                // Still waiting where a launch without a tray left it: the tray holds it now.
                if window.is_minimized().unwrap_or(false) {
                    let _ = window.hide();
                }
            }
        });
}

fn build_tray(app: &tauri::App) -> tauri::Result<()> {
    use tauri::menu::{MenuItem, PredefinedMenuItem};
    let item = |id: &str, label: &str| MenuItem::with_id(app, id, label, true, None::<&str>);
    let show = item("show", "Open Orbiter desktop")?;
    let new_chat = item("view:new", "New chat…")?;
    let find = item("view:find", "Find saved work…")?;
    let projects = item("view:projects", "Projects…")?;
    let preferences = item("view:settings", "Preferences…")?;
    let pair = item("pair", "Pair a browser…")?;
    let stop = item("stop", "Stop voice, Guide and Drive")?;
    let hide = item("hide", "Hide Orbiter")?;
    let quit = item("quit", "Quit Orbiter")?;
    let separator = PredefinedMenuItem::separator(app)?;
    let menu = tauri::menu::Menu::with_items(
        app,
        &[
            &show,
            &separator,
            &new_chat,
            &find,
            &projects,
            &separator,
            &preferences,
            &pair,
            &separator,
            &stop,
            &hide,
            &quit,
        ],
    )?;
    let mut tray = tauri::tray::TrayIconBuilder::with_id("orbit")
        // The extension toolbar says "Orbiter Link". This names the desktop app on hover.
        .tooltip("Orbiter desktop")
        .menu(&menu)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => reveal(app),
            "pair" => {
                // Opening the window on Preferences shows the countdown the browser has to answer.
                if let Some(service) = app
                    .state::<Option<Arc<service::Service>>>()
                    .inner()
                    .as_ref()
                {
                    service::open_pairing(service);
                }
                show_view(app, "settings");
            }
            // Reachable while Orbiter is hidden or behind the app Drive is working in.
            "stop" => drop(voice_host::stop_everything(app)),
            "hide" => hide_companion(app, Away::Hide),
            "quit" => app.exit(0),
            id => {
                if let Some(view) = id.strip_prefix("view:") {
                    show_view(app, view);
                }
            }
        })
        // Windows and macOS report icon clicks; a Linux AppIndicator tray reports none, so there the
        // menu's Open Orbiter desktop stays the way in.
        .on_tray_icon_event(|tray, event| {
            if let tauri::tray::TrayIconEvent::DoubleClick {
                button: tauri::tray::MouseButton::Left,
                ..
            } = event
            {
                reveal(tray.app_handle());
            }
        });
    // A menu opened by the first click swallows the second, and Windows tray menus belong on the
    // right button anyway. macOS keeps its menu-on-click convention, so it has no double-click.
    #[cfg(windows)]
    {
        tray = tray.show_menu_on_left_click(false);
    }
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app).map(|_| ())
}

#[cfg(windows)]
fn remove_window_border(window: &tauri::WebviewWindow) {
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE,
    };

    // Windows 11 outlines even undecorated windows. Older versions ignore this attribute.
    if let Ok(hwnd) = window.hwnd() {
        let color = DWMWA_COLOR_NONE;
        let _ = unsafe {
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR,
                std::ptr::from_ref(&color).cast(),
                std::mem::size_of_val(&color) as u32,
            )
        };
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--help" | "-h") => {
            println!("Usage: orbit [mcp | -h | --help | -V | --version]\nLaunch Orbiter or run the MCP server on standard input and output.");
            return;
        }
        Some("--version" | "-V") => {
            println!("Orbiter {}", env!("CARGO_PKG_VERSION"));
            return;
        }
        _ => {}
    }
    if args.first().map(String::as_str) == Some("mcp") {
        // Before Tauri, so a second `orbit mcp` is the server rather than a focus of the window.
        // Claude Desktop speaks to that process on stdin. It must not open the robot.
        std::process::exit(mcp::cli(&args[1..]));
    }
    desktop();
}

fn desktop() {
    tauri::Builder::default()
        // Must be registered first: a second launch focuses the running companion instead of starting another.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| reveal(app)))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state() != ShortcutState::Pressed {
                        return;
                    }
                    if shortcut == &move_shortcut() {
                        eprintln!("Global shortcut ({MOVE_SHORTCUT_LABEL}): MovePill");
                        if dock::is_on(app) {
                            dock::to_active(app);
                        } else {
                            let _ = app.emit("move-pill", ());
                        }
                    } else if shortcut == &summon_shortcut() {
                        toggle(app);
                    }
                })
                .build(),
        )
        // Managed here because a window can report a move before `setup` runs.
        .manage(HeldOnTop::default())
        .manage(dock::Dock::default())
        .manage(sliver::Sliver::default())
        .on_window_event(|window, event| {
            guard_indicator(window, event);
            dock::moved(window, event);
            if window.label() == "settings" {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    settings_window::remember(window);
                    let _ = window.hide();
                    let _ = window.emit("settings-hidden", ());
                }
                return;
            }
            if window.label() == "main" {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    hide_companion(window.app_handle(), Away::Hide);
                    return;
                }
            }
            // A blur is not a panel change; the webview reports those. Clearing here
            // keeps the next focused press on All instead of hiding a window that just came back.
            if let tauri::WindowEvent::Focused(false) = event {
                set_summon_open_all(window.app_handle(), false);
            }
        })
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            let live = app.path().app_data_dir()?;
            let mut lives: Vec<_> = std::iter::once(live.clone())
                .chain(paths::os_data_dir().ok())
                .collect();
            lives.dedup();
            let e2e = paths::e2e_workspace(
                std::env::var("ORBITER_E2E_PAIR").ok().as_deref(),
                std::env::var_os("ORBIT_DATA_DIR").as_deref(),
                &lives,
            )
            .unwrap_or_else(|error| {
                eprintln!("{error}");
                std::process::exit(2)
            });
            let data_path = e2e.clone().unwrap_or(live);
            std::fs::create_dir_all(&data_path)?;
            let db = Connection::open(data_path.join("orbit.sqlite"))?;
            db.execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE IF NOT EXISTS workspace (id INTEGER PRIMARY KEY, json TEXT NOT NULL);")?;
            app.manage(Database(Arc::new(Mutex::new(db))));

            let voice = voice_host::VoiceHost::new();
            voice.set_store_paths(
                data_path.join("orbit.sqlite"),
                data_path.join("models").join("stt"),
            );
            {
                let state: State<Database> = app.state();
                let consent = state.0.lock().ok().and_then(|db| {
                    store::load_settings(&db)
                        .ok()
                        .and_then(|settings| voice_host::consent_from_settings(&settings))
                });
                voice.load_consent(consent.as_deref());
            }
            app.manage(voice);
            voice_host::refresh_from_store(app.handle());

            // The extension can only reach Orbiter while it is running; a failure here must not stop
            // the window from opening, so it is reported and the service is simply absent.
            let service = {
                let state: State<Database> = app.state();
                let token = state.0.lock().ok().and_then(|db| service::prepare(&db).ok());
                match token {
                    Some(token) => service::start(&app.handle().clone(), token)
                        .inspect_err(|error| eprintln!("Companion service unavailable: {error}"))
                        .ok(),
                    None => {
                        eprintln!("Companion service unavailable: no pairing token");
                        None
                    }
                }
            };
            app.manage(service);

            // A separate listener from the companion service. A failure here must not stop the
            // window; the desktop falls back to the direct connection.
            let workspace = workspace_api::start(&app.handle().clone())
                .inspect_err(|error| eprintln!("Workspace service unavailable: {error}"))
                .ok();
            // Ordinary launches leave pairing closed until Preferences asks. The E2E harness
            // cannot click that control, so a launch on its throwaway folder is the only other
            // way in. The ready file is written there, so the harness pairs only with a process
            // that is provably using the folder it made, never one that fell back to the live one.
            if let Some(dir) = &e2e {
                let companion = app.state::<Option<Arc<service::Service>>>();
                if let (Some(service), Some(api)) = (companion.inner().as_ref(), &workspace) {
                    service::open_pairing(service);
                    let ready = serde_json::json!({
                        "workspace": dir,
                        "companion": service.port,
                        "api": api.port(),
                    });
                    std::fs::write(dir.join(paths::E2E_READY), ready.to_string())?;
                }
            }
            app.manage(workspace);

            let mut caps = base_capabilities();
            // A shortcut collision or an unsupported compositor must not prevent the companion from opening.
            match app.global_shortcut().register(summon_shortcut()) {
                Ok(()) => caps.shortcut = true,
                Err(error) => eprintln!("Global shortcut unavailable: {error}"),
            }
            match app.global_shortcut().register(move_shortcut()) {
                Ok(()) => caps.move_shortcut = true,
                Err(error) => eprintln!("Move shortcut unavailable: {error}"),
            }
            app.manage(PushToTalkHotkey(Mutex::new(talk_hotkey(app.handle()))));
            app.manage(PushToTalkId(Mutex::new(None)));
            if let Err(error) = bind_push_to_talk(app.handle()) {
                eprintln!("Push-to-talk unavailable: {error}");
            }
            let tray_built = match build_tray(app) {
                Ok(()) => true,
                Err(error) => {
                    eprintln!("Tray unavailable: {error}");
                    false
                }
            };
            #[cfg(target_os = "linux")]
            let host_available = if tray_built {
                let available = linux_status_notifier_host_available();
                if !available {
                    eprintln!("No StatusNotifier host: tray hidden, using the taskbar entry");
                }
                available
            } else {
                false
            };
            #[cfg(not(target_os = "linux"))]
            let host_available = tray_built;
            caps.tray = effective_tray(tray_built, host_available);
            {
                let state: State<Database> = app.state();
                let settings = state.0.lock().map_err(|e| e.to_string()).and_then(|db| store::load_settings(&db));
                let settings = settings.unwrap_or_else(|error| {
                    eprintln!("Docking on the default side, the saved one could not be read: {error}");
                    serde_json::Value::Null
                });
                dock::setup(app.handle(), &settings, caps.tray);
                caps.docks = dock::has_edges(app.handle());
                caps.layered = dock::layered(app.handle());
                sliver::setup(app.handle(), &settings, data_path.join("edge-sliver.json"));
            }
            if let Some(window) = app.get_webview_window("main") {
                #[cfg(windows)]
                remove_window_border(&window);
                // Without a tray or shortcut the taskbar/dock entry is the only reliable way back to a hidden window.
                if !should_skip_taskbar(caps.tray, caps.shortcut) {
                    let _ = window.set_skip_taskbar(false);
                }
                // The window starts hidden (tauri.conf.json). With no tray to call it from, it
                // waits minimised in the taskbar, which still covers nothing.
                if !caps.tray {
                    let _ = window.minimize();
                    let _ = window.show();
                }
            }
            app.manage(CapabilityState(Mutex::new(caps)));
            app.manage(SummonState(AtomicBool::new(false)));
            app.manage(model_clients::InFlight::default());
            // Principle 8: the global Esc hook is a keyboard capability. Arm it only after
            // the user has granted microphone consent, never unconditionally at startup.
            if app
                .state::<voice_host::VoiceHost>()
                .consent()
                .allows_mic()
            {
                app.state::<voice_host::VoiceHost>()
                    .arm_kill_switch(app.handle().clone());
            }
            #[cfg(target_os = "linux")]
            if tray_built && !host_available {
                schedule_tray_host_recheck(app.handle().clone());
            }
            #[cfg(windows)]
            if let Err(error) = os::windows::foreground::watch() {
                eprintln!("Dictation started from Orbiter will have no window to go to: {error}");
            }
            settings_snapshot::warm(app.handle());
            settings_window::setup(app.handle(),data_path.join("settings-window.json"));
            // An alpha.3 install recorded the old program path. A rename of that folder
            // would otherwise leave Claude Desktop starting a file that is no longer there.
            if let Err(error) = claude_desktop::retarget_retired_install() {
                eprintln!("Claude Desktop config was left as it is: {error}");
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![dock::set_dock, dock::dock_drag, sliver::set_sliver, sliver::sliver_look, sliver::sliver_hover, sliver::sliver_press, sliver::sliver_open, sliver::sliver_menu, sliver::sliver_nudge, sliver::sliver_drop, settings_window::show_settings, settings_snapshot::settings_snapshot, settings_snapshot::setup_dismiss, capabilities, load_data, save_data, open_url, open_in_browser, installed_browsers, source_browsers, open_folder, pick_folder, export_backup, export_index, restore_index, client_status, launch_code, service_info, workspace_access, index_status, search_index, message_text_status, message_text_set, recall, start_pairing, stop_pairing, prime_handoff, prime_withdraw, rename_browser, unpair_browsers, check_claude_desktop, connect_claude_desktop, mcp_link, screen_pointer, focused_point, reveal_pill, hide_window, set_all_search_open, push_to_talk_settings, set_push_to_talk_settings, update_manifest::fetch_update_manifest, update_channel::check_channel_update, model_clients::model_recipient, model_clients::model_route_intent, model_clients::model_cancel, model_clients::model_key_set, model_clients::model_key_present, model_clients::model_key_delete, model_commands::voice_settings_get, model_commands::voice_settings_save, model_commands::voice_consent_set, model_commands::model_list, model_commands::model_verify_key, model_commands::model_test, model_commands::disclosure_lines, stt::commands::stt_models, stt::commands::stt_model_download, stt::commands::stt_model_cancel, stt::commands::stt_model_remove, voice_host::drive::drive_browser, voice_host::drive::drive_start, voice_host::guide::guide_look, voice_host::guide::guide_start, voice_host::guide::guide_show, voice_host::guide::guide_hide, voice_host::voice_status, voice_host::voice_stop, voice_host::set_microphone_consent, voice_host::voice_ptt, voice_host::voice_send, voice_host::voice_run, voice_host::set_drive_open, voice_host::routines_load, voice_host::routines_save, voice_host::routines_path, voice_host::routines_begin, voice_host::routines_cancelled, voice_host::routines_run])
        .build(tauri::generate_context!())
        .expect("Could not start Orbiter")
        .run(|_app, _event| {
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = _event {
                reveal(_app);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::{
        effective_tray, held_on_top, move_shortcut, parse_dbus_bool, should_skip_taskbar,
        status_notifier_host_available, summon, summon_log_line, summon_shortcut, Held, Summon,
        SHORTCUT_LABEL,
    };

    #[test]
    fn only_an_open_microphone_holds_a_window_on_top() {
        let held = |main, settings| Held { main, settings };
        for focused in [false, true] {
            for clear in [false, true] {
                assert_eq!(held_on_top(false, focused, clear), held(false, false));
                assert!(held_on_top(true, focused, clear).main);
            }
        }
        assert_eq!(held_on_top(true, false, true), held(true, true));
        // Settings that would hide the indicator, or that is not the one in use, stays below.
        assert_eq!(held_on_top(true, false, false), held(true, false));
        assert_eq!(held_on_top(true, true, true), held(true, false));
    }

    #[test]
    fn the_summon_reveals_an_unfocused_window_and_hides_on_the_second_press() {
        assert_eq!(summon(false, false, false, false), Summon::Reveal);
        assert_eq!(summon(false, false, false, true), Summon::Reveal);
        assert_eq!(summon(true, true, false, false), Summon::Reveal);
        assert_eq!(summon(true, false, true, false), Summon::OpenAll);
        assert_eq!(summon(true, false, true, true), Summon::Hide);
        assert_eq!(summon(true, false, false, false), Summon::Reveal);
        assert_eq!(summon(true, false, false, true), Summon::Reveal);
    }

    #[test]
    fn the_shortcut_opens_all_after_the_user_leaves_it() {
        // Summon a hidden window onto All. A second press, with All still showing, hides.
        assert_eq!(summon(false, false, false, false), Summon::Reveal);
        assert_eq!(summon(true, false, true, true), Summon::Hide);

        // The webview reports All search closed for each of these. The window stays
        // visible and focused, and the press opens All instead of hiding the panel.
        for panel in [
            "Projects",
            "Settings",
            "New chat",
            "an open project",
            "Chats",
            "Projects scope",
            "Bots",
        ] {
            assert_eq!(summon(true, false, true, false), Summon::OpenAll, "{panel}");
        }
    }

    #[test]
    fn the_shortcut_still_logs_each_decision() {
        assert_eq!(
            summon_log_line(&Summon::OpenAll, true, false, true, false),
            format!("Global shortcut ({SHORTCUT_LABEL}): OpenAll (visible=true, minimized=false, focused=true, already_open_all=false)")
        );
        assert_eq!(
            summon_log_line(&Summon::Hide, true, false, true, true),
            format!("Global shortcut ({SHORTCUT_LABEL}): Hide (visible=true, minimized=false, focused=true, already_open_all=true)")
        );
        assert!(summon_log_line(&Summon::Reveal, false, false, false, false).contains("Reveal"));
    }

    #[test]
    fn the_move_shortcut_is_not_the_summon() {
        let summon = summon_shortcut();
        let place = move_shortcut();
        assert_ne!(summon, place);
        assert_ne!(summon.key, place.key);
    }

    #[test]
    fn status_notifier_host_detection_falls_back_to_taskbar_when_missing() {
        assert!(!status_notifier_host_available(Some(false), None));
        assert!(!status_notifier_host_available(Some(true), Some(false)));
        assert!(status_notifier_host_available(Some(true), Some(true)));
        assert!(status_notifier_host_available(Some(true), None));
        assert!(status_notifier_host_available(None, None));

        assert!(!effective_tray(true, false));
        assert!(effective_tray(true, true));
        assert!(!effective_tray(false, true));

        assert!(should_skip_taskbar(true, true));
        assert!(!should_skip_taskbar(false, true));
        assert!(!should_skip_taskbar(true, false));
        assert!(!should_skip_taskbar(false, false));
    }

    #[test]
    fn dbus_bool_parser_reads_dbus_send_and_gdbus_replies() {
        let dbus_true = "method return time=1.0 sender=org.freedesktop.DBus -> destination=:1.20 serial=3 reply_serial=2\n   boolean true\n";
        let dbus_variant_false = "method return time=1.0 sender=:1.6 -> destination=:1.22 serial=4 reply_serial=2\n   variant       boolean false\n";
        assert_eq!(parse_dbus_bool(dbus_true), Some(true));
        assert_eq!(parse_dbus_bool(dbus_variant_false), Some(false));
        assert_eq!(parse_dbus_bool("(true,)\n"), Some(true));
        assert_eq!(parse_dbus_bool("(false,)\n"), Some(false));
        assert_eq!(parse_dbus_bool("(<true>,)\n"), Some(true));
        assert_eq!(parse_dbus_bool("(<false>,)\n"), Some(false));
        assert_eq!(parse_dbus_bool(""), None);
    }
}
