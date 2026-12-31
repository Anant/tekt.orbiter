//! The whole loop against a real window: tree reader, hit test, hands and classifier, with only the
//! model and the user scripted. The other tests here use fakes, which is how a hit test that asked
//! GTK 4 about the wrong corner of the screen went unseen.
use super::{
    safety::{Classifier, Safety},
    stage::Stage,
    *,
};
use crate::assist::{Leading, PlanError, PlannerModel};
use crate::os::{a11y_tree, launcher, platform, switcher};
use crate::session::CancelToken;
use std::process::{Child, Command};
use std::sync::{Arc, Mutex};

/// A field and two buttons that say in a label what happened to them.
const APP: &str = r#"
import sys, gi
version = sys.argv[1]
gi.require_version("Gtk", version)
gi.require_version("Gdk", version)
from gi.repository import GLib
GLib.set_prgname("driveprobe")
from gi.repository import Gdk, Gtk
three = version == "3.0"
def show(app=None):
    window = Gtk.Window(title="Probe") if three else Gtk.ApplicationWindow(application=app, title="Probe")
    window.set_default_size(320, 240)
    box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
    window.add(box) if three else window.set_child(box)
    draft, said = Gtk.Entry(), Gtk.Label(label="untouched")
    if three: draft.get_accessible().set_name("Draft")
    else: draft.update_property([Gtk.AccessibleProperty.LABEL], ["Draft"])
    seen = []
    def note(what):
        seen.append(what)
        said.set_text("; ".join(seen))
    draft.connect("changed", lambda entry: note("text " + entry.get_text()))
    rows = [Gtk.Button(label="Italic"), draft, said]
    for name in ["Bold", "Delete"]:
        button = Gtk.Button(label=name)
        button.connect("clicked", lambda _, name=name: note("pressed " + name))
        rows.append(button)
    secret = Gtk.Entry(visibility=False) if three else Gtk.PasswordEntry()
    if three: secret.get_accessible().set_name("Secret")
    else: secret.update_property([Gtk.AccessibleProperty.LABEL], ["Secret"])
    rows += [Gtk.Button(label="Archive", sensitive=False), secret]
    for row in rows:
        box.pack_start(row, False, False, 0) if three else box.append(row)
    window.show_all() if three else window.present()
    if three: Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD).set_text("copied earlier", -1)
    else: window.get_clipboard().set("copied earlier")
if three:
    show()
    Gtk.main()
else:
    app = Gtk.Application(application_id="org.example.driveprobe")
    app.connect("activate", show)
    app.run([])
"#;

struct App(Child);
impl App {
    fn open(toolkit: &str) -> Self {
        let app = Self(
            Command::new("python3")
                .args(["-c", APP, toolkit])
                .spawn()
                .unwrap(),
        );
        for _ in 0..100 {
            std::thread::sleep(Duration::from_millis(100));
            if app.said().is_some() {
                return app;
            }
        }
        panic!("the test window did not open");
    }

