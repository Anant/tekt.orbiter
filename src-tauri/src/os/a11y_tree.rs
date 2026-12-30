//! Bounded accessibility-tree reader (N17): UI Automation on Windows, AX on macOS, AT-SPI on Linux.
//! Password values never leave this module, and an excluded application is refused before the tree is
//! returned.

use super::capture::{normalize_app_id, AppIdentity, Exclusions};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::time::{Duration, Instant};

pub const DEFAULT_MAX_DEPTH: u32 = 12;
pub const DEFAULT_MAX_NODES: usize = 400;
pub const DEFAULT_TIMEOUT: Duration = Duration::from_millis(50);
pub const MAX_TIMEOUT: Duration = Duration::from_millis(250);
pub const REDACTED: &str = "[redacted]";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TreeLimits {
    pub max_depth: u32,
    pub max_nodes: usize,
    pub timeout_ms: u64,
}

impl Default for TreeLimits {
    fn default() -> Self {
        Self {
            max_depth: DEFAULT_MAX_DEPTH,
            max_nodes: DEFAULT_MAX_NODES,
            timeout_ms: DEFAULT_TIMEOUT.as_millis() as u64,
        }
    }
}

impl TreeLimits {
    pub fn timeout(&self) -> Duration {
        Duration::from_millis(self.timeout_ms).min(MAX_TIMEOUT)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoundingBox {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl BoundingBox {
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.width && y < self.y + self.height
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiNode {
    pub role: String,
    pub name: String,
    pub value: Option<String>,
    pub bounds: Option<BoundingBox>,
    pub password: bool,
    pub children: Vec<UiNode>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiTree {
    pub app_id: String,
    pub pid: u32,
    pub truncated: bool,
    pub root: UiNode,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum A11yError {
    Timeout,
    Empty,
    Excluded(String),
    ExclusionUnknown(String),
    Unsupported(&'static str),
    Backend(String),
}

impl fmt::Display for A11yError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Timeout => write!(f, "the accessibility tree timed out"),
            Self::Empty => write!(f, "the accessibility tree was empty"),
            Self::Excluded(app) => write!(f, "{app} is excluded from accessibility reads"),
            Self::ExclusionUnknown(why) => write!(f, "{why}"),
            Self::Unsupported(why) => write!(f, "{why}"),
            Self::Backend(why) => write!(f, "{why}"),
        }
    }
}

pub trait UiTreeReader: Send + Sync {
    fn read_focused(&self, limits: TreeLimits) -> Result<UiTree, A11yError>;
    fn read_window(&self, window: u64, limits: TreeLimits) -> Result<UiTree, A11yError>;
}

/// The caller supplies the loaded list. An unloaded `Exclusions` refuses every read.
pub fn native(exclusions: Exclusions) -> Option<Box<dyn UiTreeReader>> {
    super::windows::ui_tree_reader(exclusions.clone())
        .or_else(|| super::linux::ui_tree_reader(exclusions.clone()))
        .or_else(|| super::macos::ui_tree_reader(exclusions))
}

pub fn check_exclusions(exclusions: &Exclusions, owner: &AppIdentity) -> Result<(), A11yError> {
    exclusions
        .check(std::slice::from_ref(owner))
        .map_err(|e| match e {
            super::CaptureError::Excluded(app) => A11yError::Excluded(app),
            super::CaptureError::ExclusionUnknown(why) => A11yError::ExclusionUnknown(why),
            other => A11yError::Backend(format!("{other:?}")),
        })
}

pub fn redact_passwords(node: &mut UiNode) {
    if node.password || looks_like_password_role(&node.role) {
        node.password = true;
        node.value = None;
        // What was typed can be a control of its own inside the field.
        node.children.clear();
        if !node.name.is_empty() {
            node.name = REDACTED.into();
        }
    }
    for child in &mut node.children {
        redact_passwords(child);
    }
}

fn looks_like_password_role(role: &str) -> bool {
    let r = role.to_ascii_lowercase();
    r.contains("password")
}

pub fn bound_tree(mut tree: UiTree, limits: TreeLimits) -> Result<UiTree, A11yError> {
    redact_passwords(&mut tree.root);
    let mut count = 0usize;
    let truncated = prune(&mut tree.root, 0, limits, &mut count);
    tree.truncated |= truncated;
    if count == 0 {
        return Err(A11yError::Empty);
    }
    Ok(tree)
}

fn prune(node: &mut UiNode, depth: u32, limits: TreeLimits, count: &mut usize) -> bool {
    if *count >= limits.max_nodes {
        node.children.clear();
        return true;
    }
    *count += 1;
    if depth >= limits.max_depth {
        let had = !node.children.is_empty();
        node.children.clear();
        return had;
    }
    let mut truncated = false;
    let mut kept = Vec::new();
    for mut child in node.children.drain(..) {
        if *count >= limits.max_nodes {
            truncated = true;
            break;
        }
        truncated |= prune(&mut child, depth + 1, limits, count);
        kept.push(child);
    }
    node.children = kept;
    truncated
}

pub fn find_named<'a>(tree: &'a UiTree, role: Option<&str>, name: &str) -> Option<&'a UiNode> {
    find_named_in(&tree.root, role, name)
}

fn find_named_in<'a>(node: &'a UiNode, role: Option<&str>, name: &str) -> Option<&'a UiNode> {
    let role_ok = role.is_none_or(|r| node.role.eq_ignore_ascii_case(r));
    if role_ok && node.name.eq_ignore_ascii_case(name) && !node.password {
        return Some(node);
    }
    for child in &node.children {
        if let Some(found) = find_named_in(child, role, name) {
            return Some(found);
        }
    }
    None
}

