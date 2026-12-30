//! Windows Phase 1B only. The host pins the permitted foreground window,
//! supplies screen-pixel coordinates and reads live application parameters
//! (recipient, amount, document revision etc.) or refuses unsupported actions.
use super::packaged::{self, Pinned, Win};
use super::shell;
use crate::assist::drive::{
    input::{Event, Monitor, Physical, EVENT_TAG},
    Desktop, Effect, Stop, Target,
};
use freefall_lines::Command;
use std::{cell::RefCell, thread};
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
    System::{
        Com::{CoCreateInstance, CLSCTX_INPROC_SERVER},
        Ole::SafeArrayDestroy,
        Threading::GetCurrentThreadId,
    },
    UI::{
        Accessibility::{CUIAutomation, IUIAutomation},
        Input::KeyboardAndMouse::*,
        WindowsAndMessaging::*,
    },
};

/// Construct on a COM-initialized worker. No static grant or default scope.
pub struct WindowsDesktop<F> {
    pub pid: u32,
    pub window: u64,
    pub parameters: F,
}

impl<F: FnMut(&Command) -> Result<(Effect, String), Stop>> Desktop for WindowsDesktop<F> {
    type Guard = Hooks;
    fn observe(&mut self, monitor: Monitor) -> Result<Hooks, Stop> {
        Hooks::start(monitor)
    }

    fn resolve(&mut self, c: &Command, _refresh: bool) -> Result<Target, Stop> {
        // Never retain a UIA reference across a prompt or even a keystroke.
        let (effect, parameters) = (self.parameters)(c)?;
        if parameters.trim().is_empty() {
            return Err(Stop::Invalid);
        }
        let (pinned, app) = foreground(self.pid, self.window)?;
        // A frame is owned by the host of every packaged app. The approval names the one inside.
        let app = if packaged::is_frame_host(&app) {
            shell::app_in(&shell::frame(pinned.win, &image_name))
                .ok_or(Stop::Stale)?
                .app_name
        } else {
            app
        };
        let mut points = vec![];
        if c.args.contains_key("x") {
            points.push(point((c.int("x"), c.int("y")))?);
        }
        if c.verb == "drag" {
            points.push(point((c.int("x1"), c.int("y1")))?);
            points.push(point((c.int("x2"), c.int("y2")))?);
        }
        let mut identities = Vec::new();
        unsafe {
            let ui: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
                .map_err(|_| Stop::Unavailable)?;
            let locations: Vec<_> = if points.is_empty() {
                vec![None]
            } else {
                points.into_iter().map(Some).collect()
            };
            for location in locations {
                let el = match location {
                    Some(pt) => {
                        if !owns_point(&pinned, pt) {
                            return Err(Stop::Changed);
                        }
                        ui.ElementFromPoint(pt)
                    }
                    None => ui.GetFocusedElement(),
                }
                .map_err(|_| Stop::Stale)?;
                if !pinned.owns_process(el.CurrentProcessId().map_err(|_| Stop::Stale)? as u32)
                    || el.CurrentIsPassword().map_err(|_| Stop::Stale)?.as_bool()
                    || !el.CurrentIsEnabled().map_err(|_| Stop::Stale)?.as_bool()
                {
                    return Err(Stop::Invalid);
                }
                let ids = el.GetRuntimeId().map_err(|_| Stop::Stale)?;
                if ids.is_null() {
                    return Err(Stop::Stale);
                }
                let identity = super::native::read_runtime_id(ids);
                let _ = SafeArrayDestroy(ids);
                let id = identity.ok_or(Stop::Stale)?;
                let name = el.CurrentName().map_err(|_| Stop::Stale)?.to_string();
                identities.push((id, name));
            }
        }
        Ok(Target {
            app: format!("{app} ({})", self.pid),
            window: self.window.to_string(),
            element: format!("{identities:?}"),
            effect,
            parameters,
        })
    }

