//! PID-scoped traversal and state checks adapted from Freefall clients/linux/src/atspi.rs (67d3757).
//! Copyright (c) 2026 Freefall contributors. MIT, THIRD_PARTY_LICENSES/freefall-MIT.txt.
use super::x11::probe;
use crate::assist::drive::Stop;
use dbus::{
    blocking::{stdintf::org_freedesktop_dbus::Properties, Connection},
    Path,
};
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_millis(200);
const ACCESSIBLE: &str = "org.a11y.atspi.Accessible";
const ROOT: &str = "/org/a11y/atspi/accessible/root";
type Node = (String, Path<'static>);
type Point = (i16, i16);

const ACTIVE: u32 = 1 << 1;
const ENABLED: u32 = 1 << 8;
const FOCUSED: u32 = 1 << 12;
const SENSITIVE: u32 = 1 << 24;
const SHOWING: u32 = 1 << 25;
const PASSWORD_TEXT: u32 = 40;

fn safe(state: u32, role: u32) -> bool {
    let required = ENABLED | SENSITIVE | SHOWING;
    state & required == required && role != PASSWORD_TEXT
}

pub(super) fn bus() -> Option<Connection> {
    let address = std::env::var("DBUS_SESSION_BUS_ADDRESS").ok()?;
    let session = Connection::new_address(&address).ok()?;
    let (address,): (String,) = session
        .with_proxy("org.a11y.Bus", "/org/a11y/bus", TIMEOUT)
        .method_call("org.a11y.Bus", "GetAddress", ())
        .ok()?;
    Connection::new_address(&address).ok()
}

pub(super) fn inspect(pid: u32, points: Vec<Point>) -> Result<String, Stop> {
    let bus = probe(bus).ok_or(Stop::Unavailable)?;
    let deadline = Instant::now() + Duration::from_secs(1);
    let proxy = |n: &Node| bus.with_proxy(n.0.clone(), n.1.clone(), TIMEOUT);
    let children = |n: &Node| -> Result<Vec<Node>, Stop> {
        let (nodes,) = proxy(n)
            .method_call(ACCESSIBLE, "GetChildren", ())
            .map_err(|_| Stop::Unavailable)?;
        Ok(nodes)
    };
    let state = |n: &Node| -> Result<u32, Stop> {
        if Instant::now() >= deadline {
            return Err(Stop::Unavailable);
        }
        let (bits,): (Vec<u32>,) = proxy(n)
            .method_call(ACCESSIBLE, "GetState", ())
            .map_err(|_| Stop::Stale)?;
        bits.first().copied().ok_or(Stop::Invalid)
    };
    let registry = (
        "org.a11y.atspi.Registry".into(),
        Path::new(ROOT).map_err(|_| Stop::Invalid)?,
    );
    let mut active = None;
    for app in children(&registry)? {
        if Instant::now() >= deadline {
            return Err(Stop::Unavailable);
        }
        let (owner,): (u32,) = bus
            .with_proxy("org.freedesktop.DBus", "/org/freedesktop/DBus", TIMEOUT)
            .method_call(
                "org.freedesktop.DBus",
                "GetConnectionUnixProcessID",
                (&app.0,),
            )
            .map_err(|_| Stop::Stale)?;
        if owner != pid {
            continue;
        }
        for frame in children(&app)? {
            if frame.0 == app.0 && state(&frame)? & ACTIVE != 0 && active.replace(frame).is_some() {
                return Err(Stop::Invalid);
            }
        }
    }
    let frame = active.ok_or(Stop::Unavailable)?;
    let mut targets = vec![];
    if points.is_empty() {
        let mut stack = vec![frame.clone()];
        while let Some(node) = stack.pop() {
            if node.0 != frame.0 || stack.len() > 1024 {
                return Err(Stop::Invalid);
            }
            let flags = state(&node)?;
            if flags & FOCUSED != 0 {
                targets.push(node.clone());
            }
            stack.extend(children(&node)?);
        }
        if targets.len() != 1 {
            return Err(Stop::Invalid);
        }
    } else {
        for (x, y) in points {
            let mut node = frame.clone();
            for depth in 0..32 {
                if Instant::now() >= deadline {
                    return Err(Stop::Unavailable);
                }
                let (next,): (Node,) = proxy(&node)
                    .method_call(
                        "org.a11y.atspi.Component",
                        "GetAccessibleAtPoint",
                        (i32::from(x), i32::from(y), 0u32),
                    )
                    .map_err(|_| Stop::Unavailable)?;
                if &*next.1 == "/org/a11y/atspi/null" || next == node {
                    break;
                }
                if next.0 != frame.0 || depth == 31 {
                    return Err(Stop::Invalid);
                }
                node = next;
            }
            if node == frame {
                return Err(Stop::Invalid);
            }
            targets.push(node);
        }
    }
    let mut ids = Vec::new();
    for node in targets {
        let (role,): (u32,) = proxy(&node)
            .method_call(ACCESSIBLE, "GetRole", ())
            .map_err(|_| Stop::Stale)?;
        if !safe(state(&node)?, role) {
            return Err(Stop::Invalid);
        }
        let name: String = proxy(&node)
            .get(ACCESSIBLE, "Name")
            .map_err(|_| Stop::Stale)?;
        ids.push((node, role, name));
    }
    Ok(format!("{ids:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn password_disabled_and_hidden_are_refused() {
        let flags = ENABLED | SENSITIVE | SHOWING;
        assert!(safe(flags, 43));
        assert!(!safe(flags, PASSWORD_TEXT));
        for bit in [ENABLED, SENSITIVE, SHOWING] {
            assert!(!safe(flags ^ bit, 43));
        }
    }
}
