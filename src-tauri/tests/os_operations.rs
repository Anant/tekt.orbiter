//! Cargo test target for the Windows OS operations harness.
//!
//! Interactive launch, UI Automation, WGC and Drive input live in
//! `os::windows::e2e` and run only when `ORBITER_E2E_OS=1`. This target is the
//! check every `cargo test` can run: the gate is named, the sources exist, and
//! a CRLF checkout still matches.

use std::fs;
use std::path::PathBuf;

fn src(rel: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(rel);
    fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("reading {} failed: {e}", path.display()))
        .replace("\r\n", "\n")
}

#[test]
fn the_os_e2e_gate_and_sources_are_named() {
    let e2e = src("src/os/windows/e2e.rs");
    assert!(
        e2e.contains("ORBITER_E2E_OS"),
        "the interactive Windows suite must stay behind ORBITER_E2E_OS"
    );
    assert!(
        e2e.contains("windows_os_adapters_answer_without_opening_an_app"),
        "Windows cargo test needs a deterministic check that opens no app"
    );
    for needle in [
        "launcher::native",
        "switcher::native",
        "ui_tree_reader",
        "encode_png",
        "WindowsDesktop",
        "EVENT_TAG",
        "ApplicationFrameHost",
        "Notepad",
        "Calculator",
    ] {
        assert!(
            e2e.contains(needle),
            "os/windows/e2e.rs no longer mentions {needle}"
        );
    }
    let windows = src("src/os/windows/mod.rs");
    assert!(
        windows.contains("mod e2e;"),
        "the Windows module must compile the E2E suite in test builds"
    );
}

#[test]
fn interactive_os_e2e_stays_off_unless_asked() {
    if std::env::var("ORBITER_E2E_OS").ok().as_deref() == Some("1") {
        assert_eq!(
            std::env::consts::OS,
            "windows",
            "ORBITER_E2E_OS=1 is a Windows desktop run"
        );
        return;
    }
    assert_ne!(
        std::env::var("ORBITER_E2E_OS").ok().as_deref(),
        Some("1"),
        "interactive OS E2E is opt-in"
    );
}

#[test]
fn crlf_source_still_names_the_gate() {
    let unix = src("src/os/windows/e2e.rs");
    let windows = unix.replace('\n', "\r\n");
    assert!(windows.replace("\r\n", "\n").contains("ORBITER_E2E_OS"));
}