    fn post(&mut self, event: &Event, tag: u32, expected: Option<&Target>) -> Result<(), Stop> {
        if tag != EVENT_TAG {
            return Err(Stop::Invalid);
        }
        let inputs = encode(event)?;
        if expected.is_some() {
            let (pinned, _) = foreground(self.pid, self.window)?;
            if let Event::MouseDown(_, xy) | Event::MouseUp(_, xy) | Event::Scroll(xy, ..) = event {
                let mut cursor = POINT::default();
                unsafe {
                    GetCursorPos(&mut cursor).map_err(|_| Stop::Unavailable)?;
                    if cursor != point(*xy)? || !owns_point(&pinned, cursor) {
                        return Err(Stop::Changed);
                    }
                }
            }
        }
        let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) } as usize;
        if sent != inputs.len() {
            // A partial Unicode batch can end on a key-down.
            if matches!(event, Event::Type(_)) && sent % 2 == 1 {
                unsafe {
                    SendInput(&inputs[sent..=sent], std::mem::size_of::<INPUT>() as i32);
                }
            }
            return Err(Stop::PostFailed);
        }
        Ok(())
    }
}

impl<F: FnMut(&Command) -> Result<(Effect, String), Stop>> crate::assist::drive::stage::Hands
    for WindowsDesktop<F>
{
    fn pin(&mut self, pid: u32, window: u64) {
        (self.pid, self.window) = (pid, window);
    }
}

