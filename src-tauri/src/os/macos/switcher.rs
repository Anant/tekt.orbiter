//! macOS window switcher. Focusing a running app is `/usr/bin/open -b` with its bundle ID, and it
//! counts only once `lsappinfo` says that process is in front.

#[cfg(target_os = "macos")]
use crate::os::launcher::run_argv;
#[cfg(target_os = "macos")]
use crate::os::switcher::SWITCH_TIMEOUT;
use crate::os::switcher::{
    display_name_for_app_id, CatalogSwitcher, SwitchBackend, SwitchError, WindowInfo, WINDOW_CAP,
};
#[cfg(target_os = "macos")]
use std::path::Path;
#[cfg(target_os = "macos")]
use std::time::{Duration, Instant};

pub type MacWindowSwitcher = CatalogSwitcher<MacSwitchBackend>;

pub fn mac_window_switcher() -> MacWindowSwitcher {
    CatalogSwitcher::new(MacSwitchBackend)
}

pub struct MacSwitchBackend;

impl SwitchBackend for MacSwitchBackend {
    fn windows(&self) -> Result<Vec<WindowInfo>, SwitchError> {
        #[cfg(target_os = "macos")]
        {
            list_apps()
        }
        #[cfg(not(target_os = "macos"))]
        {
            Err(SwitchError::Unsupported(
                "the macOS window switcher is only available on macOS",
            ))
        }
    }

    fn focus_window(&self, window: &WindowInfo) -> Result<(), SwitchError> {
        #[cfg(target_os = "macos")]
        {
            let until = Instant::now() + SWITCH_TIMEOUT;
            activate(window, run, || {
                std::thread::sleep(Duration::from_millis(50));
                Instant::now() < until
            })
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = window;
            Err(SwitchError::Unsupported(
                "the macOS window switcher is only available on macOS",
            ))
        }
    }
}

#[cfg(target_os = "macos")]
fn run(program: &str, args: &[&str]) -> Result<String, SwitchError> {
    run_argv(Path::new(program), args, SWITCH_TIMEOUT).map_err(SwitchError::from)
}

const LSAPPINFO: &str = "/usr/bin/lsappinfo";

#[cfg(target_os = "macos")]
fn list_apps() -> Result<Vec<WindowInfo>, SwitchError> {
    // `lsappinfo list` prints bundle ids without going through a shell. Window titles are not read.
    if !Path::new(LSAPPINFO).is_file() {
        return Err(SwitchError::Backend("lsappinfo is missing".into()));
    }
    Ok(parse_lsappinfo(&run(LSAPPINFO, &["list"])?))
}

/// `open` succeeds when it handed the request over, not when the app came forward, so the front
/// process is read back. `again` waits, and is false once there is no time left.
pub fn activate(
    window: &WindowInfo,
    run: impl Fn(&str, &[&str]) -> Result<String, SwitchError>,
    mut again: impl FnMut() -> bool,
) -> Result<(), SwitchError> {
    run("/usr/bin/open", &["-b", &window.app_id])?;
    loop {
        let front = run(LSAPPINFO, &["front"])?;
        let info = run(LSAPPINFO, &["info", "-only", "pid", front.trim()])?;
        if front_pid(&info) == Some(window.pid) {
            return Ok(());
        }
        if !again() {
            return Err(SwitchError::Backend(format!(
                "macOS did not bring {} to the front",
                window.app_name
            )));
        }
    }
}

/// `"pid"=123`, or `pid = 123` as `lsappinfo list` spells it.
pub fn front_pid(info: &str) -> Option<u32> {
    info.lines()
        .find_map(|line| field(line, "pid"))?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}

fn field<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let (name, value) = line.split_once('=')?;
    (name.trim().trim_matches('"') == key).then(|| value.trim())
}

