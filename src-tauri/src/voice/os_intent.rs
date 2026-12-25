//! Requests to operate an application: "open <app> to <task>", "launch <app>", "switch to <app>".
//!
//! `local` is a rule, not a guess: the whole utterance has to have that shape, the name has to be
//! an application this computer has, and a saved chat, project or bot with that exact name wins.
//! Anything else is `None`, so dictation and the saved-chat grammar go on as before. No application
//! is named in this file. Which ones exist is the launcher's and the switcher's to say.

use crate::os::{launcher, switcher};
use crate::voice::intent::{
    address, bare, collapse, name_key, strip_phrase, strip_word, tidy, MemoryIndex, Scope,
    SearchQuery, EVERY_HIT,
};
use std::sync::{Arc, OnceLock};

/// `drive_start` refuses anything longer. Speech that long is dictation, and must not be lost to it.
const MAX_REQUEST_CHARS: usize = 500;

const JOINERS: &[&str] = &["to", "and", "then"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OsIntent {
    Launch { app: String },
    Drive { app: String, task: String },
    Switch { app: String },
}

/// Resolves a spoken/typed app name against installed apps and open windows.
pub trait AppResolver {
    /// True when `name` is an installed app (including packaged/Store apps) or an open window.
    fn resolves(&self, name: &str) -> bool;
}

/// Exact-match lookup of saved chats, projects and bots.
pub trait SavedLookup {
    fn exact_saved(&self, name: &str) -> bool;
}

/// The request without Orbiter's name in front, which is how Drive reads it.
pub fn request(text: &str) -> &str {
    address(text).map_or(text, |address| address.command).trim()
}

struct Opening<'a> {
    switch: bool,
    article: bool,
    rest: &'a str,
}

/// The verb and what follows it. Cheap, so ordinary speech never reads the catalog or the index.
fn opening(said: &str) -> Option<Opening<'_>> {
    let said = strip_word(said, "please").unwrap_or(said);
    let (switch, rest) = ["open", "launch", "start"]
        .iter()
        .find_map(|verb| Some((false, strip_word(said, verb)?)))
        .or_else(|| {
            ["switch to", "focus"]
                .iter()
                .find_map(|verb| Some((true, strip_phrase(said, verb)?)))
        })?;
    let named = strip_word(rest, "the");
    let rest = tidy(named.unwrap_or(rest));
    let rest = match rest.rsplit_once(' ') {
        Some((before, last)) if bare(last) == "please" => tidy(before),
        _ => rest,
    };
    (!rest.is_empty()).then_some(Opening {
        switch,
        article: named.is_some(),
        rest,
    })
}

/// Whether `local` could say yes at all, so ordinary dictation does not even open the index.
pub fn starts_like_one(text: &str) -> bool {
    opening(&collapse(request(text))).is_some()
}

/// The application, and the task after "to", "and" or "then". The longest name that resolves wins,
/// so an application with "and" in its name is not cut at it.
fn split<'a>(rest: &'a str, apps: &dyn AppResolver) -> Option<(&'a str, &'a str)> {
    if apps.resolves(rest) {
        return Some((rest, ""));
    }
    let spaces: Vec<usize> = rest.match_indices(' ').map(|(at, _)| at).collect();
    spaces.iter().rev().find_map(|&at| {
        let after = &rest[at + 1..];
        let (joiner, task) = after.split_once(' ')?;
        if !JOINERS.contains(&bare(joiner).as_str()) {
            return None;
        }
        let task = strip_word(task, "then").unwrap_or(task).trim();
        let app = tidy(&rest[..at]);
        let fits = !task.is_empty()
            && !app.is_empty()
            && app.chars().count() <= launcher::MAX_QUERY_LEN
            && apps.resolves(app);
        fits.then_some((app, task))
    })
}

/// Fast local rule, no model call. Returns None when the text is not an OS request.
pub fn local(text: &str, apps: &dyn AppResolver, saved: &dyn SavedLookup) -> Option<OsIntent> {
    if text.chars().count() > MAX_REQUEST_CHARS {
        return None;
    }
    let said = collapse(request(text));
    let Opening { switch, rest, .. } = opening(&said)?;
    let (app, task) = split(rest, apps)?;
    if saved.exact_saved(rest) || saved.exact_saved(app) {
        return None;
    }
    let app = app.to_string();
    Some(if switch {
        OsIntent::Switch { app }
    } else if task.is_empty() {
        OsIntent::Launch { app }
    } else {
        OsIntent::Drive {
            app,
            task: task.into(),
        }
    })
}