    /// What the window's own label says, read the way Drive reads it.
    fn said(&self) -> Option<String> {
        let windows = switcher::native()?.list().ok()?;
        let window = windows.iter().find(|w| w.pid == self.0.id())?;
        let tree = a11y_tree::native(Classifier::default().exclusions().clone())?
            .read_window(window.id, Default::default())
            .ok()?;
        let mut stack = vec![&tree.root];
        while let Some(node) = stack.pop() {
            if node.name == "untouched"
                || node.name.starts_with("text ")
                || node.name.starts_with("pressed ")
            {
                return Some(node.name.clone());
            }
            stack.extend(&node.children);
        }
        None
    }
}
impl Drop for App {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Clicks a control by the position the scene gave for its name, as a model does. The password field
/// is in no scene, so `LAST` clicks one row below the last control that is.
const LAST: &str = "click below Archive";
struct Reads(Mutex<std::vec::IntoIter<&'static str>>);
impl PlannerModel for Reads {
    fn complete(&self, user: &str, _: &CancelToken) -> Result<String, PlanError> {
        let step = self.0.lock().unwrap().next().unwrap_or("done");
        assert!(!user.contains("Secret"), "{user}");
        let at = |name: &str| {
            let control = user
                .lines()
                .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
                .find(|control| control["name"] == name)
                .unwrap_or_else(|| panic!("{name} is not in the scene: {user}"));
            (
                control["x"].as_i64().unwrap(),
                control["y"].as_i64().unwrap(),
            )
        };
        let line = match step.strip_prefix("click ") {
            None => step.to_string(),
            Some(_) if step == LAST => {
                let ((x, y), (_, above)) = (at("Archive"), at("Delete"));
                format!("click {x} {}", 2 * y - above)
            }
            Some(name) => format!("click {} {}", at(name).0, at(name).1),
        };
        Ok(serde_json::json!({"summary": "", "lines": [line]}).to_string())
    }
}

/// Lets a countdown run out and answers what asks. `cancel` presses Cancel on the first countdown.
#[derive(Default)]
struct User {
    asked: Vec<(String, bool)>,
    cancel: bool,
    /// Says no to a paste.
    keeps_clipboard: bool,
    pasted_into: Vec<String>,
}
impl sealed::Window for User {}
impl Window for User {
    fn ask(&mut self, _: &Session, prompt: Prompt<'_>, safe: bool, reply: Sender<ConfirmPolicy>) {
        let mut paste = false;
        if let Prompt::Action { target, place, .. } = prompt {
            self.asked.push((target.element.clone(), safe));
            paste = target.effect == Effect::Paste;
            self.pasted_into.extend(place.filter(|_| paste));
        }
        let answer = match safe {
            false if paste && self.keeps_clipboard => ConfirmPolicy::Deny,
            true if self.cancel => ConfirmPolicy::Deny,
            true => ConfirmPolicy::Visible,
            false => ConfirmPolicy::Yes,
        };
        reply.send(answer).unwrap();
        // The view keeps its side open until the prompt is over.
        std::mem::forget(reply);
    }
}

fn drive(steps: Vec<&'static str>, user: &mut User) -> (Result<(), Stop>, String) {
    platform::drive_ready().unwrap();
    let safety: Arc<dyn Safety> = Arc::new(Classifier::default());
    let stage = Stage::new(
        platform::drive_hands(),
        launcher::native().unwrap(),
        switcher::native().unwrap(),
        a11y_tree::native(safety.exclusions().clone()).unwrap(),
        safety,
        false,
    );
    let mut request = PlanRequest::new("switch to driveprobe and type milk");
    request.mode = Mode::Drive;
    request.leading = Some(Leading {
        app: "driveprobe".into(),
        task: "type milk".into(),
    });
    let mut drive = Drive::begin(Default::default(), request, stage, user).unwrap();
    let result = drive.run_turn(&Reads(Mutex::new(steps.into_iter())), user);
    let report = drive.report(&result);
    (result, report)
}

/// `dbus-run-session -- xvfb-run` with a window manager running, `python3-gi` and GTK 3 and 4.
#[test]
#[ignore = "requires an isolated Xvfb display, a session bus, a window manager and python3-gi"]
fn a_real_window_is_read_clicked_and_typed_into_and_only_the_risky_step_asks() {
    for toolkit in ["3.0", "4.0"] {
        let app = App::open(toolkit);
        let mut user = User::default();
        let steps = vec![
            "click Draft",
            "type \"milk\"",
            "click Bold",
            "click Delete",
            "done",
        ];
        let (result, report) = drive(steps, &mut user);
        assert_eq!(result, Ok(()), "GTK {toolkit}: {report} {:?}", user.asked);
        let said = app.said().unwrap();
        assert!(
            said.ends_with("text milk; pressed Bold; pressed Delete"),
            "GTK {toolkit}: {said}"
        );
        let counted: Vec<bool> = user.asked.iter().map(|(_, safe)| *safe).collect();
        // Opening asks, the routine steps count down, and Delete asks.
        assert_eq!(counted, [false, true, true, true, false], "GTK {toolkit}");
        assert!(user.asked[4].0.contains("Delete"), "{:?}", user.asked);
    }
}

#[test]
#[ignore = "requires an isolated Xvfb display, a session bus, a window manager and python3-gi"]
fn cancel_during_a_countdown_leaves_a_real_window_alone() {
    let app = App::open("3.0");
    let mut user = User {
        cancel: true,
        ..User::default()
    };
    let (result, report) = drive(vec!["click Bold"], &mut user);
    assert_eq!(result, Err(Stop::Denied), "{report}");
    assert_eq!(user.asked.last().map(|(_, safe)| *safe), Some(true));
    assert_eq!(app.said().unwrap(), "untouched");
}

#[test]
#[ignore = "requires an isolated Xvfb display, a session bus, a window manager and python3-gi"]
fn the_clipboard_reaches_a_real_window_only_after_a_yes() {
    for (toolkit, keeps_clipboard) in [("3.0", true), ("3.0", false), ("4.0", true), ("4.0", false)]
    {
        let app = App::open(toolkit);
        let mut user = User {
            keeps_clipboard,
            ..User::default()
        };
        let steps = vec!["click Draft", "press ctrl+v", "done"];
        let (result, report) = drive(steps, &mut user);
        assert_eq!(result.is_err(), keeps_clipboard, "GTK {toolkit}: {report}");
        // The click counted down. The paste, in the same field of the same app, did not.
        let counted: Vec<bool> = user.asked.iter().map(|(_, safe)| *safe).collect();
        assert_eq!(counted, [false, true, false], "GTK {toolkit}: {report}");
        let [place] = &user.pasted_into[..] else {
            panic!("{:?}", user.pasted_into)
        };
        assert!(place.starts_with("the window \"Probe\" of "), "{place}");
        let said = app.said().unwrap();
        assert_eq!(
            said.contains("copied earlier"),
            !keeps_clipboard,
            "GTK {toolkit}: {said}"
        );
    }
}

#[test]
#[ignore = "requires an isolated Xvfb display, a session bus, a window manager and python3-gi"]
fn text_the_keyboard_cannot_type_is_refused_whole() {
    let app = App::open("3.0");
    let mut user = User::default();
    let steps = vec!["click Draft", "type \"café\""];
    let (result, report) = drive(steps, &mut user);
    assert!(matches!(result, Err(Stop::Refused(_))), "{report}");
    assert!(report.contains('é'), "{report}");
    assert_eq!(app.said().unwrap(), "untouched");
}

#[test]
#[ignore = "requires an isolated Xvfb display, a session bus, a window manager and python3-gi"]
fn a_greyed_out_button_and_a_password_field_are_refused_before_anyone_is_asked() {
    for toolkit in ["3.0", "4.0"] {
        let app = App::open(toolkit);
        for step in ["click Archive", LAST] {
            let mut user = User::default();
            let (result, report) = drive(vec![step], &mut user);
            assert!(
                matches!(result, Err(Stop::Invalid | Stop::Refused(_))),
                "GTK {toolkit}, {step}: {report}"
            );
            // Only the opening was asked about.
            assert_eq!(user.asked.len(), 1, "GTK {toolkit}, {step}: {report}");
        }
        assert_eq!(app.said().unwrap(), "untouched");
    }
}