pub fn find_at<'a>(tree: &'a UiTree, x: i32, y: i32) -> Option<&'a UiNode> {
    find_at_in(&tree.root, x, y)
}

fn find_at_in(node: &UiNode, x: i32, y: i32) -> Option<&UiNode> {
    let mut hit = node.bounds.filter(|b| b.contains(x, y)).map(|_| node);
    for child in &node.children {
        if let Some(found) = find_at_in(child, x, y) {
            hit = Some(found);
        }
    }
    hit
}

pub fn deadline_exceeded(start: Instant, limits: TreeLimits) -> bool {
    start.elapsed() >= limits.timeout()
}

pub fn owner(app_id: impl Into<String>, pid: u32) -> AppIdentity {
    AppIdentity {
        app_id: normalize_app_id(&app_id.into()),
        pid,
    }
}

/// Mock reader over a prepared tree. Caps, redaction and lookup run through the shared pipeline.
pub struct FakeUiTreeReader {
    tree: UiTree,
    exclusions: Exclusions,
}

impl FakeUiTreeReader {
    pub fn new(tree: UiTree) -> Self {
        let exclusions = Exclusions::default();
        exclusions.set(Vec::<String>::new());
        Self { tree, exclusions }
    }

    pub fn with_exclusions(tree: UiTree, apps: &[&str]) -> Self {
        let exclusions = Exclusions::default();
        exclusions.set(apps.iter().copied());
        Self { tree, exclusions }
    }

    pub fn sample() -> UiTree {
        UiTree {
            app_id: "notepad".into(),
            pid: 11,
            truncated: false,
            root: UiNode {
                role: "Window".into(),
                name: "Untitled".into(),
                value: None,
                bounds: Some(BoundingBox {
                    x: 0,
                    y: 0,
                    width: 400,
                    height: 300,
                }),
                password: false,
                children: vec![
                    UiNode {
                        role: "Edit".into(),
                        name: "Password".into(),
                        value: Some("hunter2".into()),
                        bounds: Some(BoundingBox {
                            x: 10,
                            y: 10,
                            width: 200,
                            height: 24,
                        }),
                        password: true,
                        children: vec![],
                    },
                    UiNode {
                        role: "Button".into(),
                        name: "Save".into(),
                        value: None,
                        bounds: Some(BoundingBox {
                            x: 10,
                            y: 50,
                            width: 80,
                            height: 24,
                        }),
                        password: false,
                        children: vec![],
                    },
                    deep_chain(8),
                ],
            },
        }
    }
}

fn deep_chain(depth: u32) -> UiNode {
    if depth == 0 {
        UiNode {
            role: "Text".into(),
            name: "leaf".into(),
            value: Some("ok".into()),
            bounds: None,
            password: false,
            children: vec![],
        }
    } else {
        UiNode {
            role: "Group".into(),
            name: format!("d{depth}"),
            value: None,
            bounds: None,
            password: false,
            children: vec![deep_chain(depth - 1)],
        }
    }
}

impl UiTreeReader for FakeUiTreeReader {
    fn read_focused(&self, limits: TreeLimits) -> Result<UiTree, A11yError> {
        check_exclusions(&self.exclusions, &owner(&self.tree.app_id, self.tree.pid))?;
        bound_tree(self.tree.clone(), limits)
    }

    fn read_window(&self, _window: u64, limits: TreeLimits) -> Result<UiTree, A11yError> {
        self.read_focused(limits)
    }
}

