//! Linux AT-SPI tree reader. X11 says which process owns the window and AT-SPI is asked only about
//! that process, after the exclusion list allowed it. Every control costs several questions, so a
//! row of them is asked in one go; one at a time does not fit a window into the deadline.
//!
//! On Wayland no client can name another's window or say where it is. The focused window can still
//! be read, without positions, because the applications themselves say which one is active.

use super::Session;
use crate::os::a11y_tree::{A11yError, BoundingBox, TreeLimits, UiTree, UiTreeReader};
use crate::os::capture::Exclusions;
use crate::os::tree_rows::Text;

pub fn linux_ui_tree_reader(exclusions: Exclusions) -> Box<dyn UiTreeReader> {
    Box::new(LinuxUiTreeReader::new(Session::current(), exclusions))
}

pub struct LinuxUiTreeReader {
    session: Session,
    exclusions: Exclusions,
}

impl LinuxUiTreeReader {
    pub fn new(session: Session, exclusions: Exclusions) -> Self {
        Self {
            session,
            exclusions,
        }
    }

    fn read(&self, window: Option<u64>, limits: TreeLimits) -> Result<UiTree, A11yError> {
        match (self.session, window) {
            (Session::Unknown, _) => Err(A11yError::Unsupported(
                "the display session could not be identified, so no window can be read",
            )),
            (Session::Wayland, Some(_)) => Err(A11yError::Unsupported(
                "Wayland does not expose other clients' windows, so only the focused one can be read",
            )),
            #[cfg(target_os = "linux")]
            _ => live::read(self.session, &self.exclusions, window, limits),
            #[cfg(not(target_os = "linux"))]
            _ => {
                let _ = limits;
                Err(A11yError::Unsupported(
                    "the AT-SPI tree reader is only available on Linux",
                ))
            }
        }
    }
}

impl UiTreeReader for LinuxUiTreeReader {
    fn read_focused(&self, limits: TreeLimits) -> Result<UiTree, A11yError> {
        self.read(None, limits)
    }

    /// `window` is the X11 window id the switcher lists.
    fn read_window(&self, window: u64, limits: TreeLimits) -> Result<UiTree, A11yError> {
        self.read(Some(window), limits)
    }
}

const PASSWORD_TEXT: u32 = 40;
const ACTIVE: u64 = 1 << 1;
const EDITABLE: u64 = 1 << 7;
const SHOWING: u64 = 1 << 25;

/// AT-SPI's role numbers under the names UI Automation uses, which is what Drive's rules read. One
/// that is not here is "element", and every step on it or inside it asks.
fn role_name(role: u32, states: u64) -> &'static str {
    match role {
        5 => "calendar",
        7 => "check box",
        8 | 33 | 35 | 45 | 59 => "menu item",
        11 => "combo box",
        16 | 19 | 22 | 23 | 28 | 69 => "window",
        26 | 27 => "image",
        31 | 98 => "list",
        32 => "list item",
        34 => "menu bar",
        37 => "tab item",
        38 => "tab",
        40 | 79 => "edit",
        41 => "menu",
        42 | 103 => "progress bar",
        43 | 62 | 129 => "button",
        130 => "switch",
        44 => "radio button",
        48 => "scroll bar",
        50 => "separator",
        15 | 51 => "slider",
        52 => "spinner",
        54 => "status bar",
        55 | 66 => "table",
        56 => "data item",
        10 | 47 | 57 | 58 => "header item",
        60 => "terminal",
        61 | 76 if states & EDITABLE != 0 => "edit",
        1 | 29 | 61 | 73 | 81 | 83 | 116 => "text",
        63 => "tool bar",
        64 => "tool tip",
        65 => "tree",
        82 | 92..=96 => "document",
        88 => "link",
        90 => "row",
        91 => "tree item",
        104 => "title bar",
        2
        | 17
        | 18
        | 20
        | 24
        | 25
        | 30
        | 36
        | 39
        | 46
        | 49
        | 53
        | 68
        | 71
        | 72
        | 84..=87
        | 97
        | 99
        | 101
        | 102
        | 105
        | 109
        | 110 => "group",
        _ => "element",
    }
}

/// Text that is the control's value is read from what can be edited. Text that names it is read
/// from the roles a browser gives running text, which it leaves unnamed.
fn text_of(role: u32, states: u64, name: &str) -> Text {
    if states & EDITABLE != 0 {
        Text::Value
    } else if name.is_empty() && matches!(role, 29 | 32 | 56 | 73 | 81 | 83 | 85 | 88 | 116) {
        Text::Name
    } else {
        Text::None
    }
}

