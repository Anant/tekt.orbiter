//! macOS AX tree reader. One call to the application brings back everything about a control but its
//! text, which is a second call that a secure field never gets. It needs the Accessibility
//! permission and never asks for it: a read is not the place for a system prompt (principle 8).
//!
//! The switcher lists applications here, not windows, so the id `read_window` takes is a process id
//! and the window read is the one that application would type into.

use super::focus::app_id_from_path;
use crate::os::a11y_tree::{check_exclusions, owner, A11yError, TreeLimits, UiTree, UiTreeReader};
use crate::os::capture::Exclusions;
use crate::os::tree_rows::Text;

pub fn mac_ui_tree_reader(exclusions: Exclusions) -> Box<dyn UiTreeReader> {
    Box::new(MacUiTreeReader { exclusions })
}

pub struct MacUiTreeReader {
    exclusions: Exclusions,
}

impl MacUiTreeReader {
    fn read(&self, pid: Option<u64>, limits: TreeLimits) -> Result<UiTree, A11yError> {
        #[cfg(target_os = "macos")]
        {
            ax::read(&self.exclusions, pid, limits)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (pid, limits);
            Err(A11yError::Unsupported(
                "the AX tree reader is only available on macOS",
            ))
        }
    }
}

impl UiTreeReader for MacUiTreeReader {
    fn read_focused(&self, limits: TreeLimits) -> Result<UiTree, A11yError> {
        self.read(None, limits)
    }

    fn read_window(&self, window: u64, limits: TreeLimits) -> Result<UiTree, A11yError> {
        self.read(Some(window), limits)
    }
}

/// An attribute as it came back. "It has none" and "it did not say" are different answers: a text
/// field that did not say whether it is secure has to be taken for one that is.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Said {
    Text(String),
    Nothing,
    Failed(i32),
}

impl Said {
    fn text(self) -> String {
        match self {
            Self::Text(text) => text,
            _ => String::new(),
        }
    }
}

const NO_VALUE: i32 = -25212;
const ATTRIBUTE_UNSUPPORTED: i32 = -25205;

/// What an AX error stands for in the place of a value.
fn refused(error: i32) -> Said {
    match error {
        NO_VALUE | ATTRIBUTE_UNSUPPORTED => Said::Nothing,
        other => Said::Failed(other),
    }
}

/// The role under the name UI Automation uses, which is what Drive's rules read, and whether it is
/// a password field. `None` when the control did not say.
fn identify(role: Said, subrole: &Said) -> Option<(&'static str, bool)> {
    let Said::Text(role) = role else {
        return None;
    };
    let secure = "AXSecureTextField";
    if role == secure || matches!(subrole, Said::Text(kind) if kind == secure) {
        return Some(("edit", true));
    }
    let takes_text = ["AXTextField", "AXTextArea", "AXComboBox"].contains(&role.as_str());
    if takes_text && matches!(subrole, Said::Failed(_)) {
        return None;
    }
    let name = match role.as_str() {
        "AXTextField" | "AXTextArea" => "edit",
        "AXComboBox" | "AXPopUpButton" => "combo box",
        "AXStaticText" | "AXHeading" => "text",
        "AXButton" | "AXMenuButton" | "AXDisclosureTriangle" => "button",
        "AXCheckBox" => "check box",
        "AXRadioButton" if matches!(subrole, Said::Text(kind) if kind == "AXTabButton") => {
            "tab item"
        }
        "AXRadioButton" => "radio button",
        "AXTabGroup" => "tab",
        "AXLink" => "link",
        "AXImage" => "image",
        "AXWindow" | "AXSheet" | "AXDrawer" => "window",
        "AXWebArea" => "document",
        "AXMenuBar" => "menu bar",
        "AXMenu" => "menu",
        "AXMenuItem" | "AXMenuBarItem" => "menu item",
        "AXList" => "list",
        "AXTable" | "AXGrid" => "table",
        "AXOutline" | "AXBrowser" => "tree",
        "AXRow" if matches!(subrole, Said::Text(kind) if kind == "AXOutlineRow") => "tree item",
        "AXRow" => "list item",
        "AXCell" => "data item",
        "AXSlider" => "slider",
        "AXIncrementor" => "spinner",
        "AXScrollBar" => "scroll bar",
        "AXProgressIndicator" | "AXBusyIndicator" | "AXLevelIndicator" => "progress bar",
        "AXToolbar" => "tool bar",
        "AXSplitter" => "separator",
        "AXHelpTag" => "tool tip",
        "AXGroup" | "AXScrollArea" | "AXSplitGroup" | "AXLayoutArea" | "AXRadioGroup"
        | "AXPopover" | "AXColumn" => "group",
        // Every step on it or inside it asks.
        _ => "element",
    };
    Some((name, false))
}

