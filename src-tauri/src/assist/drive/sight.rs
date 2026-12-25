//! One picture of the pinned window, for an app whose controls the tree reader cannot name: a canvas,
//! a game, a page with accessibility off. Taken only then, held in memory, and never written or
//! logged. Any doubt is `None`, and Drive goes on with the tree it has. Names no platform.
use super::safety::{names_one, permitted, PreviewSafety, Safety};
use crate::assist::frame_encode::capture_to_screen_context;
use crate::model_clients::PermittedScreenContext;
use crate::os::a11y_tree::{BoundingBox, UiNode, UiTree};
use crate::os::capture::{AssistCapture, Exclusions};
use crate::os::{platform, CaptureTarget, PermittedCapture};
use crate::session::CancelToken;

/// Roles that hold or label controls and are not one. A role this list does not know, such as one in
/// another language, counts as a control, so the mistake it can make is to take no picture.
const PASSIVE: &[&str] = &[
    "custom",
    "document",
    "element",
    "group",
    "header",
    "image",
    "list",
    "menubar",
    "pane",
    "progressbar",
    "scrollbar",
    "separator",
    "statusbar",
    "tab",
    "table",
    "text",
    "thumb",
    "toolbar",
    "tooltip",
    "tree",
    "window",
];

/// None when the tree is rich enough to plan from, or when no permitted frame can be taken.
/// Otherwise one WGC frame of `target` as a base64 PNG `PermittedScreenContext`.
/// Never captures an excluded app; never writes the frame to disk or logs.
pub fn frame_if_thin(
    tree: &crate::os::a11y_tree::UiTree,
    target: &crate::os::PermittedCapture,
) -> Option<crate::model_clients::PermittedScreenContext> {
    take(
        tree,
        target,
        &PreviewSafety::default(),
        platform::guide_capture,
    )
}

/// `gate` builds the assist capture gate. It is not called, and nothing is asked of the system, until
/// every check that needs no picture has passed.
fn take(
    tree: &UiTree,
    target: &PermittedCapture,
    safety: &dyn Safety,
    gate: impl FnOnce(Exclusions) -> AssistCapture,
) -> Option<PermittedScreenContext> {
    // A display shows every other app too, and Drive acts in one window.
    if !thin(tree) || !matches!(target.target, CaptureTarget::Window(_)) {
        return None;
    }
    // A picture would show what the list of controls leaves out.
    if hides(&tree.root, safety.sensitive()) {
        return None;
    }
    permitted(safety, &[&target.app_id, &tree.app_id], tree.pid).ok()?;
    let mut capture = gate(safety.exclusions().clone());
    capture.enable_assist().ok()?;
    capture.permit(target.target.clone());
    capture_to_screen_context(&mut capture, target, &CancelToken::new()).ok()
}

/// Nothing in the window that a step could name and point at. The title bar does not count: every
/// window has Close.
fn thin(tree: &UiTree) -> bool {
    let window = tree.root.bounds;
    let mut stack: Vec<&UiNode> = tree.root.children.iter().collect();
    while let Some(node) = stack.pop() {
        let role: String = node.role.to_lowercase().split_whitespace().collect();
        if role == "titlebar" {
            continue;
        }
        if usable(node, &role, window) {
            return false;
        }
        stack.extend(&node.children);
    }
    true
}

fn usable(node: &UiNode, role: &str, window: Option<BoundingBox>) -> bool {
    let Some(bounds) = node.bounds.filter(|b| b.width > 0 && b.height > 0) else {
        return false;
    };
    let (x, y) = (bounds.x + bounds.width / 2, bounds.y + bounds.height / 2);
    !node.password
        && window.is_none_or(|window| window.contains(x, y))
        && !PASSIVE.contains(&role)
        // An unnamed text field is still where typing goes.
        && (role == "edit" || !node.name.trim().is_empty())
}