/// "type a shopping list in <app>": whether the last words name an application after "in". Not
/// enough to act on, because "in" also ends ordinary sentences, but enough to ask a chosen model.
pub fn ends_in_an_app(text: &str, apps: &dyn AppResolver) -> bool {
    let said = collapse(request(text));
    let said = tidy(&said);
    said.match_indices(' ').any(|(at, _)| {
        ["in", "into", "on", "with", "using"].iter().any(|word| {
            strip_word(&said[at + 1..], word)
                .map(|rest| strip_word(rest, "the").unwrap_or(rest))
                .is_some_and(|rest| !rest.is_empty() && apps.resolves(rest))
        })
    })
}

/// This computer's applications and open windows, read once, and only if something asks.
#[derive(Default)]
pub struct NativeApps {
    /// Part of a name is not enough.
    whole_name: bool,
    names: OnceLock<Vec<String>>,
}

impl NativeApps {
    /// For speech that is typed into a field unless it is a request. "Start the connection and
    /// test it" must be typed, though "Remote Desktop Connection" is installed: after "the", only a
    /// whole name counts.
    pub fn while_dictating(text: &str) -> Self {
        Self {
            whole_name: opening(&collapse(request(text))).is_some_and(|said| said.article),
            ..Self::default()
        }
    }
}

impl AppResolver for NativeApps {
    fn resolves(&self, name: &str) -> bool {
        let names = self.names.get_or_init(native_names);
        names
            .iter()
            .any(|app| is_name_of(name, app, self.whole_name))
    }
}

/// A list that cannot be read is said on stderr and counts as empty, so the words keep the meaning
/// they had without this rule.
fn native_names() -> Vec<String> {
    let mut names = Vec::new();
    match launcher::native().map(|launcher| launcher.list()) {
        Some(Ok(apps)) => names.extend(apps.into_iter().flat_map(|app| {
            let mut all = app.aliases;
            all.push(app.name);
            all
        })),
        Some(Err(error)) => eprintln!("Voice could not list the installed apps: {error}"),
        None => {}
    }
    match switcher::native().map(|switcher| switcher.list()) {
        Some(Ok(windows)) => {
            let own = std::process::id();
            names.extend(
                windows
                    .into_iter()
                    .filter(|window| window.pid != own)
                    .map(|window| window.app_name),
            );
        }
        // Wayland lists no windows, and says so every time.
        Some(Err(switcher::SwitchError::Unsupported(_))) | None => {}
        Some(Err(error)) => eprintln!("Voice could not list the open windows: {error}"),
    }
    names
}

/// Stricter than the launcher, which matches any prefix because by then an app was asked for. Here
/// the name has to be whole words of the app's name, side by side: a maker's name in front may be
/// left out, and "report" is not "Reporting Tool".
fn is_name_of(said: &str, app: &str, whole_name: bool) -> bool {
    // `normalize_name` keeps ASCII only, so other scripts are compared as they are written.
    if said.chars().any(|c| !c.is_ascii() && c.is_alphanumeric()) {
        return said.trim().to_lowercase() == app.trim().to_lowercase();
    }
    let (said, app) = (
        launcher::normalize_name(said),
        launcher::normalize_name(app),
    );
    let app: Vec<&str> = app.split(' ').collect();
    let matches = |said: &[&str]| {
        !said.is_empty()
            && if whole_name {
                app == said
            } else {
                app.windows(said.len()).any(|run| run == said)
            }
    };
    let said: Vec<&str> = said.split_whitespace().collect();
    matches(&said) || matches!(said.as_slice(), [name @ .., "app" | "application"] if matches(name))
}

/// The saved index, asked for exact names only.
pub struct Saved(pub Option<Arc<dyn MemoryIndex>>);

