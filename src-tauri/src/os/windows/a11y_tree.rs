//! Windows UI Automation reader. Walks the control view under a deadline and node/depth caps.
//! Password fields are marked here; `a11y_tree::bound_tree` strips their values before return.

#![cfg(target_os = "windows")]

use crate::os::a11y_tree::{
    bound_tree, check_exclusions, deadline_exceeded, owner, A11yError, BoundingBox, TreeLimits,
    UiNode, UiTree, UiTreeReader,
};
use crate::os::capture::Exclusions;
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::Path;
use std::time::Instant;
use windows::Win32::Foundation::{CloseHandle, HWND, MAX_PATH, RECT};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationTreeWalker,
    IUIAutomationValuePattern, UIA_ValuePatternId, UIA_CONTROLTYPE_ID,
};
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

pub struct WindowsUiTreeReader {
    exclusions: Exclusions,
}

impl WindowsUiTreeReader {
    pub fn new(exclusions: Exclusions) -> Self {
        Self { exclusions }
    }
}

impl UiTreeReader for WindowsUiTreeReader {
    fn read_focused(&self, limits: TreeLimits) -> Result<UiTree, A11yError> {
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.0.is_null() {
            return Err(A11yError::Backend("there is no foreground window".into()));
        }
        self.read_hwnd(hwnd, limits)
    }

    fn read_window(&self, window: u64, limits: TreeLimits) -> Result<UiTree, A11yError> {
        self.read_hwnd(HWND(window as *mut _), limits)
    }
}

impl WindowsUiTreeReader {
    fn read_hwnd(&self, hwnd: HWND, limits: TreeLimits) -> Result<UiTree, A11yError> {
        let start = Instant::now();
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let uia: IUIAutomation =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
                    .map_err(|e| A11yError::Backend(format!("CUIAutomation failed: {e}")))?;
            let root = uia
                .ElementFromHandle(hwnd)
                .map_err(|e| A11yError::Backend(format!("ElementFromHandle failed: {e}")))?;
            let pid = root.CurrentProcessId().unwrap_or(0) as u32;
            let app_id = process_image_name(pid).unwrap_or_else(|_| "unknown".into());
            check_exclusions(&self.exclusions, &owner(&app_id, pid))?;
            let walker = uia
                .ControlViewWalker()
                .map_err(|e| A11yError::Backend(format!("ControlViewWalker failed: {e}")))?;
            let mut count = 0usize;
            let mut truncated = false;
            let node = walk(&walker, &root, 0, limits, start, &mut count, &mut truncated)?;
            if deadline_exceeded(start, limits) && count == 0 {
                return Err(A11yError::Timeout);
            }
            bound_tree(
                UiTree {
                    app_id,
                    pid,
                    truncated: truncated || deadline_exceeded(start, limits),
                    root: node,
                },
                limits,
            )
        }
    }
}

unsafe fn walk(
    walker: &IUIAutomationTreeWalker,
    element: &IUIAutomationElement,
    depth: u32,
    limits: TreeLimits,
    start: Instant,
    count: &mut usize,
    truncated: &mut bool,
) -> Result<UiNode, A11yError> {
    if deadline_exceeded(start, limits) {
        *truncated = true;
        return Err(A11yError::Timeout);
    }
    if *count >= limits.max_nodes {
        *truncated = true;
        return Ok(UiNode {
            role: "Element".into(),
            name: String::new(),
            value: None,
            bounds: None,
            password: false,
            children: vec![],
        });
    }
    *count += 1;
    let password = element
        .CurrentIsPassword()
        .map(|b| b.as_bool())
        .unwrap_or(false);
    let role = element
        .CurrentLocalizedControlType()
        .map(|s| s.to_string())
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            role_from_control_type(
                element
                    .CurrentControlType()
                    .unwrap_or(UIA_CONTROLTYPE_ID(0)),
            )
        });
    let name = element
        .CurrentName()
        .map(|s| s.to_string())
        .unwrap_or_default();
    let value = if password {
        None
    } else {
        element
            .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
            .ok()
            .and_then(|p| p.CurrentValue().ok())
            .map(|s| s.to_string())
            .filter(|s| !s.is_empty())
    };
    let bounds = element.CurrentBoundingRectangle().ok().map(rect_box);
    let mut children = Vec::new();
    if depth < limits.max_depth {
        if let Ok(mut child) = walker.GetFirstChildElement(element) {
            loop {
                if *count >= limits.max_nodes || deadline_exceeded(start, limits) {
                    *truncated = true;
                    break;
                }
                match walk(walker, &child, depth + 1, limits, start, count, truncated) {
                    Ok(node) => children.push(node),
                    Err(A11yError::Timeout) => {
                        *truncated = true;
                        break;
                    }
                    Err(_) => {}
                }
                match walker.GetNextSiblingElement(&child) {
                    Ok(next) => child = next,
                    Err(_) => break,
                }
            }
        }
    } else if walker.GetFirstChildElement(element).is_ok() {
        *truncated = true;
    }
    Ok(UiNode {
        role,
        name,
        value,
        bounds,
        password,
        children,
    })
}

fn rect_box(r: RECT) -> BoundingBox {
    BoundingBox {
        x: r.left,
        y: r.top,
        width: (r.right - r.left).max(0),
        height: (r.bottom - r.top).max(0),
    }
}

fn role_from_control_type(id: UIA_CONTROLTYPE_ID) -> String {
    match id.0 {
        50000 => "Button",
        50001 => "Calendar",
        50002 => "CheckBox",
        50003 => "ComboBox",
        50004 => "Edit",
        50005 => "Hyperlink",
        50006 => "Image",
        50007 => "ListItem",
        50008 => "List",
        50009 => "Menu",
        50010 => "MenuBar",
        50011 => "MenuItem",
        50012 => "ProgressBar",
        50013 => "RadioButton",
        50014 => "ScrollBar",
        50015 => "Slider",
        50016 => "Spinner",
        50017 => "StatusBar",
        50018 => "Tab",
        50019 => "TabItem",
        50020 => "Text",
        50021 => "ToolBar",
        50022 => "ToolTip",
        50023 => "Tree",
        50024 => "TreeItem",
        50025 => "Custom",
        50026 => "Group",
        50027 => "Thumb",
        50028 => "DataGrid",
        50029 => "DataItem",
        50030 => "Document",
        50031 => "SplitButton",
        50032 => "Window",
        50033 => "Pane",
        50034 => "Header",
        50035 => "HeaderItem",
        50036 => "Table",
        50037 => "TitleBar",
        50038 => "Separator",
        _ => "Element",
    }
    .into()
}

fn process_image_name(pid: u32) -> Result<String, A11yError> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)
            .map_err(|e| A11yError::Backend(format!("OpenProcess({pid}) failed: {e}")))?;
        let mut buf = [0u16; MAX_PATH as usize];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            windows::core::PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(handle);
        ok.map_err(|e| A11yError::Backend(format!("QueryFullProcessImageNameW failed: {e}")))?;
        let path = OsString::from_wide(&buf[..len as usize]);
        Path::new(&path)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .filter(|n| !n.is_empty())
            .ok_or_else(|| A11yError::Backend("the process has no executable file name".into()))
    }
}