fn hides(node: &UiNode, sensitive: &[&str]) -> bool {
    node.password
        || names_one(&format!("{} {}", node.role, node.name), sensitive).is_some()
        || node.children.iter().any(|child| hides(child, sensitive))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os::a11y_tree::FakeUiTreeReader;
    use crate::os::capture::AppIdentity;
    use crate::os::fake::FakeCaptureSource;
    use crate::os::CaptureError;

    fn node(role: &str, name: &str, bounds: [i32; 4], children: Vec<UiNode>) -> UiNode {
        UiNode {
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
            children,
        }
    }

    fn tree(app: &str, children: Vec<UiNode>) -> UiTree {
        UiTree {
            app_id: app.into(),
            pid: 11,
            truncated: false,
            root: node("window", app, [0, 0, 400, 300], children),
        }
    }

    /// What a window that draws itself reports: its frame, and one empty surface.
    fn canvas(app: &str) -> UiTree {
        let close = node("button", "Close", [380, 0, 20, 20], vec![]);
        tree(
            app,
            vec![
                node("title bar", "", [0, 0, 400, 20], vec![close]),
                node("pane", "Render surface", [0, 20, 400, 280], vec![]),
            ],
        )
    }

    fn target(app: &str) -> PermittedCapture {
        PermittedCapture {
            target: CaptureTarget::Window(42),
            app_id: app.into(),
            origin_x: 0,
            origin_y: 0,
            width: 2,
            height: 2,
        }
    }

    fn source(app: &str) -> FakeCaptureSource {
        FakeCaptureSource::new(vec![AppIdentity {
            app_id: app.into(),
            pid: 11,
        }])
    }

    fn seen(
        tree: &UiTree,
        target: &PermittedCapture,
        source: &FakeCaptureSource,
    ) -> Option<PermittedScreenContext> {
        let opener = source.clone();
        take(tree, target, &PreviewSafety::default(), |exclusions| {
            AssistCapture::new(Box::new(move || opener.open()), exclusions)
        })
    }

    #[test]
    fn a_tree_is_thin_only_without_a_control_to_name_and_point_at() {
        assert!(thin(&tree("paint.exe", vec![])));
        assert!(thin(&canvas("paint.exe")));
        let at = [10, 40, 80, 24];
        for useless in [
            node("button", " ", at, vec![]),
            node("button", "Brush", [10, 40, 0, 0], vec![]),
            node("button", "Brush", [900, 40, 80, 24], vec![]),
            node("text", "Loading", at, vec![]),
            UiNode {
                bounds: None,
                ..node("button", "Brush", at, vec![])
            },
        ] {
            assert!(
                thin(&tree("paint.exe", vec![useless.clone()])),
                "{useless:?}"
            );
        }
        for useful in [
            node("button", "Brush", at, vec![]),
            node("Hyperlink", "Help", at, vec![]),
            node("edit", "", at, vec![]),
            node("Schaltfläche", "Pinsel", at, vec![]),
            node("pane", "", at, vec![node("tab item", "Layers", at, vec![])]),
        ] {
            assert!(!thin(&tree("maps.exe", vec![useful.clone()])), "{useful:?}");
        }
    }

    #[test]
    fn a_rich_tree_takes_no_picture() {
        let source = source("notepad.exe");
        let rich = FakeUiTreeReader::sample();
        assert_eq!(frame_if_thin(&rich, &target("notepad.exe")), None);
        assert_eq!(seen(&rich, &target("notepad.exe"), &source), None);
        assert_eq!(source.opens(), 0);
    }

    #[test]
    fn a_thin_tree_gives_one_picture_of_the_permitted_window() {
        for app in ["paint.exe", "Contoso.Maps_1!App"] {
            let source = source("app.exe");
            let picture = seen(&canvas(app), &target(app), &source).unwrap();
            assert_eq!(picture.permitted(), &target(app));
            assert!(picture.data_base64().starts_with("iVBORw0KGgo"));
            assert_eq!((source.opens(), source.grabs()), (1, 1));
            assert_eq!(source.live(), 0, "the capture session stayed open");
        }
    }

    /// Off Windows there is no backend, and on it window 0 is never one.
    #[test]
    fn without_a_capture_a_thin_tree_is_none() {
        let gone = PermittedCapture {
            target: CaptureTarget::Window(0),
            ..target("paint.exe")
        };
        assert_eq!(frame_if_thin(&canvas("paint.exe"), &gone), None);
        for fail in [
            |s: &FakeCaptureSource| s.fail_open(CaptureError::Unsupported),
            |s: &FakeCaptureSource| s.fail_grab(CaptureError::PermissionDenied),
            |s: &FakeCaptureSource| s.fail_owners(CaptureError::TargetGone),
        ] {
            let source = source("paint.exe");
            fail(&source);
            assert_eq!(
                seen(&canvas("paint.exe"), &target("paint.exe"), &source),
                None
            );
        }
    }

    #[test]
    fn an_excluded_or_unnamed_app_is_never_pictured() {
        for (tree_app, target_app) in [
            ("bitwarden.exe", "bitwarden.exe"),
            ("KeePassXC", "app.exe"),
            ("app.exe", "1Password.exe"),
            ("app.exe", ""),
        ] {
            let source = source("app.exe");
            assert_eq!(seen(&canvas(tree_app), &target(target_app), &source), None);
            assert_eq!(source.opens(), 0, "{tree_app} {target_app}");
        }
        // The window's own list of owners is read again by the gate.
        let source = source("dashlane.exe");
        assert_eq!(seen(&canvas("app.exe"), &target("app.exe"), &source), None);
        assert_eq!(source.grabs(), 0);
    }

    #[test]
    fn nothing_the_control_list_hides_is_pictured_and_never_a_whole_display() {
        let at = [10, 40, 80, 24];
        let secret = UiNode {
            password: true,
            ..node("pane", "", at, vec![])
        };
        for hidden in [secret, node("text", "Card number", at, vec![])] {
            let source = source("shop.exe");
            let tree = tree("shop.exe", vec![node("pane", "", at, vec![hidden])]);
            assert!(thin(&tree));
            assert_eq!(seen(&tree, &target("shop.exe"), &source), None);
            assert_eq!(source.opens(), 0);
        }
        let source = source("paint.exe");
        let display = PermittedCapture {
            target: CaptureTarget::Display(0),
            ..target("paint.exe")
        };
        assert_eq!(seen(&canvas("paint.exe"), &display, &source), None);
        assert_eq!(source.opens(), 0);
    }
}
