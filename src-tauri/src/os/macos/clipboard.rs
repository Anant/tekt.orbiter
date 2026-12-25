//! The macOS pasteboard, through the `pbcopy` every Mac has.

use std::io::Write;
use std::process::{Command, Stdio};

pub struct MacClipboard;

impl crate::os::Clipboard for MacClipboard {
    fn copy(&mut self, text: &str) -> Result<(), String> {
        let mut child = Command::new("/usr/bin/pbcopy")
            // An app started from the Dock has no locale, and pbcopy then reads Mac Roman.
            .env("LC_CTYPE", "UTF-8")
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|e| format!("pbcopy did not start: {e}"))?;
        let written = child
            .stdin
            .take()
            .map(|mut to| to.write_all(text.as_bytes()));
        let ended = child.wait().map_err(|e| format!("pbcopy: {e}"))?;
        match written {
            Some(Ok(())) if ended.success() => Ok(()),
            _ => Err(format!("pbcopy failed: {ended}")),
        }
    }

    fn paste_keys(&self) -> &'static str {
        "Cmd+V"
    }
}
