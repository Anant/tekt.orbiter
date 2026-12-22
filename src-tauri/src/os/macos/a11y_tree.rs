//! macOS AX tree reader stub. Focus already uses AX for the focused control; a bounded, redacted
//! tree for Guide is later work on top of this trait.

use crate::os::a11y_tree::{UiTreeReader, UnsupportedUiTreeReader};

pub fn mac_ui_tree_reader() -> Box<dyn UiTreeReader> {
    Box::new(UnsupportedUiTreeReader {
        reason: "macOS AX tree reader is not built yet",
    })
}
