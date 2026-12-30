//! `tree_walk` over an accessibility API that answers with a list of children: macOS AX and Linux
//! AT-SPI. What must not be read is decided here, once, and tested without a window: a password
//! field is never asked for its text or its children, and a control that did not say what it is
//! could be one, so it is left out and the tree says it is incomplete.

use super::a11y_tree::{A11yError, BoundingBox, TreeLimits, UiNode};
use super::tree_walk::{read_window, Element};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Instant;

/// Controls asked about together. AT-SPI answers a batch in about the time of one question.
const CHUNK: usize = 32;
/// Children read from one control. A list can hold every row of a file.
pub const MAX_ROW: usize = 512;
/// Characters read from one control. An editor can hold a book.
pub const MAX_TEXT: usize = 4096;

/// Where a control's own text belongs. A label's text is its name, as UI Automation has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Text {
    None,
    Value,
    Name,
}

/// What a control says about itself, before its text is asked for.
pub struct Facts<N> {
    pub role: String,
    pub name: String,
    pub bounds: Option<BoundingBox>,
    pub password: bool,
    /// `false` leaves out the control and everything in it: a closed menu, a background tab.
    pub shown: bool,
    pub text: Text,
    pub children: Vec<N>,
}

pub trait Source {
    type Node: Clone;
    /// One answer per node, in order. `None` is a control that did not say enough to be let in.
    fn facts(&self, nodes: &[Self::Node]) -> Vec<Option<Facts<Self::Node>>>;
    /// Never called for a password field, nor with [`Text::None`].
    fn text(&self, node: &Self::Node, belongs: Text) -> Option<String>;
    fn spent(&self) -> bool;
    /// Set when something was left out that a person can see.
    fn missed(&self) -> &Cell<bool>;
}

/// The window and everything shown in it, and whether anything was left out.
pub fn read_listed<S: Source>(
    source: &S,
    window: S::Node,
    limits: TreeLimits,
    start: Instant,
) -> Result<(UiNode, bool), A11yError> {
    let facts = source.facts(std::slice::from_ref(&window)).pop().flatten();
    let Some(facts) = facts else {
        return Err(if source.spent() {
            A11yError::Timeout
        } else {
            A11yError::Backend("the window did not describe itself".into())
        });
    };
    let root = Listed {
        source,
        row: Rc::new(Row {
            nodes: vec![window],
            facts: RefCell::default(),
        }),
        place: 0,
        facts: Rc::new(facts),
    };
    match read_window(&root, &[], limits, start) {
        Ok((node, truncated)) => Ok((node, truncated || source.missed().get())),
        // The time went on listing what is in the window. What it said about itself is kept.
        Err(A11yError::Timeout) if limits.max_nodes > 0 => Ok((root.node(None), true)),
        Err(error) => Err(error),
    }
}

struct Row<N> {
    nodes: Vec<N>,
    /// Filled a chunk at a time, as far as the walk has come.
    facts: RefCell<Vec<Option<Rc<Facts<N>>>>>,
}

struct Listed<'a, S: Source> {
    source: &'a S,
    row: Rc<Row<S::Node>>,
    place: usize,
    facts: Rc<Facts<S::Node>>,
}

impl<'a, S: Source> Listed<'a, S> {
    /// The first control from `place` on that is shown and said what it is.
    fn at(source: &'a S, row: &Rc<Row<S::Node>>, mut place: usize) -> Option<Self> {
        while place < row.nodes.len() {
            let known = row.facts.borrow().len();
            if place >= known {
                if source.spent() {
                    source.missed().set(true);
                    return None;
                }
                let chunk = &row.nodes[known..row.nodes.len().min(known + CHUNK)];
                let mut answers = source.facts(chunk);
                answers.resize_with(chunk.len(), || None);
                if answers.iter().any(Option::is_none) {
                    source.missed().set(true);
                }
                let answers = answers.into_iter().map(|facts| facts.map(Rc::new));
                row.facts.borrow_mut().extend(answers);
            }
            if let Some(facts) = row.facts.borrow()[place].clone().filter(|f| f.shown) {
                return Some(Self {
                    source,
                    row: row.clone(),
                    place,
                    facts,
                });
            }
            place += 1;
        }
        None
    }

