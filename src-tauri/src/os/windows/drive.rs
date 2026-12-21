//! Windows Phase 1B only. The host pins the permitted foreground window,
//! supplies screen-pixel coordinates and reads live application parameters
//! (recipient, amount, document revision etc.) or refuses unsupported actions.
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
        let app = super::native::process_image_name(self.pid).map_err(|_| Stop::Stale)?;
        let hwnd = foreground(self.pid, self.window)?;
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
                        if GetAncestor(WindowFromPoint(pt), GA_ROOT) != hwnd {
                            return Err(Stop::Changed);
                        }
                        ui.ElementFromPoint(pt)
                    }
                    None => ui.GetFocusedElement(),
                }
                .map_err(|_| Stop::Stale)?;
                if el.CurrentProcessId().map_err(|_| Stop::Stale)? as u32 != self.pid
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
            let hwnd = foreground(self.pid, self.window)?;
            if let Event::MouseDown(_, xy) | Event::MouseUp(_, xy) | Event::Scroll(xy, ..) = event {
                let mut cursor = POINT::default();
                unsafe {
                    GetCursorPos(&mut cursor).map_err(|_| Stop::Unavailable)?;
                    if cursor != point(*xy)?
                        || GetAncestor(WindowFromPoint(cursor), GA_ROOT) != hwnd
                    {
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

fn foreground(pid: u32, window: u64) -> Result<HWND, Stop> {
    unsafe {
        let hwnd = GetForegroundWindow();
        let mut current = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut current));
        if pid == 0 || pid == std::process::id() || current != pid || hwnd.0 as u64 != window {
            return Err(Stop::Changed);
        }
        Ok(hwnd)
    }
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
                "control" => VK_CONTROL,
                "shift" => VK_SHIFT,
                "alt" => VK_MENU,
                "enter" => VK_RETURN,
                "tab" => VK_TAB,
                "space" => VK_SPACE,
                "backspace" => VK_BACK,
                "delete" => VK_DELETE,
                "escape" => VK_ESCAPE,
                s if s.len() == 1 && s.as_bytes()[0].is_ascii_alphanumeric() => {
                    VIRTUAL_KEY(s.as_bytes()[0].to_ascii_uppercase() as u16)
                }
                _ => return Err(Stop::Unavailable),
            };
            let mut flags = KEYBD_EVENT_FLAGS::default();
            if matches!(event, Event::KeyUp(_)) {
                flags |= KEYEVENTF_KEYUP;
            }
            if vk == VK_DELETE {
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
            for (delta, flags) in [(*dx, MOUSEEVENTF_HWHEEL), (*dy, MOUSEEVENTF_WHEEL)] {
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
        let event = match w.0 as u32 {
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN => {
                Some(Physical::MouseDown)
            }
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL => Some(Physical::Scroll),
            WM_MOUSEMOVE => Some(Physical::Move),
            _ => None,
        };
        if let Some(event) = event {
            observe(event, (*(l.0 as *const MSLLHOOKSTRUCT)).dwExtraInfo);
        }
    }
    CallNextHookEx(None, code, w, l)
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
