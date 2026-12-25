//! The one place Drive asks "may I, and how risky is it?". The loop, the stage and the tree reader
//! go through [`Safety`] and hold no list of their own, so the full N19 classifier (#338) replaces
//! [`PreviewSafety`] without touching them. Names no platform.
use super::{Effect, Stop};
use crate::os::a11y_tree::{UiNode, UiTree};
use crate::os::capture::{AppIdentity, Exclusions};
use freefall_lines::Command;

/// One step, as the native hit-test found it, not as the planner described it.
pub struct Step<'a> {
    pub command: &'a Command,
    /// Live identity of the control under the pointer, or of the focused one.
    pub element: &'a str,
    /// The same control in the last tree read. `None` when the tree does not hold it.
    pub node: Option<&'a UiNode>,
    /// The pinned window's executable and display name.
    pub app: &'a str,
    /// That window as it was last read. `None` before the first look.
    pub tree: Option<&'a UiTree>,
}

pub trait Safety: Send + Sync {
    /// Applications Drive never lists, opens, reads or acts in. Unloaded refuses everything.
    fn exclusions(&self) -> &Exclusions;
    /// Lower-case names of controls Drive never clicks, types into, or shows the model.
    fn sensitive(&self) -> &[&'static str];
    /// `Unknown` whenever the answer is not certain. `Err` refuses the step outright.
    fn classify(&self, step: &Step<'_>) -> Result<Effect, Stop>;
}

/// Every name the app is known by must pass; one excluded name is enough to refuse.
pub fn permitted(safety: &dyn Safety, names: &[&str], pid: u32) -> Result<(), Stop> {
    let owners: Vec<_> = names
        .iter()
        .map(|name| AppIdentity {
            app_id: (*name).into(),
            pid,
        })
        .collect();
    safety.exclusions().check(&owners).map_err(|error| {
        use crate::os::CaptureError;
        Stop::Refused(match error {
            CaptureError::Excluded(app) => format!("{app} is excluded from Drive."),
            CaptureError::ExclusionUnknown(why) => why,
            other => format!("The exclusion list could not be checked: {other:?}"),
        })
    })
}

/// Lower case, words only, padded so `" pay "` never matches "display".
pub(super) fn words(text: &str) -> String {
    let split: String = text
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    format!(
        " {} ",
        split.split_whitespace().collect::<Vec<_>>().join(" ")
    )
}

pub(super) fn names_one(text: &str, list: &[&str]) -> Option<String> {
    let text = words(text);
    list.iter()
        .find(|name| text.contains(&words(name)))
        .map(|name| (*name).to_string())
}

/// Password managers and the system's own credential and elevation prompts.
pub const EXCLUDED: &[&str] = &[
    "1password",
    "bitwarden",
    "dashlane",
    "enpass",
    "keepass",
    "keepassxc",
    "keeper",
    "keeperpasswordmanager",
    "lastpass",
    "nordpass",
    "proton pass",
    "protonpass",
    "roboform",
    "consent",
    "credentialuibroker",
    "credential manager",
    "logonui",
    "keychain access",
    "passwords",
    "securityagent",
    "seahorse",
    "passwords and keys",
];

const SENSITIVE: &[&str] = &[
    "password",
    "passcode",
    "passphrase",
    "one time code",
    "verification code",
    "security code",
    "cvv",
    "cvc",
    "card number",
    "account number",
    "routing number",
    "social security",
    "private key",
    "secret key",
    "recovery phrase",
    "seed phrase",
];

/// Ordered: a button that matches two is the first.
const NAMED: &[(Effect, &[&str])] = &[
    (
        Effect::Pay,
        &[
            "pay",
            "buy",
            "purchase",
            "checkout",
            "check out",
            "order",
            "subscribe",
            "donate",
            "transfer",
        ],
    ),
    (
        Effect::Delete,
        &[
            "delete",
            "remove",
            "discard",
            "erase",
            "trash",
            "uninstall",
            "clear",
            "reset",
            "format",
            "don t save",
        ],
    ),
    (
        Effect::SignIn,
        &[
            "sign in",
            "signin",
            "sign up",
            "sign out",
            "log in",
            "login",
            "log out",
            "logout",
            "authorize",
            "continue with",
        ],
    ),
    (
        Effect::Send,
        &[
            "send", "post", "publish", "reply", "share", "submit", "tweet", "comment", "forward",
            "call",
        ],
    ),
    (Effect::Install, &["install", "update", "upgrade", "run"]),
    (
        Effect::Close,
        &["close", "quit", "exit", "end task", "shut down", "restart"],
    ),
];

/// Names that say yes to something the button does not name.
const CONSENTING: &[&str] = &[
    "ok", "yes", "confirm", "continue", "next", "done", "apply", "accept", "agree", "allow",
    "finish", "proceed",
];

/// The AI chats Orbiter opens. Drive types into them and never sends (principle 5).
const PROVIDERS: &[&str] = &["claude", "chatgpt", "openai", "grok", "gemini", "copilot"];

const BROWSERS: &[&str] = &[
    "chrome",
    "chromium",
    "msedge",
    "edge",
    "firefox",
    "brave",
    "opera",
    "vivaldi",
    "arc",
    "safari",
    "duckduckgo",
    "librewolf",
    "waterfox",
    "zen",
    "tor browser",
    "browser",
    "iexplore",
];

const ADDRESS_BARS: &[&str] = &["address and search bar", "enter address"];

/// Sends again, or starts an answer, without the word "send".
const RESENDING: &[&str] = &["regenerate", "retry", "try again", "resend", "ask", "go"];

const TEXT_FIELDS: &[&str] = &["edit", "text box", "textbox", "search box", "entry"];

/// How close a step is to a provider's composer. Every name here comes from the screen, so an
/// unread page counts as a chat; a page is only ever cleared by its address.
enum Chat {
    No,
    /// Another page or app with a composer named for a provider, such as a browser's side panel.
    Beside,
    Here,
    Unread,
}

fn chat(step: &Step<'_>) -> Chat {
    let named = |text: &str| names_one(text, PROVIDERS).is_some();
    if named(step.app) {
        return Chat::Here;
    }
    let mut nodes = Vec::new();
    let mut stack: Vec<&UiNode> = step.tree.map(|tree| &tree.root).into_iter().collect();
    while let Some(node) = stack.pop() {
        stack.extend(&node.children);
        nodes.push(node);
    }
    let bars: Vec<&&UiNode> = nodes
        .iter()
        .filter(|node| names_one(&node.name, ADDRESS_BARS).is_some())
        .collect();
    if !bars.is_empty() || names_one(step.app, BROWSERS).is_some() {
        let pages: Vec<_> = bars
            .iter()
            .filter_map(|bar| page(bar.value.as_deref()?))
            .collect();
        if pages.contains(&true) {
            return Chat::Here;
        }
        if pages.is_empty() {
            return Chat::Unread;
        }
    }
    let composer = |node: &&&UiNode| names_one(&node.role, TEXT_FIELDS).is_some();
    if named(step.element) || nodes.iter().filter(composer).any(|node| named(&node.name)) {
        return Chat::Beside;
    }
    Chat::No
}

/// Whether an address bar shows a provider. `None` when it shows no address. Whole host labels and
/// path parts only: `x.com/i/grok` is a chat and `example.com/claude-notes` is not.
fn page(address: &str) -> Option<bool> {
    let address = address.trim().to_lowercase();
    let address = address
        .split_once("://")
        .map_or(&*address, |(_, rest)| rest);
    let place = address.split(['?', '#']).next().unwrap_or_default();
    if place.is_empty() || place.contains(char::is_whitespace) {
        return None;
    }
    let host = place.split(['/', ':']).next().unwrap_or_default();
    if !host.contains('.') {
        return None;
    }
    Some(
        host == "m365.cloud.microsoft"
            || place
                .split(['/', '.', ':'])
                .any(|part| PROVIDERS.contains(&part)),
    )
}

/// "Type only" in a provider's chat. A suggestion chip or an unnamed icon sends as surely as Send
/// does, so in the chat itself a click is for reaching a text field or starting a blank one.
fn never_sends(step: &Step<'_>, named: &str) -> Result<(), Stop> {
    let (here, why) = match chat(step) {
        Chat::No => return Ok(()),
        Chat::Beside => (false, "This is next to an AI chat"),
        Chat::Here => (true, "This is an AI chat"),
        Chat::Unread => (
            true,
            "Orbiter could not read which page this is, so it treats it as an AI chat",
        ),
    };
    let name = step.node.map_or("", |node| node.name.trim());
    let field = step
        .node
        .is_some_and(|node| names_one(&node.role, TEXT_FIELDS).is_some());
    let sends = match step.command.verb.as_str() {
        "press" => matches!(keys(step.command), Effect::Send | Effect::Unknown),
        "click" | "double" if field => false,
        "click" | "double" | "drag" if here => words(name) != " new chat ",
        "click" | "double" | "drag" => {
            name.is_empty()
                || names_one(named, RESENDING).is_some()
                || NAMED
                    .iter()
                    .any(|(e, list)| *e == Effect::Send && names_one(named, list).is_some())
        }
        _ => false,
    };
    if sends {
        return Err(Stop::Refused(format!(
            "{why}. Drive only types there; send it yourself."
        )));
    }
    Ok(())
}

/// The preview's stand-in for the production classifier: word lists over control names. Apart from
/// what it refuses outright it only ever raises the risk of a step. In an app the user named,
/// `Other` is also what lets a step count down instead of asking, so a risky name missing from
/// these lists, or in another language, runs unless the user presses Cancel.
pub struct PreviewSafety(Exclusions);

impl Default for PreviewSafety {
    fn default() -> Self {
        let exclusions = Exclusions::default();
        exclusions.set(EXCLUDED);
        Self(exclusions)
    }
}

impl Safety for PreviewSafety {
    fn exclusions(&self) -> &Exclusions {
        &self.0
    }

    fn sensitive(&self) -> &[&'static str] {
        SENSITIVE
    }

    fn classify(&self, step: &Step<'_>) -> Result<Effect, Stop> {
        let label = step
            .node
            .map_or(String::new(), |n| format!("{} {}", n.role, n.name));
        let named = format!("{} {label}", step.element);
        if step.node.is_some_and(|n| n.password) {
            return Err(Stop::Refused("Drive never uses a password field.".into()));
        }
        if let Some(name) = names_one(&named, self.sensitive()) {
            return Err(Stop::Refused(format!(
                "Drive never uses a control named for a {name}."
            )));
        }
        never_sends(step, &named)?;
        if step.command.verb == "press" {
            return Ok(keys(step.command));
        }
        if let Some((effect, _)) = NAMED
            .iter()
            .find(|(_, list)| names_one(&named, list).is_some())
        {
            return Ok(effect.clone());
        }
        if step.node.is_none_or(|n| n.name.trim().is_empty())
            || names_one(&named, CONSENTING).is_some()
        {
            return Ok(Effect::Unknown);
        }
        Ok(Effect::Other)
    }
}

fn keys(command: &Command) -> Effect {
    let keys: Vec<&str> = command
        .args
        .get("keys")
        .and_then(serde_json::Value::as_array)
        .map(|keys| keys.iter().filter_map(serde_json::Value::as_str).collect())
        .unwrap_or_default();
    let has = |key| keys.contains(&key);
    if has("delete") || has("forwarddelete") {
        Effect::Delete
    } else if has("return") && has("control") {
        Effect::Send
    } else if has("control") && (has("w") || has("q")) || has("option") && has("f4") {
        Effect::Close
    } else if !keys.is_empty()
        && keys.iter().all(|key| {
            key.chars().count() == 1
                || matches!(
                    *key,
                    "control"
                        | "shift"
                        | "tab"
                        | "escape"
                        | "home"
                        | "end"
                        | "pageup"
                        | "pagedown"
                        | "left"
                        | "right"
                        | "up"
                        | "down"
                )
        })
    {
        Effect::Other
    } else {
        // Enter and Space press whatever has focus.
        Effect::Unknown
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use freefall_lines::{parse_line, Parsed};

    pub(crate) fn command(line: &str) -> Command {
        match parse_line(line, None, None, 0, None, true) {
            Some(Parsed::Command(command)) => command,
            other => panic!("{line}: {other:?}"),
        }
    }

    fn node(role: &str, name: &str) -> UiNode {
        UiNode {
            role: role.into(),
            name: name.into(),
            value: None,
            bounds: None,
            password: false,
            children: vec![],
        }
    }

    fn click(name: &str) -> Result<Effect, Stop> {
        let node = node("Button", name);
        PreviewSafety::default().classify(&Step {
            command: &command("click 1 2"),
            element: name,
            node: Some(&node),
            app: "notepad.exe Notepad",
            tree: None,
        })
    }

    #[test]
    fn risky_names_are_recognised_as_whole_words() {
        for (name, effect) in [
            ("Send", Effect::Send),
            ("Delete forever", Effect::Delete),
            ("Don't Save", Effect::Delete),
            ("Place order", Effect::Pay),
            ("Install now", Effect::Install),
            ("Sign in with SSO", Effect::SignIn),
            ("Close tab", Effect::Close),
            ("OK", Effect::Unknown),
            ("", Effect::Unknown),
            ("Display settings", Effect::Other),
            ("Save as", Effect::Other),
        ] {
            assert_eq!(click(name), Ok(effect), "{name}");
        }
    }

    #[test]
    fn a_control_the_tree_does_not_hold_is_unknown() {
        for line in ["click 1 2", "move 1 2", "scroll 1 2 0 120"] {
            assert_eq!(
                PreviewSafety::default().classify(&Step {
                    command: &command(line),
                    element: "canvas",
                    node: None,
                    app: "notepad.exe Notepad",
                    tree: None,
                }),
                Ok(Effect::Unknown),
                "{line}"
            );
        }
    }

    #[test]
    fn sensitive_controls_are_refused_by_live_name_tree_name_and_flag() {
        assert!(matches!(click("Card number"), Err(Stop::Refused(_))));
        let mut plain = node("Edit", "PIN");
        plain.password = true;
        for (element, node) in [("PIN", &plain), ("Password", &node("Edit", "field"))] {
            let result = PreviewSafety::default().classify(&Step {
                command: &command("type \"hello\""),
                element,
                node: Some(node),
                app: "notepad.exe Notepad",
                tree: None,
            });
            assert!(matches!(result, Err(Stop::Refused(_))), "{element}");
        }
    }

    #[test]
    fn key_presses_that_activate_or_destroy_are_never_routine() {
        for (line, effect) in [
            ("press ctrl+s", Effect::Other),
            ("press tab", Effect::Other),
            ("press enter", Effect::Unknown),
            ("press space", Effect::Unknown),
            ("press win+r", Effect::Unknown),
            ("press ctrl+enter", Effect::Send),
            ("press backspace", Effect::Delete),
            ("press delete", Effect::Delete),
            ("press ctrl+w", Effect::Close),
            ("press alt+f4", Effect::Close),
        ] {
            assert_eq!(keys(&command(line)), effect, "{line}");
        }
    }

    fn field(name: &str, value: &str) -> UiNode {
        UiNode {
            value: Some(value.into()),
            ..node("edit", name)
        }
    }

    fn tree(children: Vec<UiNode>) -> UiTree {
        UiTree {
            app_id: "app".into(),
            pid: 1,
            truncated: false,
            root: UiNode {
                children,
                ..node("window", "")
            },
        }
    }

    fn judge(app: &str, tree: &UiTree, line: &str, node: Option<&UiNode>) -> Result<Effect, Stop> {
        PreviewSafety::default().classify(&Step {
            command: &command(line),
            element: node.map_or("", |n| &n.name),
            node,
            app,
            tree: Some(tree),
        })
    }

    #[test]
    fn a_provider_chat_is_typed_into_and_never_sent() {
        let composer = field("Message", "");
        let chrome = "chrome.exe Google Chrome";
        let at = |url: &str| tree(vec![field("Address and search bar", url), composer.clone()]);
        for (app, tree) in [
            ("claude.exe Claude", tree(vec![composer.clone()])),
            ("ChatGPT.exe ChatGPT", tree(vec![])),
            ("Copilot.exe Copilot", tree(vec![])),
            (chrome, at("claude.ai/new")),
            (chrome, at("https://chatgpt.com/?q=hello")),
            (chrome, at("gemini.google.com/app")),
            (chrome, at("x.com/i/grok")),
            ("msedge.exe msedge", at("m365.cloud.microsoft/chat")),
            // Nothing on screen says which page this is.
            (chrome, at("")),
            (chrome, at("@gemini write a poem")),
            (chrome, tree(vec![composer.clone()])),
        ] {
            for line in [
                "press enter",
                "press ctrl+enter",
                "press space",
                "press alt+s",
            ] {
                assert!(
                    matches!(judge(app, &tree, line, None), Err(Stop::Refused(_))),
                    "{app}: {line}"
                );
            }
            for name in ["Send message", "", "Write a poem", "Regenerate"] {
                let button = node("button", name);
                assert!(
                    matches!(
                        judge(app, &tree, "click 1 2", Some(&button)),
                        Err(Stop::Refused(_))
                    ),
                    "{app}: {name:?}"
                );
            }
            assert!(judge(app, &tree, "click 1 2", None).is_err());
            assert!(judge(app, &tree, "drag 1 2 3 4", Some(&composer)).is_err());
            for line in [
                "click 1 2",
                "type \"hello\"",
                "press ctrl+a",
                "scroll 1 2 0 120",
            ] {
                assert!(
                    judge(app, &tree, line, Some(&composer)).is_ok(),
                    "{app}: {line}"
                );
            }
            let blank = node("button", "New chat");
            assert!(judge(app, &tree, "click 1 2", Some(&blank)).is_ok());
        }
    }

    #[test]
    fn other_pages_and_apps_keep_their_approvals() {
        let page = tree(vec![field(
            "Address and search bar",
            "example.com/claude-notes?q=grok",
        )]);
        let send = node("button", "Send");
        for (app, tree) in [
            ("chrome.exe Google Chrome", &page),
            ("mail.exe Mail", &tree(vec![])),
        ] {
            assert_eq!(judge(app, tree, "press enter", None), Ok(Effect::Unknown));
            assert_eq!(judge(app, tree, "click 1 2", Some(&send)), Ok(Effect::Send));
        }
        // A side panel next to an ordinary page: the page still works, the panel is not sent.
        let beside = tree(vec![
            field("Address and search bar", "example.com"),
            field("Ask Gemini", "hello"),
        ]);
        let link = node("link", "Prices");
        let app = "chrome.exe Google Chrome";
        assert_eq!(
            judge(app, &beside, "click 1 2", Some(&link)),
            Ok(Effect::Other)
        );
        assert!(judge(app, &beside, "click 1 2", Some(&send)).is_err());
        assert!(judge(app, &beside, "press enter", None).is_err());
        let ask = field("Ask Gemini", "hello");
        assert!(judge(app, &beside, "click 1 2", Some(&ask)).is_ok());
    }

    #[test]
    fn exclusions_cover_every_name_and_fail_closed() {
        let safety = PreviewSafety::default();
        for name in [
            "1Password.exe",
            "KeePassXC",
            "Proton Pass",
            "consent.exe",
            "",
        ] {
            assert!(permitted(&safety, &[name], 1).is_err(), "{name}");
        }
        assert!(permitted(&safety, &["shortcut-7", "Bitwarden"], 1).is_err());
        assert!(permitted(&safety, &["notepad.exe", "Notepad"], 1).is_ok());
        let unloaded = PreviewSafety(Exclusions::default());
        assert!(permitted(&unloaded, &["notepad.exe"], 1).is_err());
    }
}