/// The pinned window as it is now, and the executable that owns it. `Changed` unless it, or the
/// packaged app inside it, is in front.
fn foreground(pid: u32, window: u64) -> Result<(Pinned, String), Stop> {
    let win = Win { window, pid };
    let image = image_name(pid).ok_or(Stop::Stale)?;
    let hosted = if packaged::is_frame_host(&image) {
        shell::hosted(win)
    } else {
        Vec::new()
    };
    let pinned = Pinned { win, hosted };
    let front = shell::win(unsafe { GetForegroundWindow() });
    let owner = shell::win(HWND(window as *mut _)).pid;
    if !pinned.is_front(front, owner, std::process::id()) {
        return Err(Stop::Changed);
    }
    Ok((pinned, image))
}
fn owns_point(pinned: &Pinned, pt: POINT) -> bool {
    let (hit, root) = unsafe {
        let hit = WindowFromPoint(pt);
        (hit, GetAncestor(hit, GA_ROOT))
    };
    pinned.owns_point(shell::win(hit), shell::win(root))
}
fn image_name(pid: u32) -> Option<String> {
    super::native::process_image_name(pid).ok()
}
fn point((x, y): (i64, i64)) -> Result<POINT, Stop> {
    Ok(POINT {
        x: x.try_into().map_err(|_| Stop::Invalid)?,
        y: y.try_into().map_err(|_| Stop::Invalid)?,
    })
}
fn encode(event: &Event) -> Result<Vec<INPUT>, Stop> {
    let key = |vk, scan, flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                dwExtraInfo: EVENT_TAG as usize,
                ..Default::default()
            },
        },
    };
    let mouse = |dx, dy, flags, data| INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                dwFlags: flags,
                mouseData: data,
                dwExtraInfo: EVENT_TAG as usize,
                ..Default::default()
            },
        },
    };
    Ok(match event {
        Event::Type(ch) => ch
            .encode_utf16(&mut [0; 2])
            .iter()
            .flat_map(|&unit| {
                [
                    key(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE),
                    key(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP),
                ]
            })
            .collect(),
        Event::KeyDown(k) | Event::KeyUp(k) => {
            let vk = match k.as_str() {
                // Canonical freefall-lines names: there `delete` is Backspace.
                "control" => VK_CONTROL,
                "shift" => VK_SHIFT,
                "option" => VK_MENU,
                "return" => VK_RETURN,
                "tab" => VK_TAB,
                "space" => VK_SPACE,
                "delete" => VK_BACK,
                "forwarddelete" => VK_DELETE,
                "escape" => VK_ESCAPE,
                "home" => VK_HOME,
                "end" => VK_END,
                "pageup" => VK_PRIOR,
                "pagedown" => VK_NEXT,
                "left" => VK_LEFT,
                "right" => VK_RIGHT,
                "up" => VK_UP,
                "down" => VK_DOWN,
                s if s.len() == 1 && s.as_bytes()[0].is_ascii_alphanumeric() => {
                    VIRTUAL_KEY(s.as_bytes()[0].to_ascii_uppercase() as u16)
                }
                _ => return Err(Stop::Unavailable),
            };
            let mut flags = KEYBD_EVENT_FLAGS::default();
            if matches!(event, Event::KeyUp(_)) {
                flags |= KEYEVENTF_KEYUP;
            }
            if [
                VK_DELETE, VK_HOME, VK_END, VK_PRIOR, VK_NEXT, VK_LEFT, VK_RIGHT, VK_UP, VK_DOWN,
            ]
            .contains(&vk)
            {
                flags |= KEYEVENTF_EXTENDEDKEY;
            }
            vec![key(vk, 0, flags)]
        }
        Event::Move(xy) => {
            let pt = point(*xy)?;
            let normalize = |v: i32, origin, size| unsafe {
                let offset = i64::from(v) - i64::from(GetSystemMetrics(origin));
                let extent = i64::from(GetSystemMetrics(size));
                if !(0..extent).contains(&offset) {
                    return Err(Stop::Changed);
                }
                Ok(((offset * 65536 + 32768) / extent) as i32)
            };
            vec![mouse(
                normalize(pt.x, SM_XVIRTUALSCREEN, SM_CXVIRTUALSCREEN)?,
                normalize(pt.y, SM_YVIRTUALSCREEN, SM_CYVIRTUALSCREEN)?,
                MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                0,
            )]
        }
        Event::MouseDown(button, _) | Event::MouseUp(button, _) => {
            let flags = match (button.as_str(), matches!(event, Event::MouseDown(..))) {
                ("left", true) => MOUSEEVENTF_LEFTDOWN,
                ("left", false) => MOUSEEVENTF_LEFTUP,
                ("middle", true) => MOUSEEVENTF_MIDDLEDOWN,
                ("middle", false) => MOUSEEVENTF_MIDDLEUP,
                ("right", true) => MOUSEEVENTF_RIGHTDOWN,
                ("right", false) => MOUSEEVENTF_RIGHTUP,
                _ => return Err(Stop::Invalid),
            };
            vec![mouse(0, 0, flags, 0)]
        }
        Event::Scroll(_, dx, dy) => {
            let mut out = vec![];
            // The line's positive Y scrolls down the page. A positive wheel delta scrolls up.
            let up = dy.checked_neg().ok_or(Stop::Invalid)?;
            for (delta, flags) in [(*dx, MOUSEEVENTF_HWHEEL), (up, MOUSEEVENTF_WHEEL)] {
                if delta != 0 {
                    out.push(mouse(
                        0,
                        0,
                        flags,
                        i32::try_from(delta).map_err(|_| Stop::Invalid)? as u32,
                    ));
                }
            }
            out
        }
    })
}