    fn node(&self, text: Option<String>) -> UiNode {
        let facts = &self.facts;
        let (name, value) = match (facts.text, text) {
            (Text::Name, Some(text)) => (text, None),
            (_, text) => (facts.name.clone(), text),
        };
        UiNode {
            role: facts.role.clone(),
            name,
            value,
            bounds: facts.bounds,
            password: facts.password,
            children: Vec::new(),
        }
    }
}

impl<S: Source> Element for Listed<'_, S> {
    fn read(&self) -> UiNode {
        let facts = &self.facts;
        let text = (!facts.password && facts.text != Text::None)
            .then(|| self.source.text(&self.row.nodes[self.place], facts.text))
            .flatten()
            .filter(|text| !text.is_empty());
        self.node(text)
    }

    fn window(&self) -> u64 {
        0
    }

    fn first_child(&self) -> Option<Self> {
        if self.facts.password {
            return None;
        }
        let mut nodes = self.facts.children.clone();
        if nodes.len() > MAX_ROW {
            nodes.truncate(MAX_ROW);
            self.source.missed().set(true);
        }
        let row = Rc::new(Row {
            nodes,
            facts: RefCell::default(),
        });
        Self::at(self.source, &row, 0)
    }

    fn next_sibling(&self) -> Option<Self> {
        Self::at(self.source, &self.row, self.place + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os::a11y_tree::{bound_tree, find_named, UiTree};

    /// Controls by index: what each one says, and its text.
    struct Screen {
        controls: Vec<(Option<Control>, &'static str)>,
        asked: RefCell<Vec<usize>>,
        texts: RefCell<Vec<usize>>,
        missed: Cell<bool>,
        /// Answers left before the time is up.
        left: Cell<usize>,
    }

    #[derive(Clone)]
    struct Control {
        role: &'static str,
        name: &'static str,
        password: bool,
        shown: bool,
        text: Text,
        children: Vec<usize>,
    }

    fn control(role: &'static str, name: &'static str, children: Vec<usize>) -> Control {
        Control {
            role,
            name,
            password: false,
            shown: true,
            text: Text::None,
            children,
        }
    }

    impl Screen {
        fn new(controls: Vec<(Option<Control>, &'static str)>) -> Self {
            Self {
                controls,
                asked: RefCell::default(),
                texts: RefCell::default(),
                missed: Cell::new(false),
                left: Cell::new(usize::MAX),
            }
        }

        fn read(&self) -> Result<UiTree, A11yError> {
            let limits = TreeLimits {
                timeout_ms: 250,
                ..TreeLimits::default()
            };
            let (root, truncated) = read_listed(self, 0, limits, Instant::now())?;
            let tree = UiTree {
                app_id: "app".into(),
                pid: 1,
                truncated,
                root,
            };
            bound_tree(tree, limits)
        }
    }

    impl Source for Screen {
        type Node = usize;
        fn facts(&self, nodes: &[usize]) -> Vec<Option<Facts<usize>>> {
            nodes
                .iter()
                .map(|&node| {
                    self.left.set(self.left.get().checked_sub(1)?);
                    self.asked.borrow_mut().push(node);
                    let control = self.controls[node].0.clone()?;
                    Some(Facts {
                        role: control.role.into(),
                        name: control.name.into(),
                        bounds: None,
                        password: control.password,
                        shown: control.shown,
                        text: control.text,
                        children: control.children,
                    })
                })
                .collect()
        }
        fn text(&self, node: &usize, _: Text) -> Option<String> {
            self.texts.borrow_mut().push(*node);
            Some(self.controls[*node].1.into())
        }
        fn spent(&self) -> bool {
            self.left.get() == 0
        }
        fn missed(&self) -> &Cell<bool> {
            &self.missed
        }
    }

    #[test]
    fn a_password_field_is_never_asked_for_its_text_or_what_is_inside_it() {
        let mut field = control("edit", "Password", vec![3]);
        (field.password, field.text) = (true, Text::Value);
        let mut draft = control("edit", "Subject", vec![]);
        draft.text = Text::Value;
        let mut inside = control("text", "", vec![]);
        inside.text = Text::Name;
        let screen = Screen::new(vec![
            (Some(control("window", "Sign in", vec![1, 2])), ""),
            (Some(field), "hunter2"),
            (Some(draft), "Lunch"),
            (Some(inside), "hunter2"),
        ]);
        let tree = screen.read().unwrap();
        assert_eq!(*screen.texts.borrow(), [2]);
        assert_eq!(*screen.asked.borrow(), [0, 1, 2]);
        assert!(tree.root.children[0].password && !tree.truncated);
        let subject = find_named(&tree, Some("edit"), "Subject").unwrap();
        assert_eq!(subject.value.as_deref(), Some("Lunch"));
    }

    #[test]
    fn a_control_that_does_not_say_what_it_is_is_left_out_and_the_tree_says_so() {
        let screen = Screen::new(vec![
            (Some(control("window", "Sign in", vec![1, 2])), ""),
            (None, "hunter2"),
            (Some(control("button", "Go", vec![])), ""),
        ]);
        let tree = screen.read().unwrap();
        assert!(tree.truncated && screen.texts.borrow().is_empty());
        assert_eq!(tree.root.children.len(), 1);
        assert_eq!(tree.root.children[0].name, "Go");
        let silent = Screen::new(vec![(None, "")]);
        assert!(matches!(silent.read(), Err(A11yError::Backend(_))));
    }

    #[test]
    fn what_is_not_shown_is_left_out_with_everything_in_it() {
        let mut tab = control("document", "Another tab", vec![3]);
        tab.shown = false;
        let screen = Screen::new(vec![
            (Some(control("window", "Browser", vec![1, 2])), ""),
            (Some(tab), ""),
            (Some(control("button", "Back", vec![])), ""),
            (Some(control("text", "private", vec![])), ""),
        ]);
        let tree = screen.read().unwrap();
        assert!(!tree.truncated, "nothing a person can see was left out");
        assert_eq!(tree.root.children.len(), 1);
        assert!(!screen.asked.borrow().contains(&3));
    }

    #[test]
    fn a_label_is_named_by_its_text() {
        let mut label = control("text", "", vec![]);
        label.text = Text::Name;
        let screen = Screen::new(vec![
            (Some(control("window", "", vec![1])), ""),
            (Some(label), "Total: 4"),
        ]);
        let tree = screen.read().unwrap();
        let label = find_named(&tree, Some("text"), "Total: 4").unwrap();
        assert_eq!(label.value, None);
    }

    #[test]
    fn running_out_of_time_keeps_what_was_read() {
        let row = |count: usize| {
            let mut controls = vec![(Some(control("window", "List", (1..=count).collect())), "")];
            controls.extend((0..count).map(|_| (Some(control("button", "Row", vec![])), "")));
            Screen::new(controls)
        };
        let screen = row(CHUNK * 3);
        screen.left.set(1 + CHUNK);
        let tree = screen.read().unwrap();
        assert!(tree.truncated);
        assert_eq!(tree.root.children.len(), CHUNK);

        let screen = row(4);
        screen.left.set(0);
        assert_eq!(screen.read().unwrap_err(), A11yError::Timeout);

        // The window answered, and the deadline passed before anything in it could be read.
        let screen = row(4);
        let none = TreeLimits {
            timeout_ms: 0,
            ..TreeLimits::default()
        };
        let (window, truncated) = read_listed(&screen, 0, none, Instant::now()).unwrap();
        assert!(truncated && window.children.is_empty());
        assert_eq!(window.name, "List");
        assert_eq!(*screen.asked.borrow(), [0]);

        let screen = row(MAX_ROW + 1);
        let tree = screen.read().unwrap();
        assert!(tree.truncated && !screen.asked.borrow().contains(&(MAX_ROW + 1)));
    }
}