pub struct UnsupportedUiTreeReader {
    pub reason: &'static str,
}

impl UiTreeReader for UnsupportedUiTreeReader {
    fn read_focused(&self, _limits: TreeLimits) -> Result<UiTree, A11yError> {
        Err(A11yError::Unsupported(self.reason))
    }

    fn read_window(&self, _window: u64, _limits: TreeLimits) -> Result<UiTree, A11yError> {
        Err(A11yError::Unsupported(self.reason))
    }
}

pub fn to_json(tree: &UiTree) -> Result<String, A11yError> {
    serde_json::to_string(tree).map_err(|e| A11yError::Backend(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_values_are_redacted_and_never_serialized() {
        let reader = FakeUiTreeReader::new(FakeUiTreeReader::sample());
        let tree = reader.read_focused(TreeLimits::default()).unwrap();
        let password = find_named_in_unfiltered(&tree.root, "Edit").unwrap();
        assert!(password.password);
        assert_eq!(password.value, None);
        assert_eq!(password.name, REDACTED);
        let json = to_json(&tree).unwrap();
        assert!(!json.contains("hunter2"));
        assert!(json.contains(REDACTED));
    }

    #[test]
    fn nothing_inside_a_password_field_is_kept() {
        let mut tree = FakeUiTreeReader::sample();
        let mut typed = tree.root.children[1].clone();
        typed.name = "hunter2".into();
        tree.root.children[0].children.push(typed);
        let tree = bound_tree(tree, TreeLimits::default()).unwrap();
        assert!(!to_json(&tree).unwrap().contains("hunter2"));
    }

    fn find_named_in_unfiltered<'a>(node: &'a UiNode, role: &str) -> Option<&'a UiNode> {
        if node.role == role {
            return Some(node);
        }
        node.children
            .iter()
            .find_map(|c| find_named_in_unfiltered(c, role))
    }

    #[test]
    fn depth_and_node_caps_truncate() {
        let reader = FakeUiTreeReader::new(FakeUiTreeReader::sample());
        let tree = reader
            .read_focused(TreeLimits {
                max_depth: 2,
                max_nodes: 400,
                timeout_ms: 50,
            })
            .unwrap();
        assert!(tree.truncated);
        assert!(max_depth(&tree.root, 0) <= 2);

        let tree = reader
            .read_focused(TreeLimits {
                max_depth: 12,
                max_nodes: 3,
                timeout_ms: 50,
            })
            .unwrap();
        assert!(tree.truncated);
        assert!(count_nodes(&tree.root) <= 3);
    }

    fn max_depth(node: &UiNode, depth: u32) -> u32 {
        node.children
            .iter()
            .map(|c| max_depth(c, depth + 1))
            .max()
            .unwrap_or(depth)
    }

    fn count_nodes(node: &UiNode) -> usize {
        1 + node.children.iter().map(count_nodes).sum::<usize>()
    }

    #[test]
    fn target_lookup_by_name_and_point() {
        let reader = FakeUiTreeReader::new(FakeUiTreeReader::sample());
        let tree = reader.read_focused(TreeLimits::default()).unwrap();
        let save = find_named(&tree, Some("Button"), "Save").unwrap();
        assert_eq!(save.name, "Save");
        assert!(find_named(&tree, Some("Edit"), "Password").is_none());
        let hit = find_at(&tree, 20, 55).unwrap();
        assert_eq!(hit.name, "Save");
    }

    #[test]
    fn excluded_app_is_refused() {
        let reader = FakeUiTreeReader::with_exclusions(FakeUiTreeReader::sample(), &["notepad"]);
        assert!(matches!(
            reader.read_focused(TreeLimits::default()),
            Err(A11yError::Excluded(_))
        ));
    }

    #[test]
    fn unloaded_exclusions_fail_closed() {
        let reader = FakeUiTreeReader {
            tree: FakeUiTreeReader::sample(),
            exclusions: Exclusions::default(),
        };
        assert!(matches!(
            reader.read_focused(TreeLimits::default()),
            Err(A11yError::ExclusionUnknown(_))
        ));
    }

    #[test]
    fn a_missing_reader_reports_unsupported() {
        let system = UnsupportedUiTreeReader {
            reason: "no tree reader on this system",
        };
        let session = UnsupportedUiTreeReader {
            reason: "no tree reader in this session",
        };
        assert!(matches!(
            system.read_focused(TreeLimits::default()),
            Err(A11yError::Unsupported(_))
        ));
        assert!(matches!(
            session.read_window(1, TreeLimits::default()),
            Err(A11yError::Unsupported(_))
        ));
    }
}