/// GTK 4 calls only its own password widget a password field. An ordinary entry that hides what is
/// typed says it is a text field and answers with the text in the clear, and nothing it reports
/// tells the two apart. No editable text is read there, nor from a toolkit that did not answer.
fn marks_passwords(toolkit: Option<&str>, version: Option<&str>) -> bool {
    let (Some(toolkit), Some(version)) = (toolkit, version) else {
        return false;
    };
    let major = version.split('.').next().and_then(|v| v.parse().ok());
    !toolkit.eq_ignore_ascii_case("gtk") || major.is_some_and(|major: u32| major < 4)
}

/// An application's window as AT-SPI describes it, or as X11 does.
#[derive(Clone, Debug, Default)]
struct Frame {
    title: String,
    active: bool,
    bounds: Option<BoundingBox>,
}

/// A title bar and a border: what one side counts as the window and the other does not.
const DECORATION: i32 = 80;

fn near(a: BoundingBox, b: BoundingBox) -> bool {
    let off = |a: i32, b: i32| a.abs_diff(b) <= DECORATION as u32;
    off(a.x, b.x)
        && off(a.y, b.y)
        && off(a.x.saturating_add(a.width), b.x.saturating_add(b.width))
        && off(a.y.saturating_add(a.height), b.y.saturating_add(b.height))
}

/// AT-SPI does not say which X11 window a frame is. Two windows of one application are told apart by
/// title, place and which is active; when that is not enough the read is refused, never guessed.
fn pick(frames: &[Frame], window: &Frame) -> Result<usize, &'static str> {
    let title = |f: &Frame| !window.title.is_empty() && f.title == window.title;
    let place = |f: &Frame| f.bounds.zip(window.bounds).is_some_and(|(a, b)| near(a, b));
    let active = |f: &Frame| window.active && f.active;
    let mut left: Vec<usize> = (0..frames.len())
        .filter(|&i| title(&frames[i]) || place(&frames[i]) || active(&frames[i]))
        .collect();
    let tests: [&dyn Fn(&Frame) -> bool; 3] = [&title, &place, &active];
    for test in tests {
        let hits: Vec<usize> = left.iter().copied().filter(|&i| test(&frames[i])).collect();
        if !hits.is_empty() {
            left = hits;
        }
    }
    match left[..] {
        [one] => Ok(one),
        [] => Err("the application does not describe this window to assistive technology"),
        _ => Err("the application has more than one window that could be this one"),
    }
}

pub(super) const COMPONENT: &str = "org.a11y.atspi.Component";
/// What a position is asked for from: the screen's corner or the window's.
pub(super) const SCREEN: u32 = 0;
pub(super) const WINDOW: u32 = 1;

/// Where a control's position is counted from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Origin {
    Screen,
    /// The window's own corner, which is here on the screen.
    Window(i32, i32),
    /// It cannot be told, and a control in the wrong place is worse than one without a place.
    Unknown,
}

/// GTK 4 answers a question about the screen with zeros, and a scaled GTK 3 window in units that are
/// not pixels, so an answer counts only when it puts the window where X11 has it. Zeros can do that by
/// chance, for a window near the corner of the screen, so they never count. A window that is really
/// there comes out the same from its own corner.
pub(super) fn origin(
    screen: Option<BoundingBox>,
    own: Option<BoundingBox>,
    x11: BoundingBox,
) -> Origin {
    let at_corner = BoundingBox { x: 0, y: 0, ..x11 };
    if screen.is_some_and(|b| (b.x, b.y) != (0, 0) && near(b, x11)) {
        Origin::Screen
    } else if own.is_some_and(|b| near(b, at_corner)) {
        Origin::Window(x11.x, x11.y)
    } else {
        Origin::Unknown
    }
}

/// `/proc/<pid>/exe` as a name. The kernel marks a program that was updated while it ran.
fn exe_name(target: &str) -> Option<&str> {
    let path = target.strip_suffix(" (deleted)").unwrap_or(target);
    path.rsplit('/').next().filter(|name| !name.is_empty())
}

