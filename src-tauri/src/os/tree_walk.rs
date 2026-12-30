//! The order the accessibility tree is read in, and when reading stops. UI Automation walks
//! this way itself; AX and AT-SPI hand over lists, which `tree_rows` turns into the same walk. This part
//! is the same on every OS so it can be tested without a window.

use crate::os::a11y_tree::{deadline_exceeded, A11yError, TreeLimits, UiNode};
use std::time::Instant;

pub trait Element: Sized {
    /// This control alone, without its children.
    fn read(&self) -> UiNode;
    /// The native window this control is, or 0.
    fn window(&self) -> u64;
    fn first_child(&self) -> Option<Self>;
    fn next_sibling(&self) -> Option<Self>;
}

struct Walk<'a> {
    limits: TreeLimits,
    start: Instant,
    count: usize,
    truncated: bool,
    /// Windows read on their own, so they are not read a second time from inside the frame.
    hosted: &'a [u64],
}

/// Reads `root`, and first the app windows it frames. The frame belongs to another process, which
/// can leave the app's window out of its own tree, and the app's controls are the ones worth the
/// deadline. They come last among the children because a point is answered by the last control that
/// holds it, and a frame can lay an empty pane over all of the app.
pub fn read_window<E: Element>(
    root: &E,
    hosted: &[(u64, E)],
    limits: TreeLimits,
    start: Instant,
) -> Result<(UiNode, bool), A11yError> {
    if deadline_exceeded(start, limits) || limits.max_nodes == 0 {
        return Err(A11yError::Timeout);
    }
    let windows: Vec<u64> = hosted.iter().map(|(window, _)| *window).collect();
    let mut walk = Walk {
        limits,
        start,
        count: 1,
        truncated: false,
        hosted: &windows,
    };
    let mut node = root.read();
    let mut apps = Vec::new();
    for (_, app) in hosted {
        if limits.max_depth == 0 || walk.spent() {
            walk.truncated = true;
            break;
        }
        apps.push(walk.node(app, 1));
    }
    node.children = walk.children(root, 0);
    node.children.append(&mut apps);
    Ok((node, walk.truncated))
}