/// AppKit keeps a label's words in its value and leaves it untitled.
fn text_of(role: &str, name: &str) -> Text {
    match role {
        "edit" | "combo box" => Text::Value,
        "text" if name.is_empty() => Text::Name,
        _ => Text::None,
    }
}

/// The bundle id the switcher uses, and the name a person would write in the exclusion list. The
/// name comes from the path the kernel gives, so an application without one is refused.
fn check(
    exclusions: &Exclusions,
    pid: u32,
    path: &str,
    bundle: Option<&str>,
) -> Result<String, A11yError> {
    let name = if path.is_empty() {
        String::new()
    } else {
        app_id_from_path(path)
    };
    check_exclusions(exclusions, &owner(name.as_str(), pid))?;
    if let Some(bundle) = bundle {
        check_exclusions(exclusions, &owner(bundle, pid))?;
    }
    Ok(bundle.map_or(name, String::from))
}

/// `/Applications/X.app` out of `/Applications/X.app/Contents/MacOS/X`.
fn bundle_path(path: &str) -> Option<&str> {
    let at = path.find(".app/")?;
    Some(&path[..at + ".app".len()])
}

#[cfg(target_os = "macos")]
pub(super) mod ax {
    use super::*;
    use crate::os::a11y_tree::{bound_tree, BoundingBox};
    use crate::os::tree_rows::{read_listed, Facts, Source, MAX_ROW, MAX_TEXT};
    use std::cell::Cell;
    use std::ffi::c_void;
    use std::ptr;
    use std::time::Instant;