impl SavedLookup for Saved {
    fn exact_saved(&self, name: &str) -> bool {
        let Some(index) = &self.0 else {
            return false;
        };
        let key = name_key(name);
        let found = index.search(&SearchQuery {
            text: name.to_string(),
            provider: None,
            scope: Scope::All,
            limit: EVERY_HIT,
        });
        match found {
            Ok(hits) => hits.iter().any(|hit| name_key(&hit.title) == key),
            // It cannot be ruled out, and the saved-chat path is the one that reports the error.
            Err(error) => {
                eprintln!("Voice could not check the saved names: {error}");
                true
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod fake {
    use super::*;

    /// Installed applications, or saved titles, by whole name.
    pub struct Names(pub &'static [&'static str]);

    impl Names {
        fn has(&self, name: &str) -> bool {
            self.0.iter().any(|known| known.eq_ignore_ascii_case(name))
        }
    }

    impl AppResolver for Names {
        fn resolves(&self, name: &str) -> bool {
            self.has(name)
        }
    }

    impl SavedLookup for Names {
        fn exact_saved(&self, name: &str) -> bool {
            self.has(name)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake::Names;
    use super::*;
    use crate::os::launcher::AppLauncher;
    use crate::voice::intent::fake::{item, FakeIndex};

    const APPS: Names = Names(&[
        "Notepad",
        "Blender",
        "Slack",
        "Paint",
        "Visual Studio Code",
        "Snip and Sketch",
    ]);
    const NONE: Names = Names(&[]);

    fn launch(app: &str) -> Option<OsIntent> {
        Some(OsIntent::Launch { app: app.into() })
    }
    fn switch(app: &str) -> Option<OsIntent> {
        Some(OsIntent::Switch { app: app.into() })
    }
    fn drive(app: &str, task: &str) -> Option<OsIntent> {
        Some(OsIntent::Drive {
            app: app.into(),
            task: task.into(),
        })
    }

    #[test]
    fn any_installed_app_can_be_opened_driven_or_switched_to() {
        for (said, intent) in [
            ("open Notepad", launch("Notepad")),
            ("Launch Blender.", launch("Blender")),
            ("start the Paint", launch("Paint")),
            ("Orbiter, please open Slack!", launch("Slack")),
            ("open Blender, please", launch("Blender")),
            (
                "open Notepad to write a shopping list",
                drive("Notepad", "write a shopping list"),
            ),
            (
                "Launch Blender and add a cube.",
                drive("Blender", "add a cube"),
            ),
            (
                "hey Orbiter, start visual studio code then open the terminal",
                drive("visual studio code", "open the terminal"),
            ),
            (
                "open Paint, and then draw a circle",
                drive("Paint", "draw a circle"),
            ),
            ("switch to Slack", switch("Slack")),
            ("focus the Blender?", switch("Blender")),
            ("switch to Slack and read the last message", switch("Slack")),
        ] {
            assert_eq!(local(said, &APPS, &NONE), intent, "{said}");
        }
    }

    #[test]
    fn a_joiner_inside_a_name_or_a_task_is_not_a_split() {
        assert_eq!(
            local("open Snip and Sketch", &APPS, &NONE),
            launch("Snip and Sketch")
        );
        assert_eq!(
            local("open Snip and Sketch and crop it", &APPS, &NONE),
            drive("Snip and Sketch", "crop it")
        );
        assert_eq!(
            local("open Paint to draw a cat and a dog", &APPS, &NONE),
            drive("Paint", "draw a cat and a dog")
        );
    }

    #[test]
    fn an_exact_saved_item_wins_and_only_an_exact_one() {
        let saved = Names(&["Slack", "Paint and sip evening"]);
        assert_eq!(local("open Slack", &APPS, &saved), None);
        assert_eq!(local("open Slack to read the news", &APPS, &saved), None);
        assert_eq!(local("open Paint and sip evening", &APPS, &saved), None);
        assert_eq!(local("open Paint", &APPS, &saved), launch("Paint"));

        let index = FakeIndex::new(vec![
            item("chat", "c", "Slack.", "claude", "https://claude.ai/chat/c"),
            item("bot", "b", "Blender tips", "chatgpt", ""),
        ]);
        let saved = Saved(Some(index));
        assert_eq!(local("open Slack", &APPS, &saved), None);
        assert_eq!(local("open Blender", &APPS, &saved), launch("Blender"));
        assert_eq!(
            local("open Slack", &APPS, &Saved(None)),
            launch("Slack"),
            "no index means nothing is saved"
        );
    }

    #[test]
    fn an_index_that_cannot_be_read_does_not_hand_the_words_to_drive() {
        struct Broken;
        impl MemoryIndex for Broken {
            fn search(&self, _: &SearchQuery) -> Result<Vec<crate::voice::intent::Hit>, String> {
                Err("disk I/O error".into())
            }
            fn lookup_url(&self, _: &str) -> Result<Vec<crate::voice::intent::Hit>, String> {
                Err("disk I/O error".into())
            }
        }
        let saved = Saved(Some(Arc::new(Broken)));
        assert_eq!(local("open Slack", &APPS, &saved), None);
    }

    #[test]
    fn an_app_nobody_has_and_ordinary_dictation_are_left_alone() {
        for said in [
            "",
            "Orbiter",
            "open",
            "open the",
            "open Photoshop to crop this",
            "launch the campaign and tell the team",
            "open my GTM chat",
            "open Slack in Chrome",
            "open Notepad and",
            "focus on the details and ship it",
            "start with the easy ones, then move on",
            "I will open Notepad to write this down",
            "opening Notepad to write this down",
            "please send the notes to Slack",
            "Paint the fence and then open the gate",
            "type hello in Notepad",
        ] {
            assert_eq!(local(said, &APPS, &NONE), None, "{said}");
        }
        let long = format!("open Notepad and {}", "write more ".repeat(60));
        assert_eq!(local(&long, &APPS, &NONE), None, "Drive would refuse it");
    }

    #[test]
    fn speech_without_the_verb_reads_no_catalog_and_no_index() {
        struct Untouched;
        impl AppResolver for Untouched {
            fn resolves(&self, name: &str) -> bool {
                panic!("looked for {name}")
            }
        }
        impl SavedLookup for Untouched {
            fn exact_saved(&self, name: &str) -> bool {
                panic!("looked for {name}")
            }
        }
        for said in ["The quarterly report is late.", "find Notepad", ""] {
            assert_eq!(local(said, &Untouched, &Untouched), None);
            assert!(!starts_like_one(said), "{said}");
        }
        assert!(starts_like_one("Orbiter, please open Blender"));
    }

    #[test]
    fn a_name_is_whole_words_of_the_apps_name() {
        for (said, app) in [
            ("edge", "Microsoft Edge"),
            ("Photoshop", "Adobe Photoshop 2026"),
            ("visual studio", "Visual Studio Code"),
            ("slack app", "Slack"),
            ("Notepad plus plus", "Notepad++"),
            ("Блокнот", "блокнот"),
        ] {
            assert!(is_name_of(said, app, false), "{said} / {app}");
        }
        for (said, app) in [
            ("report", "Reporting Tool"),
            ("code review", "Code"),
            ("right now", "R"),
            ("Notepad", "Notepad++"),
            ("app", "Slack"),
            ("日本 code", "Code"),
            ("", "Slack"),
            ("...", "Slack"),
        ] {
            assert!(!is_name_of(said, app, false), "{said} / {app}");
        }
    }

    #[test]
    fn dictation_with_an_article_needs_the_whole_name() {
        let app = "Remote Desktop Connection";
        let strict = |said: &str| NativeApps::while_dictating(said).whole_name;
        assert!(strict("start the connection and test it"));
        assert!(!strict("start Edge and test it"));
        assert!(!is_name_of("connection", app, true));
        assert!(is_name_of("remote desktop connection", app, true));
        assert!(is_name_of("Slack app", "Slack", true));
    }

    #[test]
    fn a_task_can_end_in_an_app() {
        for said in [
            "type a shopping list in Notepad",
            "Orbiter, paste this into the Slack.",
            "copy the total using visual studio code",
        ] {
            assert!(ends_in_an_app(said, &APPS), "{said}");
        }
        for said in ["click OK", "type hello in the box", "Notepad", "type in"] {
            assert!(!ends_in_an_app(said, &APPS), "{said}");
        }
    }

    #[test]
    fn no_application_is_named_outside_the_tests() {
        let source = include_str!("os_intent.rs").replace("\r\n", "\n");
        let production = source.split("#[cfg(test)]").next().unwrap().to_lowercase();
        for name in crate::os::launcher::FakeAppLauncher::with_defaults()
            .list()
            .unwrap()
        {
            let quoted = format!("\"{}\"", name.name.to_lowercase());
            assert!(!production.contains(&quoted), "{quoted}");
        }
    }
}