// Low-level hooks run on their installing thread. Store only event categories,
// never the user's text, and always forward the event.
thread_local! {static ACTIVE:RefCell<Option<Monitor>>=const{RefCell::new(None)};}
unsafe extern "system" fn keyboard(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == 0 && matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN) {
        let info = &*(l.0 as *const KBDLLHOOKSTRUCT);
        let event = if info.vkCode == VK_ESCAPE.0 as u32 {
            Physical::Escape
        } else {
            Physical::KeyDown
        };
        observe(event, info.dwExtraInfo);
    }
    CallNextHookEx(None, code, w, l)
}
unsafe extern "system" fn pointer(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == 0 {
        let info = &*(l.0 as *const MSLLHOOKSTRUCT);
        let event = match w.0 as u32 {
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN => {
                Some(if over_orbiter(info.pt) {
                    Physical::OwnClick
                } else {
                    Physical::MouseDown
                })
            }
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL => Some(Physical::Scroll),
            WM_MOUSEMOVE => Some(Physical::Move),
            _ => None,
        };
        if let Some(event) = event {
            observe(event, info.dwExtraInfo);
        }
    }
    CallNextHookEx(None, code, w, l)
}
/// The page in Orbiter's window belongs to the web view's process, so the top window is what counts.
fn over_orbiter(pt: POINT) -> bool {
    let root = unsafe { GetAncestor(WindowFromPoint(pt), GA_ROOT) };
    shell::win(root).pid == std::process::id()
}
fn observe(event: Physical, extra: usize) {
    ACTIVE.with(|slot| {
        if let Some(monitor) = slot.borrow_mut().as_mut() {
            monitor.observe(event, u32::try_from(extra).unwrap_or_default());
        }
    });
}
pub struct Hooks(u32, Option<thread::JoinHandle<()>>);
impl Hooks {
    fn start(monitor: Monitor) -> Result<Self, Stop> {
        let (tx, rx) = std::sync::mpsc::channel();
        let join = thread::Builder::new()
            .name("drive-monitor".into())
            .spawn(move || unsafe {
                let mut msg = MSG::default();
                let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
                ACTIVE.with(|slot| slot.replace(Some(monitor)));
                let Ok(keys) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard), None, 0) else {
                    return;
                };
                if let Ok(mouse) = SetWindowsHookExW(WH_MOUSE_LL, Some(pointer), None, 0) {
                    if tx.send(GetCurrentThreadId()).is_ok() {
                        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                            let _ = TranslateMessage(&msg);
                            DispatchMessageW(&msg);
                        }
                    }
                    let _ = UnhookWindowsHookEx(mouse);
                }
                let _ = UnhookWindowsHookEx(keys);
            })
            .map_err(|_| Stop::Unavailable)?;
        let id = rx.recv().map_err(|_| Stop::Unavailable)?;
        Ok(Self(id, Some(join)))
    }
}
impl Drop for Hooks {
    fn drop(&mut self) {
        if unsafe { PostThreadMessageW(self.0, WM_QUIT, WPARAM(0), LPARAM(0)) }.is_ok() {
            if let Some(join) = self.1.take() {
                let _ = join.join();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positive_y_scrolls_down_the_page() {
        let inputs = encode(&Event::Scroll((1, 2), 0, 120)).unwrap();
        assert_eq!(unsafe { inputs[0].Anonymous.mi.mouseData } as i32, -120);
    }

    #[test]
    fn parsed_key_names_reach_the_key_the_line_named() {
        use freefall_lines::keys::normalize_key;
        for (name, vk) in [
            ("backspace", VK_BACK),
            ("delete", VK_DELETE),
            ("enter", VK_RETURN),
            ("alt", VK_MENU),
            ("pagedown", VK_NEXT),
        ] {
            let key = normalize_key(name, true).unwrap();
            let inputs = encode(&Event::KeyDown(key)).unwrap();
            assert_eq!(unsafe { inputs[0].Anonymous.ki.wVk }, vk, "{name}");
        }
    }

    #[test]
    fn every_native_edge_including_surrogates_and_releases_is_tagged() {
        for event in [
            Event::Type('🪐'),
            Event::KeyDown("control".into()),
            Event::KeyUp("control".into()),
            Event::MouseDown("left".into(), (1, 2)),
            Event::MouseUp("left".into(), (1, 2)),
            Event::Scroll((1, 2), 120, -120),
        ] {
            let inputs = encode(&event).unwrap();
            if matches!(event, Event::Type(_)) {
                assert_eq!(inputs.len(), 4);
            }
            for input in inputs {
                let extra = unsafe {
                    match input.r#type {
                        INPUT_MOUSE => input.Anonymous.mi.dwExtraInfo,
                        INPUT_KEYBOARD => input.Anonymous.ki.dwExtraInfo,
                        _ => panic!("unexpected input type"),
                    }
                };
                assert_eq!(extra, 0x05C7D1FE);
            }
        }
    }
}