/// One entry per application: a `N) "Name" ASN:…` heading, then its fields in either order.
/// Helpers without a window say `BackgroundOnly` or `UIElement`; those are not open apps.
pub fn parse_lsappinfo(stdout: &str) -> Vec<WindowInfo> {
    let mut out = Vec::new();
    let (mut pid, mut app_id, mut label) = (0u32, String::new(), None);
    for line in stdout.lines() {
        let line = line.trim();
        if let Some((_, rest)) = line
            .split_once(") \"")
            .filter(|(n, _)| n.bytes().all(|b| b.is_ascii_digit()))
        {
            (pid, app_id) = (0, String::new());
            label = rest.split_once('"').map(|(name, _)| name.to_string());
        } else if let Some(rest) = field(line, "bundleID").filter(|v| v.starts_with('"')) {
            app_id = rest.trim_matches('"').to_string();
        } else if let Some(rest) = field(line, "pid") {
            let mut words = rest.split_whitespace();
            pid = words.next().and_then(|s| s.parse().ok()).unwrap_or(0);
            if words.any(|w| w.starts_with("type=") && w != "type=\"Foreground\"") {
                pid = 0;
            }
        }
        if pid != 0 && !app_id.is_empty() {
            out.push(WindowInfo {
                id: pid as u64,
                app_name: label
                    .take()
                    .filter(|name| !name.is_empty())
                    .unwrap_or_else(|| display_name_for_app_id(&app_id)),
                app_id: std::mem::take(&mut app_id),
                pid,
            });
            pid = 0;
            if out.len() >= WINDOW_CAP {
                break;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lsappinfo_bundle_ids() {
        let text = "pid = 12\nbundleID = \"com.google.Chrome\"\npid = 15\nbundleID = \"com.tinyspeck.slackmacgap\"\n";
        let windows = parse_lsappinfo(text);
        assert_eq!(windows.len(), 2);
        assert_eq!(windows[0].pid, 12);
        assert_eq!(windows[0].app_id, "com.google.Chrome");
    }

    #[test]
    fn real_entries_carry_a_name_and_helpers_are_not_open_apps() {
        let text = r#" 1) "loginwindow" ASN:0x0-0x1001:
    bundleID="com.apple.loginwindow"
    bundle path="/System/Library/CoreServices/loginwindow.app"
    pid = 150 type="UIElement" flavor=3 Version="9.0" fileType="APPL"
 2) "Slack" ASN:0x0-0x2002: (in front)
    bundleID="com.tinyspeck.slackmacgap"
    pid = 812 type="Foreground" flavor=3 Version="4.1" fileType="APPL"
 3) "nobundle" ASN:0x0-0x3003:
    bundleID=[ NULL ]
    pid = 900 type="Foreground" flavor=3
"#;
        let windows = parse_lsappinfo(text);
        assert_eq!(windows.len(), 1, "{windows:?}");
        assert_eq!(windows[0].app_name, "Slack");
        assert_eq!(windows[0].app_id, "com.tinyspeck.slackmacgap");
        assert_eq!((windows[0].id, windows[0].pid), (812, 812));
    }

    fn slack() -> WindowInfo {
        WindowInfo {
            id: 812,
            app_id: "com.tinyspeck.slackmacgap".into(),
            app_name: "Slack".into(),
            pid: 812,
        }
    }

    #[test]
    fn switching_names_the_bundle_and_waits_until_it_is_in_front() {
        let calls = std::cell::RefCell::new(Vec::new());
        let looks = std::cell::Cell::new(0);
        let run = |program: &str, args: &[&str]| {
            calls
                .borrow_mut()
                .push(format!("{program} {}", args.join(" ")));
            Ok(match args[0] {
                "front" => "ASN:0x0-0x2002:\n".into(),
                "info" => {
                    looks.set(looks.get() + 1);
                    format!("\"pid\"={}\n", if looks.get() < 3 { 77 } else { 812 })
                }
                _ => String::new(),
            })
        };
        activate(&slack(), run, || true).unwrap();
        let calls = calls.into_inner();
        assert_eq!(calls[0], "/usr/bin/open -b com.tinyspeck.slackmacgap");
        assert_eq!(
            calls[2],
            "/usr/bin/lsappinfo info -only pid ASN:0x0-0x2002:"
        );
        assert_eq!(looks.get(), 3);
    }

    #[test]
    fn an_app_that_never_comes_forward_is_a_failure() {
        let mut tries = 3;
        let result = activate(
            &slack(),
            |_, _| Ok("\"pid\"=77".into()),
            || {
                tries -= 1;
                tries > 0
            },
        );
        assert!(matches!(result, Err(SwitchError::Backend(why)) if why.contains("Slack")));
        let refused = activate(
            &slack(),
            |_, _| Err(SwitchError::Backend("open exited 1".into())),
            || panic!("nothing was opened, so there is nothing to wait for"),
        );
        assert!(refused.is_err());
    }

    /// The format is Apple's and undocumented. If it moves, this names the output that moved.
    #[cfg(target_os = "macos")]
    #[test]
    fn this_mac_still_prints_what_the_parser_reads() {
        let list = run(LSAPPINFO, &["list"]).unwrap();
        if list.contains("type=\"Foreground\"") {
            assert!(!parse_lsappinfo(&list).is_empty(), "{list}");
        }
        let front = run(LSAPPINFO, &["front"]).unwrap();
        if front.contains("ASN:0x0-0x") {
            let info = run(LSAPPINFO, &["info", "-only", "pid", front.trim()]).unwrap();
            assert!(front_pid(&info).is_some(), "{front} {info}");
        }
    }
}