    pub type Ref = *const c_void;
    pub type Element = *mut c_void;

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        pub fn AXIsProcessTrusted() -> bool;
        fn AXUIElementCreateSystemWide() -> Element;
        fn AXUIElementCreateApplication(pid: i32) -> Element;
        fn AXUIElementCopyAttributeValue(element: Element, attribute: Ref, value: *mut Ref) -> i32;
        fn AXUIElementCopyMultipleAttributeValues(
            element: Element,
            attributes: Ref,
            options: u32,
            values: *mut Ref,
        ) -> i32;
        fn AXUIElementGetPid(element: Element, pid: *mut i32) -> i32;
        fn AXUIElementCopyElementAtPosition(
            element: Element,
            x: f32,
            y: f32,
            found: *mut Element,
        ) -> i32;
        fn AXUIElementSetMessagingTimeout(element: Element, seconds: f32) -> i32;
        fn AXUIElementGetTypeID() -> usize;
        fn AXValueGetTypeID() -> usize;
        fn AXValueGetValue(value: Ref, kind: u32, out: *mut c_void) -> u8;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        static kCFTypeArrayCallBacks: c_void;
        fn CFRetain(cf: Ref) -> Ref;
        fn CFRelease(cf: Ref);
        fn CFGetTypeID(cf: Ref) -> usize;
        fn CFEqual(one: Ref, other: Ref) -> u8;
        fn CFHash(cf: Ref) -> usize;
        fn CFBooleanGetTypeID() -> usize;
        fn CFBooleanGetValue(boolean: Ref) -> u8;
        fn CFStringGetTypeID() -> usize;
        fn CFStringCreateWithBytes(
            alloc: Ref,
            bytes: *const u8,
            len: isize,
            encoding: u32,
            external: bool,
        ) -> Ref;
        fn CFStringGetLength(text: Ref) -> isize;
        fn CFStringGetBytes(
            text: Ref,
            range: Range,
            encoding: u32,
            loss: u8,
            external: u8,
            buffer: *mut u8,
            size: isize,
            used: *mut isize,
        ) -> isize;
        fn CFNumberGetTypeID() -> usize;
        fn CFNumberGetValue(number: Ref, kind: isize, out: *mut c_void) -> u8;
        fn CFArrayGetTypeID() -> usize;
        fn CFArrayCreate(alloc: Ref, values: *const Ref, len: isize, calls: *const c_void) -> Ref;
        fn CFArrayGetCount(array: Ref) -> isize;
        fn CFArrayGetValueAtIndex(array: Ref, at: isize) -> Ref;
        fn CFURLCreateFromFileSystemRepresentation(
            alloc: Ref,
            path: *const u8,
            len: isize,
            directory: u8,
        ) -> Ref;
        fn CFBundleCreate(alloc: Ref, url: Ref) -> Ref;
        fn CFBundleGetIdentifier(bundle: Ref) -> Ref;
    }

    extern "C" {
        fn proc_pidpath(pid: i32, buffer: *mut c_void, size: u32) -> i32;
    }

    #[repr(C)]
    struct Range {
        location: isize,
        length: isize,
    }

    #[repr(C)]
    #[derive(Default)]
    struct Pair {
        a: f64,
        b: f64,
    }

    const UTF8: u32 = 0x0800_0100;
    const NUMBER_I64: isize = 4;
    const VALUE_POINT: u32 = 1;
    const VALUE_SIZE: u32 = 2;
    const VALUE_ERROR: u32 = 5;
    const CANNOT_COMPLETE: i32 = -25204;

    /// A Core Foundation object this holds one reference to.
    pub struct Cf(pub Ref);

    impl Cf {
        /// From a function that hands its reference over ("Create" and "Copy").
        pub fn owned(object: Ref) -> Option<Self> {
            // Not `then_some`: that builds and drops one around null, and `CFRelease(null)` aborts.
            (!object.is_null()).then(|| Self(object))
        }

        /// From one that lends it ("Get").
        pub fn lent(object: Ref) -> Option<Self> {
            Self::owned(if object.is_null() {
                object
            } else {
                unsafe { CFRetain(object) }
            })
        }

        fn string(text: &str) -> Option<Self> {
            Self::owned(unsafe {
                CFStringCreateWithBytes(
                    ptr::null(),
                    text.as_ptr(),
                    text.len() as isize,
                    UTF8,
                    false,
                )
            })
        }

        fn element(&self) -> Element {
            self.0.cast_mut()
        }

        fn is(&self, kind: unsafe extern "C" fn() -> usize) -> bool {
            unsafe { CFGetTypeID(self.0) == kind() }
        }

        /// The first `MAX_TEXT` UTF-16 units, so a long document is not copied out whole, and whether
        /// there were more.
        fn text(&self) -> Option<(String, bool)> {
            if !self.is(CFStringGetTypeID) {
                return None;
            }
            let all = unsafe { CFStringGetLength(self.0) };
            let length = all.min(MAX_TEXT as isize);
            // UTF-8 takes at most three bytes for each unit.
            let mut buffer = vec![0u8; length as usize * 3];
            let mut used = 0;
            unsafe {
                CFStringGetBytes(
                    self.0,
                    Range {
                        location: 0,
                        length,
                    },
                    UTF8,
                    b'?',
                    0,
                    buffer.as_mut_ptr(),
                    buffer.len() as isize,
                    &mut used,
                )
            };
            buffer.truncate(used as usize);
            Some((String::from_utf8(buffer).ok()?, all > length))
        }

        pub fn number(&self) -> Option<i64> {
            let mut out = 0i64;
            let read = self.is(CFNumberGetTypeID)
                && unsafe { CFNumberGetValue(self.0, NUMBER_I64, (&raw mut out).cast()) } != 0;
            read.then_some(out)
        }

        /// The error AX puts where a value would be.
        fn error(&self) -> Option<i32> {
            let mut out = 0i32;
            let read = self.is(AXValueGetTypeID)
                && unsafe { AXValueGetValue(self.0, VALUE_ERROR, (&raw mut out).cast()) } != 0;
            read.then_some(out)
        }

        fn pair(&self, kind: u32) -> Option<Pair> {
            let mut out = Pair::default();
            let read = self.is(AXValueGetTypeID)
                && unsafe { AXValueGetValue(self.0, kind, (&raw mut out).cast()) } != 0;
            read.then_some(out)
        }

        /// The first `limit` members, and whether there were more.
        pub fn members(&self, limit: usize) -> Option<(Vec<Cf>, bool)> {
            if !self.is(CFArrayGetTypeID) {
                return None;
            }
            let count = unsafe { CFArrayGetCount(self.0) }.max(0) as usize;
            let members = (0..count.min(limit))
                .filter_map(|i| Self::lent(unsafe { CFArrayGetValueAtIndex(self.0, i as isize) }));
            Some((members.collect(), count > limit))
        }

        fn said(&self) -> Said {
            match self.text() {
                Some((text, _)) => Said::Text(text),
                None => self.error().map_or(Said::Nothing, refused),
            }
        }
    }

    impl Clone for Cf {
        fn clone(&self) -> Self {
            Self(unsafe { CFRetain(self.0) })
        }
    }

    impl Drop for Cf {
        fn drop(&mut self) {
            unsafe { CFRelease(self.0) }
        }
    }

    /// In the order `control` takes them apart. The value and the children are not here: they are
    /// asked for once the field is known not to be a password.
    const ATTRIBUTES: [&str; 8] = [
        "AXRole",
        "AXSubrole",
        "AXTitle",
        "AXDescription",
        "AXPlaceholderValue",
        "AXPosition",
        "AXSize",
        "AXNumberOfCharacters",
    ];

    /// Where a control's name is looked for, in order.
    const NAMES: [&str; 3] = [ATTRIBUTES[2], ATTRIBUTES[3], ATTRIBUTES[4]];

    struct Tree {
        until: Instant,
        attributes: Cf,
        value: Cf,
        children: Cf,
        missed: Cell<bool>,
    }

    /// No call outlives the deadline. The limit is set on the element because one set on the
    /// application does not reach the elements it hands out. Zero would mean the default, seconds.
    fn hurry(element: &Cf, until: Instant) {
        let left = until.saturating_duration_since(Instant::now());
        unsafe { AXUIElementSetMessagingTimeout(element.element(), left.as_secs_f32().max(0.001)) };
    }

    fn attribute(element: &Cf, name: &Cf, until: Instant) -> Result<Cf, i32> {
        hurry(element, until);
        let mut value = ptr::null();
        let error = unsafe { AXUIElementCopyAttributeValue(element.element(), name.0, &mut value) };
        let value = Cf::owned(value);
        if error != 0 {
            return Err(error);
        }
        value.ok_or(NO_VALUE)
    }

    fn failed(what: &str, error: i32, until: Instant) -> A11yError {
        if error == CANNOT_COMPLETE && Instant::now() >= until {
            return A11yError::Timeout;
        }
        A11yError::Backend(format!("{what} (AX error {error})"))
    }

    fn string(text: &str) -> Result<Cf, A11yError> {
        Cf::string(text).ok_or_else(|| A11yError::Backend("CFStringCreateWithBytes failed".into()))
    }

    pub fn executable(pid: i32) -> String {
        let mut path = [0u8; 4096];
        let used = unsafe { proc_pidpath(pid, path.as_mut_ptr().cast(), path.len() as u32) };
        String::from_utf8_lossy(&path[..used.max(0) as usize]).into_owned()
    }

    fn bundle_id(path: &str) -> Option<String> {
        let path = bundle_path(path)?;
        let url = Cf::owned(unsafe {
            CFURLCreateFromFileSystemRepresentation(
                ptr::null(),
                path.as_ptr(),
                path.len() as isize,
                1,
            )
        })?;
        let bundle = Cf::owned(unsafe { CFBundleCreate(ptr::null(), url.0) })?;
        Cf::lent(unsafe { CFBundleGetIdentifier(bundle.0) })?
            .text()
            .map(|(id, _)| id)
            .filter(|id| !id.is_empty())
    }

    pub fn read(
        exclusions: &Exclusions,
        pid: Option<u64>,
        limits: TreeLimits,
    ) -> Result<UiTree, A11yError> {
        let start = Instant::now();
        let until = start + limits.timeout();
        if !unsafe { AXIsProcessTrusted() } {
            return Err(A11yError::Backend(
                "Orbiter may not read other apps' windows. Turn it on in System Settings, Privacy & Security, Accessibility".into(),
            ));
        }
        let pid = match pid {
            Some(pid) => i32::try_from(pid)
                .ok()
                .filter(|pid| *pid > 0)
                .ok_or_else(|| A11yError::Backend(format!("{pid} is not a process")))?,
            None => focused(until)?,
        };
        let path = executable(pid);
        let app_id = check(exclusions, pid as u32, &path, bundle_id(&path).as_deref())?;
        let app = Cf::owned(unsafe { AXUIElementCreateApplication(pid) })
            .ok_or_else(|| A11yError::Backend("AXUIElementCreateApplication failed".into()))?;
        let window = front_window(&app, until)
            .map_err(|e| failed(&format!("{app_id} has no window to read"), e, until))?;
        if !window.is(AXUIElementGetTypeID) {
            return Err(A11yError::Backend(format!(
                "{app_id} gave something that is not a window"
            )));
        }
        let names = ATTRIBUTES
            .iter()
            .map(|name| string(name))
            .collect::<Result<Vec<_>, _>>()?;
        let refs: Vec<Ref> = names.iter().map(|name| name.0).collect();
        // The array takes its own references, so `names` may go.
        let attributes = Cf::owned(unsafe {
            CFArrayCreate(
                ptr::null(),
                refs.as_ptr(),
                refs.len() as isize,
                &raw const kCFTypeArrayCallBacks,
            )
        })
        .ok_or_else(|| A11yError::Backend("CFArrayCreate failed".into()))?;
        let tree = Tree {
            until,
            attributes,
            value: string("AXValue")?,
            children: string("AXChildren")?,
            missed: Cell::new(false),
        };
        let (root, truncated) = read_listed(&tree, window, limits, start)?;
        bound_tree(
            UiTree {
                app_id,
                pid: pid as u32,
                truncated,
                root,
            },
            limits,
        )
    }

    /// The window an application would type into.
    fn front_window(app: &Cf, until: Instant) -> Result<Cf, i32> {
        let named = |name| attribute(app, &Cf::string(name).ok_or(NO_VALUE)?, until);
        named("AXFocusedWindow").or_else(|_| named("AXMainWindow"))
    }

    /// What Drive is about to act on, asked of the system and not of the tree that was read.
    pub struct Live {
        pub pid: i32,
        /// AX has no id for a control. The hash is the same for the same control and changes with
        /// it. Should an application answer with a new one each time, every step stops as changed.
        pub id: (usize, usize),
        pub name: String,
        /// `false` for a password field, one that would not say whether it is, and a disabled one.
        pub usable: bool,
        /// In the window the tree is read from, not in another of the application's.
        pub in_front_window: bool,
    }

    /// The process that has the keyboard.
    pub fn front_pid(until: Instant) -> Option<i32> {
        focused(until).ok()
    }

    /// The control at a point on the screen, whichever application it belongs to, or the one that
    /// has the keyboard. Named the way the tree names it, because Drive looks it up there.
    pub fn live(at: Option<(f32, f32)>, until: Instant) -> Option<Live> {
        let system = Cf::owned(unsafe { AXUIElementCreateSystemWide() })?;
        let node = match at {
            Some((x, y)) => {
                hurry(&system, until);
                let mut found = ptr::null_mut();
                let error =
                    unsafe { AXUIElementCopyElementAtPosition(system.element(), x, y, &mut found) };
                Cf::owned(found).filter(|_| error == 0)?
            }
            None => attribute(&system, &Cf::string("AXFocusedUIElement")?, until).ok()?,
        };
        if !node.is(AXUIElementGetTypeID) {
            return None;
        }
        let mut pid = 0;
        if unsafe { AXUIElementGetPid(node.element(), &mut pid) } != 0 || pid <= 0 {
            return None;
        }
        let ask = |name: &str| attribute(&node, &Cf::string(name).ok_or(NO_VALUE)?, until);
        let said = |name: &str| ask(name).map_or_else(refused, |value| value.said());
        let app = Cf::owned(unsafe { AXUIElementCreateApplication(pid) })?;
        let front = front_window(&app, until).ok()?;
        // A window has no window of its own.
        let window = ask("AXWindow").unwrap_or_else(|_| node.clone());
        let identity = identify(said("AXRole"), &said("AXSubrole"));
        let (role, password) = identity.unwrap_or(("", true));
        let enabled = match ask("AXEnabled") {
            Ok(value) => value.is(CFBooleanGetTypeID) && unsafe { CFBooleanGetValue(value.0) } != 0,
            // Text and groups have no such thing.
            Err(error) => refused(error) == Said::Nothing,
        };
        let mut name = NAMES
            .iter()
            .map(|name| said(name).text())
            .find(|name| !name.is_empty())
            .unwrap_or_default();
        if !password && text_of(role, &name) == Text::Name {
            name = said("AXValue").text();
        }
        Some(Live {
            pid,
            id: unsafe { (CFHash(front.0), CFHash(node.0)) },
            name,
            usable: enabled && !password,
            in_front_window: unsafe { CFEqual(window.0, front.0) } != 0,
        })
    }

    fn focused(until: Instant) -> Result<i32, A11yError> {
        let system = Cf::owned(unsafe { AXUIElementCreateSystemWide() })
            .ok_or_else(|| A11yError::Backend("AXUIElementCreateSystemWide failed".into()))?;
        let app = attribute(&system, &string("AXFocusedApplication")?, until)
            .map_err(|e| failed("no app says it has the focus", e, until))?;
        let mut pid = 0;
        let error = unsafe { AXUIElementGetPid(app.element(), &mut pid) };
        if error != 0 || pid <= 0 {
            return Err(failed("the focused app has no process", error, until));
        }
        Ok(pid)
    }

    impl Tree {
        fn control(&self, node: &Cf) -> Option<Facts<Cf>> {
            if self.spent() {
                return None;
            }
            hurry(node, self.until);
            let mut values = ptr::null();
            let error = unsafe {
                AXUIElementCopyMultipleAttributeValues(
                    node.element(),
                    self.attributes.0,
                    0,
                    &mut values,
                )
            };
            let values = Cf::owned(values)?;
            if error != 0 {
                return None;
            }
            let (values, _) = values.members(ATTRIBUTES.len())?;
            let [role, subrole, title, description, placeholder, position, size, characters] =
                <[Cf; ATTRIBUTES.len()]>::try_from(values).ok()?;
            let (role, password) = identify(role.said(), &subrole.said())?;
            let name = [title, description, placeholder]
                .into_iter()
                .map(|name| name.said().text())
                .find(|name| !name.is_empty())
                .unwrap_or_default();
            let bounds = position
                .pair(VALUE_POINT)
                .zip(size.pair(VALUE_SIZE))
                .filter(|(_, size)| size.a >= 1.0 && size.b >= 1.0)
                .map(|(at, size)| BoundingBox {
                    x: at.a.round() as i32,
                    y: at.b.round() as i32,
                    width: size.a.round() as i32,
                    height: size.b.round() as i32,
                });
            let mut text = text_of(role, &name);
            // There is no asking for part of a value, so a whole book is not asked for.
            if text != Text::None && characters.number().is_some_and(|n| n > MAX_TEXT as i64) {
                self.missed.set(true);
                text = Text::None;
            }
            Some(Facts {
                role: role.into(),
                name,
                bounds,
                password,
                shown: true,
                text,
                children: if password {
                    Vec::new()
                } else {
                    self.children(node)
                },
            })
        }

        fn children(&self, node: &Cf) -> Vec<Cf> {
            match attribute(node, &self.children, self.until) {
                Ok(value) => {
                    let (mut children, more) = value.members(MAX_ROW).unwrap_or_default();
                    self.missed.set(self.missed.get() || more);
                    children.retain(|child| child.is(AXUIElementGetTypeID));
                    children
                }
                Err(error) => {
                    if matches!(refused(error), Said::Failed(_)) {
                        self.missed.set(true);
                    }
                    Vec::new()
                }
            }
        }
    }

    impl Source for Tree {
        type Node = Cf;

        fn facts(&self, nodes: &[Cf]) -> Vec<Option<Facts<Cf>>> {
            nodes.iter().map(|node| self.control(node)).collect()
        }

        fn text(&self, node: &Cf, _: Text) -> Option<String> {
            match attribute(node, &self.value, self.until) {
                Ok(value) => {
                    let (text, cut) = value.text()?;
                    self.missed.set(self.missed.get() || cut);
                    Some(text)
                }
                Err(error) => {
                    if matches!(refused(error), Said::Failed(_)) {
                        self.missed.set(true);
                    }
                    None
                }
            }
        }

        fn spent(&self) -> bool {
            Instant::now() >= self.until
        }

        fn missed(&self) -> &Cell<bool> {
            &self.missed
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn nothing_is_made_or_released_around_a_null_answer() {
            assert!(Cf::owned(ptr::null()).is_none());
            assert!(Cf::lent(ptr::null()).is_none());
            assert_eq!(
                Cf::string("Save").unwrap().text(),
                Some(("Save".into(), false))
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(text: &str) -> Said {
        Said::Text(text.into())
    }

    #[test]
    fn a_secure_field_is_a_password_and_a_field_that_does_not_say_is_not_let_in() {
        let secure = said("AXSecureTextField");
        assert_eq!(identify(said("AXTextField"), &secure), Some(("edit", true)));
        assert_eq!(identify(secure, &Said::Nothing), Some(("edit", true)));
        assert_eq!(
            identify(said("AXTextField"), &refused(NO_VALUE)),
            Some(("edit", false))
        );
        // The application did not answer in time. The field may be secure.
        let silent = refused(-25204);
        assert_eq!(silent, Said::Failed(-25204));
        for role in ["AXTextField", "AXTextArea", "AXComboBox"] {
            assert_eq!(identify(said(role), &silent), None, "{role}");
        }
        assert_eq!(identify(silent.clone(), &Said::Nothing), None);
        assert_eq!(identify(said("AXButton"), &silent), Some(("button", false)));
    }

    #[test]
    fn roles_carry_the_names_drives_rules_read() {
        let role = |role, kind: Said| identify(said(role), &kind).unwrap().0;
        for (ax, uia) in [
            ("AXTextArea", "edit"),
            ("AXLink", "link"),
            ("AXMenuItem", "menu item"),
            ("AXWebArea", "document"),
            ("AXMadeUp", "element"),
        ] {
            assert_eq!(role(ax, Said::Nothing), uia);
        }
        assert_eq!(role("AXRow", said("AXOutlineRow")), "tree item");
        assert_eq!(role("AXRadioButton", said("AXTabButton")), "tab item");
        assert_eq!(role("AXRadioButton", Said::Nothing), "radio button");
        assert_eq!(text_of("text", ""), Text::Name);
        assert_eq!(text_of("text", "Total"), Text::None);
        assert_eq!(text_of("edit", "Subject"), Text::Value);
        assert_eq!(text_of("button", ""), Text::None);
    }

    #[test]
    fn an_app_is_refused_by_the_name_on_disk_or_by_its_bundle_id() {
        let path = "/Applications/Vault Keeper.app/Contents/MacOS/vault";
        let bundle = Some("com.example.vault");
        let excluding = |app: &str| {
            let exclusions = Exclusions::default();
            exclusions.set([app]);
            exclusions
        };
        for excluded in ["vault keeper", "com.example.vault"] {
            assert!(matches!(
                check(&excluding(excluded), 7, path, bundle),
                Err(A11yError::Excluded(_))
            ));
        }
        let other = excluding("something else");
        assert_eq!(check(&other, 7, path, bundle).unwrap(), "com.example.vault");
        assert_eq!(
            check(&other, 7, "/usr/local/bin/tool", None).unwrap(),
            "tool"
        );
        assert!(matches!(
            check(&other, 7, "", bundle),
            Err(A11yError::ExclusionUnknown(_))
        ));
        assert!(matches!(
            check(&Exclusions::default(), 7, path, bundle),
            Err(A11yError::ExclusionUnknown(_))
        ));
        assert_eq!(bundle_path(path), Some("/Applications/Vault Keeper.app"));
        assert_eq!(bundle_path("/usr/local/bin/tool"), None);
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn off_macos_it_says_so() {
        assert!(matches!(
            mac_ui_tree_reader(Exclusions::default()).read_focused(TreeLimits::default()),
            Err(A11yError::Unsupported(_))
        ));
    }

    /// Whether or not this Mac lets the test read, an unloaded list never yields a tree, and no
    /// answer takes much longer than it was given.
    #[cfg(target_os = "macos")]
    #[test]
    fn this_mac_refuses_without_a_list_and_answers_in_time() {
        let unloaded = mac_ui_tree_reader(Exclusions::default());
        assert!(unloaded.read_focused(TreeLimits::default()).is_err());
        let me = u64::from(std::process::id());
        assert!(unloaded.read_window(me, TreeLimits::default()).is_err());

        let exclusions = Exclusions::default();
        exclusions.set(Vec::<String>::new());
        let start = std::time::Instant::now();
        // The test has no window, so there is nothing to read even with the permission.
        let result = mac_ui_tree_reader(exclusions).read_window(me, TreeLimits::default());
        assert!(!result.unwrap_err().to_string().is_empty());
        assert!(start.elapsed() < std::time::Duration::from_secs(5));
    }
}
