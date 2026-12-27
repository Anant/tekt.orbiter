//! Linux AT-SPI tree reader stub. Drive mode already inspects AT-SPI for a focused control; a
//! bounded, redacted tree for Guide is Wave 2 work on top of this trait.

use crate::os::a11y_tree::{UiTreeReader, UnsupportedUiTreeReader};

pub fn linux_ui_tree_reader() -> Box<dyn UiTreeReader> {
    Box::new(UnsupportedUiTreeReader {
        reason: "Linux AT-SPI tree reader is not built yet",
    })
}