impl Walk<'_> {
    fn spent(&self) -> bool {
        self.count >= self.limits.max_nodes || deadline_exceeded(self.start, self.limits)
    }

    fn node<E: Element>(&mut self, element: &E, depth: u32) -> UiNode {
        self.count += 1;
        let mut node = element.read();
        node.children = self.children(element, depth);
        node
    }

    fn children<E: Element>(&mut self, element: &E, depth: u32) -> Vec<UiNode> {
        let mut children = Vec::new();
        let mut next = element.first_child();
        if depth >= self.limits.max_depth {
            self.truncated |= next.is_some();
            return children;
        }
        while let Some(child) = next {
            if self.spent() {
                self.truncated = true;
                break;
            }
            if self.hosted.is_empty() || !self.hosted.contains(&child.window()) {
                children.push(self.node(&child, depth + 1));
            }
            next = child.next_sibling();
        }
        children
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os::a11y_tree::{bound_tree, find_at, find_named, BoundingBox, UiTree};
    use std::rc::Rc;

    #[derive(Clone)]
    struct Fake {
        node: UiNode,
        window: u64,
        children: Rc<Vec<Fake>>,
        /// Its siblings, itself included, and its place among them.
        row: Option<(Rc<Vec<Fake>>, usize)>,
    }

    impl Element for Fake {
        fn read(&self) -> UiNode {
            self.node.clone()
        }
        fn window(&self) -> u64 {
            self.window
        }
        fn first_child(&self) -> Option<Self> {
            at(&self.children, 0)
        }
        fn next_sibling(&self) -> Option<Self> {
            let (row, place) = self.row.as_ref()?;
            at(row, place + 1)
        }
    }

    fn at(row: &Rc<Vec<Fake>>, place: usize) -> Option<Fake> {
        let mut found = row.get(place)?.clone();
        found.row = Some((row.clone(), place));
        Some(found)
    }

    fn control(role: &str, name: &str, bounds: [i32; 4], children: Vec<Fake>) -> Fake {
        Fake {
            node: UiNode {
                role: role.into(),
                name: name.into(),
                value: None,
                bounds: Some(BoundingBox {
                    x: bounds[0],
                    y: bounds[1],
                    width: bounds[2],
                    height: bounds[3],
                }),
                password: false,
                children: vec![],
            },
            window: 0,
            children: Rc::new(children),
            row: None,
        }
    }

    const CORE: u64 = 42;

    fn app(name: &str, buttons: &[&str]) -> Fake {
        let keys = buttons
            .iter()
            .enumerate()
            .map(|(i, name)| control("button", name, [10 + 50 * i as i32, 100, 40, 40], vec![]))
            .collect();
        let pad = control("group", "", [0, 40, 400, 360], keys);
        Fake {
            window: CORE,
            ..control("window", name, [0, 40, 400, 360], vec![pad])
        }
    }

    /// A frame as Windows builds it. `shows` is whether the app's window is in the frame's tree.
    fn framed(app: &Fake, shows: bool) -> Fake {
        let close = control("button", "Close", [360, 0, 40, 40], vec![]);
        let mut inside = vec![control("title bar", "", [0, 0, 400, 40], vec![close])];
        inside.extend(shows.then(|| app.clone()));
        inside.push(control("pane", "", [0, 0, 400, 400], vec![]));
        control("window", &app.node.name, [0, 0, 400, 400], inside)
    }

    fn read(root: &Fake, hosted: &[(u64, Fake)], limits: TreeLimits) -> UiTree {
        let (root, truncated) = read_window(root, hosted, limits, Instant::now()).unwrap();
        let tree = UiTree {
            app_id: "app".into(),
            pid: 1,
            truncated,
            root,
        };
        bound_tree(tree, limits).unwrap()
    }

    fn roomy() -> TreeLimits {
        TreeLimits {
            timeout_ms: 250,
            ..TreeLimits::default()
        }
    }

    fn named(node: &UiNode, name: &str) -> usize {
        usize::from(node.name == name) + node.children.iter().map(|c| named(c, name)).sum::<usize>()
    }

    #[test]
    fn a_packaged_apps_buttons_come_back_once_with_names_and_bounds() {
        for (name, buttons) in [
            ("Calculator", ["Five", "Plus", "Equals"]),
            ("Weather", ["Search", "Favourites", "Refresh"]),
        ] {
            let app = app(name, &buttons);
            for shows in [true, false] {
                let tree = read(&framed(&app, shows), &[(CORE, app.clone())], roomy());
                assert!(!tree.truncated);
                for (i, button) in buttons.iter().enumerate() {
                    let found = find_named(&tree, Some("button"), button).unwrap();
                    let bounds = found.bounds.unwrap();
                    assert_eq!((bounds.width, bounds.height), (40, 40));
                    assert_eq!(named(&tree.root, button), 1, "{button}, in frame: {shows}");
                    let under = find_at(&tree, 30 + 50 * i as i32, 120).unwrap();
                    assert_eq!(&under.name, button, "the frame's pane covers it");
                }
                assert!(find_named(&tree, None, "Close").is_some());
            }
        }
    }

    #[test]
    fn the_app_is_read_before_its_frame_when_there_is_not_room_for_both() {
        let app = app("Calculator", &["Five", "Plus"]);
        let limits = TreeLimits {
            max_nodes: 5,
            ..roomy()
        };
        let tree = read(&framed(&app, true), &[(CORE, app.clone())], limits);
        assert!(tree.truncated);
        assert!(find_named(&tree, None, "Plus").is_some());
        assert!(find_named(&tree, None, "Close").is_none());
    }

    #[test]
    fn an_ordinary_window_is_read_in_order_and_cut_at_its_limits() {
        let app = app("Editor", &["Save", "Open"]);
        let tree = read(&app, &[], roomy());
        assert!(!tree.truncated);
        assert_eq!(tree.root.children[0].children[1].name, "Open");

        let shallow = TreeLimits {
            max_depth: 1,
            ..roomy()
        };
        let tree = read(&app, &[], shallow);
        assert!(tree.truncated && tree.root.children[0].children.is_empty());

        let late = TreeLimits {
            timeout_ms: 0,
            ..roomy()
        };
        assert_eq!(
            read_window(&app, &[], late, Instant::now()).unwrap_err(),
            A11yError::Timeout
        );
    }
}