#[cfg(target_os = "linux")]
mod live {
    use super::*;
    use crate::os::a11y_tree::{bound_tree, check_exclusions, owner};
    use crate::os::linux::{atspi, focus::x11_focus::active_window, x11::X11};
    use crate::os::tree_rows::{read_listed, Facts, Source, MAX_ROW, MAX_TEXT};
    use crate::os::CaptureError;
    use dbus::arg::{Append, Arg, Get, Variant};
    use dbus::{blocking::Connection, Message, Path};
    use std::cell::Cell;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt};

    type Node = (String, Path<'static>);

    const ACCESSIBLE: &str = "org.a11y.atspi.Accessible";
    const APPLICATION: &str = "org.a11y.atspi.Application";
    const TEXT: &str = "org.a11y.atspi.Text";
    const DAEMON: &str = "org.freedesktop.DBus";
    const NULL: &str = "/org/a11y/atspi/null";
    /// For a tree that was finished at the deadline to be handed over.
    const HANDOVER: Duration = Duration::from_millis(10);

    /// On its own thread: connecting to a display or a bus that does not answer cannot be given a
    /// deadline. A read changes nothing, so one that finishes late is only thrown away.
    pub fn read(
        session: Session,
        exclusions: &Exclusions,
        window: Option<u64>,
        limits: TreeLimits,
    ) -> Result<UiTree, A11yError> {
        let start = Instant::now();
        let exclusions = exclusions.clone();
        let (tx, rx) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("atspi-tree".into())
            .spawn(move || {
                let _ = tx.send(read_now(session, &exclusions, window, limits, start));
            })
            .map_err(|e| A11yError::Backend(format!("the tree reader did not start: {e}")))?;
        let wait = (start + limits.timeout() + HANDOVER).saturating_duration_since(Instant::now());
        rx.recv_timeout(wait).unwrap_or_else(|e| {
            Err(match e {
                mpsc::RecvTimeoutError::Timeout => A11yError::Timeout,
                mpsc::RecvTimeoutError::Disconnected => {
                    A11yError::Backend("the tree reader stopped unexpectedly".into())
                }
            })
        })
    }

    struct Found {
        app_id: String,
        pid: u32,
        frame: Node,
        origin: Origin,
    }

    fn read_now(
        session: Session,
        exclusions: &Exclusions,
        window: Option<u64>,
        limits: TreeLimits,
        start: Instant,
    ) -> Result<UiTree, A11yError> {
        let until = start + limits.timeout();
        let found;
        let bus;
        if session == Session::X11 {
            let (app_id, pid, wanted) = x11_window(exclusions, window)?;
            bus = Bus::open(until)?;
            found = bus.on_x11(app_id, pid, &wanted)?;
        } else {
            bus = Bus::open(until)?;
            found = bus.active(exclusions)?;
        }
        let toolkit = bus.ask(vec![
            get(&root(&found.frame), APPLICATION, "ToolkitName"),
            get(&root(&found.frame), APPLICATION, "Version"),
        ]);
        let [toolkit, version] = [0, 1].map(|i| property::<String>(&toolkit[i]));
        let tree = Tree {
            reads_fields: marks_passwords(toolkit.as_deref(), version.as_deref()),
            origin: found.origin,
            missed: Cell::new(false),
            bus,
        };
        let (root, truncated) = read_listed(&tree, found.frame, limits, start)?;
        bound_tree(
            UiTree {
                app_id: found.app_id,
                pid: found.pid,
                truncated,
                root,
            },
            limits,
        )
    }

    fn capture_error(e: CaptureError) -> A11yError {
        match e {
            CaptureError::ExclusionUnknown(why) => A11yError::ExclusionUnknown(why),
            other => A11yError::Backend(other.to_string()),
        }
    }

    fn exe(pid: u32) -> Option<String> {
        let target = std::fs::read_link(format!("/proc/{pid}/exe")).ok()?;
        exe_name(&target.to_string_lossy()).map(String::from)
    }

    /// Whose window it is, checked against the exclusion list, and what tells it from the
    /// application's other windows. The title is compared here and goes no further.
    fn x11_window(
        exclusions: &Exclusions,
        window: Option<u64>,
    ) -> Result<(String, u32, Frame), A11yError> {
        let gone = || A11yError::Backend("the window is no longer open".into());
        let x = X11::connect(Session::X11).map_err(capture_error)?;
        let front = active_window(&x.conn, x.root).ok();
        let id = match window {
            Some(id) => u32::try_from(id).map_err(|_| gone())?,
            None => front.ok_or_else(|| A11yError::Backend("there is no active window".into()))?,
        };
        let place = x.place(id).ok_or_else(gone)?;
        let app = x.identity(id).map_err(capture_error)?;
        check_exclusions(exclusions, &app)?;
        // The class is the application's own word. What the kernel calls it has to pass as well.
        if let Some(exe) = exe(app.pid) {
            check_exclusions(exclusions, &owner(exe, app.pid))?;
        }
        let title = [&b"_NET_WM_NAME"[..], b"WM_NAME"].iter().find_map(|name| {
            let atom = x.conn.intern_atom(false, name).ok()?.reply().ok()?.atom;
            let title = x
                .conn
                .get_property(false, id, atom, AtomEnum::ANY, 0, 1024)
                .ok()?
                .reply()
                .ok()?;
            String::from_utf8(title.value)
                .ok()
                .filter(|t| !t.is_empty())
        });
        let frame = Frame {
            title: title.unwrap_or_default(),
            active: front == Some(id),
            bounds: Some(place),
        };
        Ok((app.app_id, app.pid, frame))
    }

    /// `None` for a name or path the application made up that is not one.
    fn call(node: &Node, interface: &str, method: &str) -> Option<Message> {
        Message::new_method_call(&node.0, node.1.clone(), interface, method).ok()
    }

    fn with(call: Option<Message>, arg: impl Append) -> Option<Message> {
        call.map(|call| call.append1(arg))
    }

    fn get(node: &Node, interface: &str, name: &str) -> Option<Message> {
        call(node, "org.freedesktop.DBus.Properties", "Get")
            .map(|call| call.append2(interface, name))
    }

    fn extents(node: &Node, from: u32) -> Option<Message> {
        with(call(node, COMPONENT, "GetExtents"), from)
    }

    fn root(node: &Node) -> Node {
        (node.0.clone(), "/org/a11y/atspi/accessible/root".into())
    }

    fn answer<T: Arg + for<'a> Get<'a>>(reply: &Option<Message>) -> Option<T> {
        // An error reply can carry a string, which is not the answer.
        let reply = reply
            .as_ref()
            .filter(|r| r.msg_type() == dbus::MessageType::MethodReturn)?;
        reply.read1().ok()
    }

    fn property<T: Arg + for<'a> Get<'a>>(reply: &Option<Message>) -> Option<T> {
        answer::<Variant<T>>(reply).map(|v| v.0)
    }

    fn states(reply: &Option<Message>) -> Option<u64> {
        let words: Vec<u32> = answer(reply)?;
        let high = words.get(1).copied().unwrap_or(0);
        Some(u64::from(*words.first()?) | u64::from(high) << 32)
    }

    fn bounds(reply: &Option<Message>) -> Option<BoundingBox> {
        let (x, y, width, height) = answer::<(i32, i32, i32, i32)>(reply)?;
        (width > 0 && height > 0).then_some(BoundingBox {
            x,
            y,
            width,
            height,
        })
    }

    struct Bus {
        connection: Connection,
        until: Instant,
    }

    impl Bus {
        fn open(until: Instant) -> Result<Self, A11yError> {
            let connection = atspi::bus().ok_or_else(|| {
                A11yError::Backend("the accessibility bus of this session did not answer".into())
            })?;
            Ok(Self { connection, until })
        }

        fn ask(&self, calls: Vec<Option<Message>>) -> Vec<Option<Message>> {
            self.ask_until(calls, self.until)
        }

        /// Sends every call before waiting for the first answer. What has not come back by `until`
        /// is `None`, and is ignored if it turns up in a later batch.
        fn ask_until(&self, calls: Vec<Option<Message>>, until: Instant) -> Vec<Option<Message>> {
            let channel = self.connection.channel();
            let mut replies: Vec<Option<Message>> = calls.iter().map(|_| None).collect();
            let mut waiting: std::collections::HashMap<u32, usize> = calls
                .into_iter()
                .enumerate()
                .filter_map(|(i, call)| Some((channel.send(call?).ok()?, i)))
                .collect();
            while !waiting.is_empty() {
                if let Some(message) = channel.pop_message() {
                    if let Some(i) = message.get_reply_serial().and_then(|s| waiting.remove(&s)) {
                        replies[i] = Some(message);
                    }
                    continue;
                }
                let left = until.saturating_duration_since(Instant::now());
                if left.is_zero() || channel.read_write(Some(left)).is_err() {
                    break;
                }
            }
            replies
        }

        fn unanswered(&self, why: &str) -> A11yError {
            if Instant::now() >= self.until {
                A11yError::Timeout
            } else {
                A11yError::Backend(why.into())
            }
        }

        fn applications(&self) -> Result<Vec<Node>, A11yError> {
            let registry = root(&("org.a11y.atspi.Registry".into(), Path::default()));
            let reply = self.ask(vec![call(&registry, ACCESSIBLE, "GetChildren")]);
            answer(&reply[0])
                .ok_or_else(|| self.unanswered("the accessibility registry did not answer"))
        }

        /// The bus's own word for which process is behind each connection.
        fn pids(&self, nodes: &[Node]) -> Vec<Option<u32>> {
            let daemon = (DAEMON.into(), Path::from("/org/freedesktop/DBus"));
            let ask = |node: &Node| {
                with(
                    call(&daemon, DAEMON, "GetConnectionUnixProcessID"),
                    node.0.as_str(),
                )
            };
            let replies = self.ask(nodes.iter().map(ask).collect());
            replies.iter().map(answer).collect()
        }

        /// The windows of these applications, leaving out any that is another process's.
        fn frames(&self, apps: &[Node], until: Instant) -> Vec<Node> {
            let calls = apps.iter().map(|app| call(app, ACCESSIBLE, "GetChildren"));
            let replies = self.ask_until(calls.collect(), until);
            let frames = apps.iter().zip(&replies).flat_map(|(app, reply)| {
                let mut frames: Vec<Node> = answer(reply).unwrap_or_default();
                frames.retain(|frame| frame.0 == app.0 && &*frame.1 != NULL);
                frames
            });
            frames.collect()
        }

        fn on_x11(&self, app_id: String, pid: u32, window: &Frame) -> Result<Found, A11yError> {
            let mut apps = self.applications()?;
            let mut pids = self.pids(&apps).into_iter();
            apps.retain(|_| pids.next().flatten() == Some(pid));
            let nodes = self.frames(&apps, self.until);
            if nodes.is_empty() {
                return Err(self.unanswered(&format!(
                    "{app_id} does not describe its windows to assistive technology"
                )));
            }
            let calls = nodes.iter().flat_map(|node| {
                [
                    get(node, ACCESSIBLE, "Name"),
                    call(node, ACCESSIBLE, "GetState"),
                    extents(node, SCREEN),
                    extents(node, WINDOW),
                ]
            });
            let replies = self.ask(calls.collect());
            let replies: Vec<_> = replies.chunks(4).collect();
            let frames: Vec<Frame> = replies
                .iter()
                .map(|r| Frame {
                    title: property(&r[0]).unwrap_or_default(),
                    active: states(&r[1]).is_some_and(|s| s & ACTIVE != 0),
                    bounds: bounds(&r[2]),
                })
                .collect();
            let at = pick(&frames, window).map_err(|why| self.unanswered(why))?;
            let place = window.bounds.map_or(Origin::Unknown, |x11| {
                origin(frames[at].bounds, bounds(&replies[at][3]), x11)
            });
            Ok(Found {
                app_id,
                pid,
                frame: nodes[at].clone(),
                origin: place,
            })
        }

        /// The one window that says it is active. Half the time is for the applications to answer in,
        /// so one that hangs does not take it all.
        fn active(&self, exclusions: &Exclusions) -> Result<Found, A11yError> {
            let apps = self.applications()?;
            let half = self.until.saturating_duration_since(Instant::now()) / 2;
            let half = Instant::now() + half;
            let mut nodes = self.frames(&apps, half);
            let calls = nodes.iter().map(|node| call(node, ACCESSIBLE, "GetState"));
            let mut replies = self.ask_until(calls.collect(), half).into_iter();
            nodes.retain(|_| {
                let state = replies.next().and_then(|reply| states(&reply));
                state.is_some_and(|s| s & ACTIVE != 0)
            });
            let [frame] = &nodes[..] else {
                return Err(self.unanswered(if nodes.is_empty() {
                    "no window says it is the active one"
                } else {
                    "more than one window says it is the active one"
                }));
            };
            let pid = self.pids(std::slice::from_ref(frame))[0].unwrap_or(0);
            let name = self.ask(vec![get(&root(frame), ACCESSIBLE, "Name")]);
            // Nothing else vouches for the application here, so both names have to be known. An
            // empty one is refused by the check.
            let app_id = exe(pid).unwrap_or_default();
            for name in [app_id.clone(), property(&name[0]).unwrap_or_default()] {
                check_exclusions(exclusions, &owner(name, pid))?;
            }
            Ok(Found {
                app_id,
                pid,
                frame: frame.clone(),
                origin: Origin::Unknown,
            })
        }
    }

    struct Tree {
        bus: Bus,
        origin: Origin,
        /// Whether a hidden field can be told from an ordinary one in this application.
        reads_fields: bool,
        missed: Cell<bool>,
    }

    impl Tree {
        fn place(&self, node: &Node) -> Option<Message> {
            match self.origin {
                Origin::Screen => extents(node, SCREEN),
                Origin::Window(..) => extents(node, WINDOW),
                Origin::Unknown => None,
            }
        }

        fn placed(&self, reply: &Option<Message>) -> Option<BoundingBox> {
            let mut bounds = bounds(reply)?;
            if let Origin::Window(x, y) = self.origin {
                bounds.x = bounds.x.saturating_add(x);
                bounds.y = bounds.y.saturating_add(y);
            }
            Some(bounds)
        }

        fn children(&self, node: &Node, replies: &[Option<Message>]) -> Vec<Node> {
            let mut children = Vec::new();
            for reply in replies {
                match answer::<Vec<Node>>(reply) {
                    Some(some) => children.extend(some),
                    None => match answer::<Node>(reply) {
                        Some(one) => children.push(one),
                        None => self.missed.set(true),
                    },
                }
            }
            children.retain(|child| {
                // A page drawn by another process. The exclusion check answered for this one only.
                let own = child.0 == node.0;
                let nothing = &*child.1 == NULL;
                self.missed.set(self.missed.get() || !own && !nothing);
                own && !nothing
            });
            children
        }
    }

    impl Source for Tree {
        type Node = Node;

        fn facts(&self, nodes: &[Node]) -> Vec<Option<Facts<Node>>> {
            const ASKED: usize = 5;
            let calls = nodes.iter().flat_map(|node| {
                [
                    call(node, ACCESSIBLE, "GetRole"),
                    call(node, ACCESSIBLE, "GetState"),
                    get(node, ACCESSIBLE, "Name"),
                    get(node, ACCESSIBLE, "ChildCount"),
                    self.place(node),
                ]
            });
            let replies = self.bus.ask(calls.collect());
            let mut inside = Vec::new();
            let mut facts: Vec<_> = nodes
                .iter()
                .zip(replies.chunks(ASKED))
                .map(|(node, r)| {
                    let (role, states) = (answer::<u32>(&r[0])?, states(&r[1])?);
                    let name: String = property(&r[2]).unwrap_or_default();
                    let password = role == PASSWORD_TEXT;
                    let shown = states & SHOWING != 0;
                    let count = property::<i32>(&r[3]).unwrap_or(0).max(0) as usize;
                    // The count first: a list asked for all of its rows builds every one of them,
                    // and the application it belongs to stands still while it does.
                    let from = inside.len();
                    let count = if password || !shown { 0 } else { count };
                    if (1..=MAX_ROW).contains(&count) {
                        inside.push(call(node, ACCESSIBLE, "GetChildren"));
                    } else if count > MAX_ROW {
                        self.missed.set(true);
                        inside.extend(
                            (0..MAX_ROW as i32)
                                .map(|i| with(call(node, ACCESSIBLE, "GetChildAtIndex"), i)),
                        );
                    }
                    let facts = Facts {
                        role: role_name(role, states).into(),
                        bounds: self.placed(&r[4]),
                        text: text_of(role, states, &name),
                        name,
                        password,
                        shown,
                        children: Vec::new(),
                    };
                    Some((facts, from..inside.len()))
                })
                .collect();
            let replies = self.bus.ask(inside);
            for (node, facts) in nodes.iter().zip(&mut facts) {
                if let Some((facts, asked)) = facts {
                    facts.children = self.children(node, &replies[asked.clone()]);
                }
            }
            facts.into_iter().map(|f| f.map(|(f, _)| f)).collect()
        }

        fn text(&self, node: &Node, belongs: Text) -> Option<String> {
            if belongs == Text::Value && !self.reads_fields {
                self.missed.set(true);
                return None;
            }
            let count = self.bus.ask(vec![get(node, TEXT, "CharacterCount")]);
            let count = property::<i32>(&count[0]).filter(|count| *count > 0)?;
            let end = count.min(MAX_TEXT as i32);
            let ask = call(node, TEXT, "GetText").map(|call| call.append2(0i32, end));
            let text = answer::<String>(&self.bus.ask(vec![ask])[0]);
            self.missed
                .set(self.missed.get() || count > end || text.is_none());
            // A browser marks where a link or a picture sits in the text with this character.
            let text = text?.replace('\u{fffc}', " ");
            Some(if belongs == Text::Name {
                text.trim().into()
            } else {
                text
            })
        }

        fn spent(&self) -> bool {
            Instant::now() >= self.bus.until
        }

        fn missed(&self) -> &Cell<bool> {
            &self.missed
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: i32, y: i32, width: i32, height: i32) -> BoundingBox {
        BoundingBox {
            x,
            y,
            width,
            height,
        }
    }

    fn frame(title: &str, active: bool, bounds: BoundingBox) -> Frame {
        Frame {
            title: title.into(),
            active,
            bounds: Some(bounds),
        }
    }

    #[test]
    fn roles_carry_the_names_drives_rules_read() {
        assert_eq!(role_name(43, 0), "button");
        assert_eq!(role_name(33, 0), "menu item");
        assert_eq!(role_name(88, 0), "link");
        assert_eq!(role_name(95, 0), "document");
        // GTK 3 calls an entry "text", as it does text nobody can edit.
        assert_eq!(role_name(61, EDITABLE), "edit");
        assert_eq!(role_name(61, 0), "text");
        assert_eq!(role_name(PASSWORD_TEXT, 0), "edit");
        // A button that opens a menu, and the pane a divider splits.
        assert_eq!(role_name(129, 0), "button");
        assert_eq!(role_name(53, 0), "group");
        assert_eq!(role_name(9999, 0), "element");
    }

    #[test]
    fn text_is_a_value_where_it_is_edited_and_a_name_where_there_is_none() {
        assert_eq!(text_of(61, EDITABLE, "Subject"), Text::Value);
        assert_eq!(text_of(73, 0, ""), Text::Name);
        assert_eq!(text_of(73, 0, "Named"), Text::None);
        assert_eq!(text_of(60, 0, ""), Text::None, "a terminal's scrollback");
        assert_eq!(text_of(61, 0, ""), Text::None);
    }

    #[test]
    fn fields_are_read_only_where_a_hidden_one_says_it_is_hidden() {
        assert!(marks_passwords(Some("gtk"), Some("3.24.41")));
        assert!(marks_passwords(Some("Qt"), Some("6.4.2")));
        assert!(!marks_passwords(Some("GTK"), Some("4.14.5")));
        assert!(!marks_passwords(Some("GTK"), Some("?")));
        assert!(!marks_passwords(Some("Qt"), None));
        assert!(!marks_passwords(None, Some("3.24")));
    }

    #[test]
    fn a_window_is_found_among_its_applications_windows_or_refused() {
        let (left, right) = (at(0, 40, 400, 300), at(500, 40, 400, 300));
        let frames = [frame("One", false, left), frame("Two", true, right)];
        assert_eq!(pick(&frames, &frame("One", false, right)), Ok(0));
        assert_eq!(pick(&frames, &frame("Renamed", false, right)), Ok(1));
        // GTK 4 reports no place. The active window is still the active one.
        let nowhere = [Frame {
            active: true,
            ..Frame::default()
        }];
        assert_eq!(pick(&nowhere, &frame("Four", true, left)), Ok(0));
        assert!(pick(&nowhere, &frame("Four", false, left)).is_err());

        let twins = [frame("Same", false, left), frame("Same", false, right)];
        assert_eq!(pick(&twins, &frame("Same", false, right)), Ok(1));
        let stacked = [frame("Same", false, left), frame("Same", false, left)];
        assert!(pick(&stacked, &frame("Same", false, left)).is_err());
        assert!(pick(&[], &frame("Same", true, left)).is_err());
        let untitled = [frame("", false, right)];
        assert!(pick(&untitled, &frame("", false, left)).is_err());
    }

    #[test]
    fn a_place_counts_only_when_it_agrees_with_x11() {
        let x11 = at(440, 257, 400, 300);
        let decorated = Some(at(439, 237, 402, 325));
        assert_eq!(origin(decorated, None, x11), Origin::Screen);
        // What GTK 4 answers.
        let zeros = Some(at(0, 0, 400, 300));
        assert_eq!(origin(zeros, zeros, x11), Origin::Window(440, 257));
        let corner = at(30, 50, 400, 300);
        assert_eq!(origin(zeros, zeros, corner), Origin::Window(30, 50));
        assert_eq!(origin(zeros, None, corner), Origin::Unknown);
        // A window at twice the scale, in units half the size.
        let x11 = at(880, 514, 800, 600);
        assert_eq!(
            origin(Some(at(440, 257, 400, 300)), zeros, x11),
            Origin::Unknown
        );
        assert_eq!(origin(None, None, x11), Origin::Unknown);
    }

    #[test]
    fn the_program_name_comes_from_the_kernels_path() {
        assert_eq!(exe_name("/usr/bin/gedit"), Some("gedit"));
        assert_eq!(exe_name("/opt/app/app (deleted)"), Some("app"));
        assert_eq!(exe_name(""), None);
    }

    #[test]
    fn a_session_that_cannot_name_windows_says_so() {
        let read = |session, window| {
            let reader = LinuxUiTreeReader::new(session, Exclusions::default());
            reader.read(window, TreeLimits::default())
        };
        for (session, window) in [
            (Session::Wayland, Some(7)),
            (Session::Unknown, None),
            (Session::Unknown, Some(7)),
        ] {
            assert!(matches!(
                read(session, window),
                Err(A11yError::Unsupported(_))
            ));
        }
    }

    /// A window with a draft, a hidden entry and two buttons, in the toolkit named.
    #[cfg(target_os = "linux")]
    const WINDOW: &str = r#"
import sys, gi
version, titles = sys.argv[1], sys.argv[2:]
gi.require_version("Gtk", version)
from gi.repository import Gtk
three = version == "3.0"
def show(title, app=None):
    window = Gtk.Window(title=title) if three else Gtk.ApplicationWindow(application=app, title=title)
    window.set_default_size(300, 200)
    box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
    window.add(box) if three else window.set_child(box)
    draft, hidden = Gtk.Entry(), Gtk.Entry()
    draft.set_text("lunch at noon")
    hidden.set_text("hunter2")
    hidden.set_visibility(False)
    rows = [draft, hidden, Gtk.Button(label="Save " + title), Gtk.Button(label="Close")]
    if not three:
        secret = Gtk.PasswordEntry()
        secret.set_text("hunter2")
        rows.append(secret)
    for row in rows:
        box.pack_start(row, False, False, 0) if three else box.append(row)
    window.show_all() if three else window.present()
if three:
    for title in titles: show(title)
    Gtk.main()
else:
    app = Gtk.Application(application_id="org.example.Reader")
    app.connect("activate", lambda app: [show(title, app) for title in titles])
    app.run([])
"#;

    #[cfg(target_os = "linux")]
    struct Window(std::process::Child);

    #[cfg(target_os = "linux")]
    impl Window {
        fn open(toolkit: &str, titles: &[&str]) -> Self {
            let mut python = std::process::Command::new("python3");
            python.args(["-c", WINDOW, toolkit]).args(titles);
            Self(python.spawn().unwrap())
        }

        /// The switcher's own id for each window, once all of them are there and described.
        fn ids(&self, count: usize) -> Vec<u64> {
            for _ in 0..100 {
                std::thread::sleep(std::time::Duration::from_millis(100));
                let windows = crate::os::switcher::native().unwrap().list().unwrap();
                let mine = windows.iter().filter(|w| w.pid == self.0.id());
                let ids: Vec<u64> = mine.map(|w| w.id).collect();
                if ids.len() == count && ids.iter().all(|id| read(&[], Some(*id)).is_ok()) {
                    return ids;
                }
            }
            panic!("the test window did not open: {:?}", read(&[], None));
        }
    }

    #[cfg(target_os = "linux")]
    impl Drop for Window {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    #[cfg(target_os = "linux")]
    fn read(excluded: &[&str], window: Option<u64>) -> Result<UiTree, A11yError> {
        read_as(Session::X11, excluded, window, TreeLimits::default())
    }

    #[cfg(target_os = "linux")]
    fn read_as(
        session: Session,
        excluded: &[&str],
        window: Option<u64>,
        limits: TreeLimits,
    ) -> Result<UiTree, A11yError> {
        let exclusions = Exclusions::default();
        exclusions.set(excluded);
        LinuxUiTreeReader::new(session, exclusions).read(window, limits)
    }

    /// `dbus-run-session -- xvfb-run` with a window manager running, `python3-gi` and GTK 3 and 4.
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "requires an isolated Xvfb display, a session bus, a window manager and python3-gi"]
    fn real_windows_are_read_in_time_and_without_what_they_hide() {
        use crate::os::a11y_tree::{find_at, find_named, to_json};
        for (toolkit, titles) in [("3.0", &["One", "Two"][..]), ("4.0", &["Four"][..])] {
            let window = Window::open(toolkit, titles);
            let ids = window.ids(titles.len());
            let mut read_titles = Vec::new();
            for id in ids {
                let start = std::time::Instant::now();
                let tree = read(&[], Some(id)).unwrap();
                let took = start.elapsed();
                println!("GTK {toolkit} {}: {took:?}\n{tree:#?}", tree.root.name);
                assert!(took.as_millis() < 60, "{took:?}");
                assert_eq!(tree.pid, window.0.id());
                assert!(!to_json(&tree).unwrap().contains("hunter2"));
                let title = tree.root.name.clone();
                let save = find_named(&tree, Some("button"), &format!("Save {title}")).unwrap();
                let place = save.bounds.unwrap();
                let (x, y) = (place.x + place.width / 2, place.y + place.height / 2);
                assert!(find_at(&tree, x, y).unwrap().name.starts_with("Save"));
                // GTK 4 does not say which entry is hidden, so it reads neither and says so.
                let read_draft = to_json(&tree).unwrap().contains("lunch at noon");
                assert_eq!(
                    (read_draft, tree.truncated),
                    (toolkit == "3.0", toolkit != "3.0")
                );
                read_titles.push(title);
            }
            read_titles.sort();
            let mut titles = titles.to_vec();
            titles.sort();
            assert_eq!(read_titles, titles);
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "requires an isolated Xvfb display, a session bus, a window manager and python3-gi"]
    fn a_real_window_is_refused_when_excluded_or_out_of_time() {
        let window = Window::open("4.0", &["Four"]);
        let id = window.ids(1)[0];
        let program = std::fs::read_link(format!("/proc/{}/exe", window.0.id())).unwrap();
        let program = program.file_name().unwrap().to_str().unwrap();
        for session in [Session::X11, Session::Wayland] {
            let limits = TreeLimits::default();
            let tree = read_as(session, &[], None, limits).unwrap();
            assert_eq!(tree.root.name, "Four");
            assert_eq!(tree.root.bounds.is_some(), session == Session::X11);
            assert!(matches!(
                read_as(session, &[program], None, limits),
                Err(A11yError::Excluded(_))
            ));
            let none = TreeLimits {
                timeout_ms: 0,
                ..limits
            };
            assert_eq!(read_as(session, &[], None, none), Err(A11yError::Timeout));
        }
        drop(window);
        let gone = read(&[], Some(id)).unwrap_err();
        assert!(matches!(gone, A11yError::Backend(_)), "{gone:?}");
    }
}
