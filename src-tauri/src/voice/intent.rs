//! The voice grammar (#217, #331, #358). One grammar, no model call, no index.
//!
//! `parse` is pure: text in, `Command` out. It reads no index, disk or network, so voice works
//! with nothing saved. `resolve` runs a command against `Host`, whose `memory` is `None` when
//! there is no index. The verb is the action: `find` lists, `open` launches a clear winner and
//! lists anything less, `ask` fills a composer and never sends, `new chat` starts one.
//!
//! `src/voice-routing.mjs` mirrors `parse` for the window. Both run
//! `tests/fixtures/voice-grammar.json`, so neither can change alone.
//!
//! No desktop-shell type and no platform: the index is a trait, and opening a link is the
//! caller's job. A URL is copied from a hit; nothing here builds one. Unaddressed speech that
//! matches nothing stays unresolved so #234 can route it, and only after the user opts in.

// Some of this is reached from tests first; the launcher (#333) joins `Host` later.
#![allow(dead_code)]

use serde::Serialize;
use serde_json::Value;
use std::sync::Arc;

/// How many hits a voice search shows. Matches the popup's open path.
pub const HIT_LIMIT: usize = 30;
/// A winner is only clear when every match was looked at, so `open` does not stop at `HIT_LIMIT`.
pub(super) const EVERY_HIT: usize = i64::MAX as usize;

pub const NO_SAVED_CHATS: &str = "No saved chats yet. Import some?";
pub const SCREEN_CONTROL_OFF: &str = "Screen control is off. Open Drive to use it.";
/// For speech no verb claims, such as "calculate 5x5 in calculator". Never silent: a tick with
/// nothing behind it reads as done.
pub const NOT_A_COMMAND: &str =
    "Orbiter did not catch a command. Say open and an app or a saved chat, or describe the task in Drive.";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    #[default]
    All,
    Chat,
    Project,
    Bot,
}

impl Scope {
    pub fn word(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Chat => "chat",
            Self::Project => "project",
            Self::Bot => "bot",
        }
    }

    fn spoken(word: &str) -> Option<Self> {
        match bare(word).as_str() {
            "chat" | "chats" => Some(Self::Chat),
            "project" | "projects" => Some(Self::Project),
            "bot" | "bots" => Some(Self::Bot),
            _ => None,
        }
    }
}

/// The saved index as voice sees it. Titles and links only: message text would need a separate
/// trait, so nobody can add it here by accident (principle 2).
pub trait MemoryIndex: Send + Sync {
    fn search(&self, query: &SearchQuery) -> Result<Vec<Hit>, String>;
    /// Exact saved-link lookup. `open` of a URL uses this, not substring search, so a note
    /// that mentions someone else's link cannot win.
    fn lookup_url(&self, url: &str) -> Result<Vec<Hit>, String>;
}

/// What a command may reach.
#[derive(Clone, Default)]
pub struct Host {
    /// `None`: there is no index. Voice still works, and a memory command says so.
    pub memory: Option<Arc<dyn MemoryIndex>>,
    /// Drive is open. Commands that act on the screen are refused without it.
    pub drive: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchQuery {
    pub text: String,
    pub provider: Option<String>,
    pub scope: Scope,
    pub limit: usize,
}

/// One L0 row. `url` is whatever the index stored; the grammar never fills it in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub provider: String,
    pub url: String,
}

impl Hit {
    /// Builds a hit from a public index item. A missing URL stays empty rather than guessed.
    pub fn from_public_item(item: &Value) -> Option<Self> {
        let field = |name: &str| {
            item.get(name)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string()
        };
        let id = field("id");
        if id.is_empty() {
            return None;
        }
        let tagged_bot = item["tags"]
            .as_array()
            .is_some_and(|tags| tags.iter().any(|tag| tag == "bot"));
        // A bot is stored as a project with a tag. A chat someone labelled bot stays a chat.
        let kind = match field("type") {
            kind if kind == "project" && tagged_bot => "bot".into(),
            kind => kind,
        };
        Some(Self {
            id,
            kind,
            title: field("title"),
            provider: field("provider"),
            url: field("url"),
        })
    }
}

/// What was said. The wire shape is the shared fixture's, so the window's mirror can be compared.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "intent", rename_all = "snake_case")]
pub enum Command {
    Find {
        query: String,
        provider: Option<String>,
        scope: Scope,
        /// The kind was said as "in projects", so a miss stays a miss. A bare "Apollo project" may
        /// be a title, so that one is also tried as words in any kind.
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        strict: bool,
    },
    Open {
        target: String,
        provider: Option<String>,
        scope: Scope,
        /// As in `Find`.
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        strict: bool,
        /// Said at the end, "in Firefox". Without it the item opens where it was indexed.
        #[serde(skip_serializing_if = "Option::is_none")]
        browser: Option<String>,
    },
    /// Who and what are split when it runs, because only the index knows the bots' names.
    Ask {
        request: String,
    },
    NewChat {
        provider: Option<String>,
        prompt: String,
    },
    Guide,
    /// Opens Drive, or hands a page to a browser. Both have their own confirmation.
    Drive,
    /// Acts on the screen. Runs only while Drive is open.
    Screen,
    Empty {
        verb: &'static str,
    },
    UnknownProvider {
        spoken: String,
    },
    Unresolved,
    /// A named routine in `routines.json`. The window runs each step through the same gates.
    Routine {
        name: String,
    },
}

/// What running a command produced. Every variant is local; none of them is a model reply.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// `prompt` is set when `ask` found more than one match, so choosing one keeps the text.
    /// `by_name`: some hits came from a bot's spoken alias, which is in no index, so searching
    /// for `query` again would miss them. Show `hits` themselves.
    /// `browser` is the one `open` named, so choosing a match keeps it too.
    Search {
        query: String,
        provider: Option<String>,
        scope: Scope,
        prompt: String,
        browser: Option<String>,
        by_name: bool,
        hits: Vec<Hit>,
    },
    /// `hit.url` is the index item's link, copied, never constructed from the utterance.
    /// `browser` is the one that was named. The caller knows which one indexed the item.
    Open {
        hit: Hit,
        browser: Option<String>,
    },
    /// Open `hit` and put `prompt` in its composer. Never sent (principle 5).
    Prime {
        hit: Hit,
        prompt: String,
    },
    /// Start a chat. `prompt` goes in the composer and is never sent.
    NewChat {
        provider: Option<String>,
        prompt: String,
    },
    /// Guide and Drive belong to the window.
    Handoff {
        utterance: String,
    },
    ScreenControlOff {
        message: String,
    },
    /// `query` and `prompt` are what `ask` was given. A prompt is only said once, so no answer
    /// drops it.
    NoSavedChats {
        query: String,
        prompt: String,
        message: String,
    },
    ZeroHits {
        query: String,
        provider: Option<String>,
        scope: Scope,
        prompt: String,
        message: String,
    },
    EmptyQuery {
        message: String,
    },
    UnknownProvider {
        spoken: String,
        message: String,
    },
    /// The saved item has no link. Opening is refused rather than inventing one.
    MissingUrl {
        hit: Hit,
        prompt: String,
        message: String,
    },
    Unresolved {
        utterance: String,
    },
    IndexError {
        message: String,
    },
}

/// Provider ids the index stores, and the spoken forms speech recognition is likely to emit.
/// "cloud" is left out: it is a common word in titles, and a wrong filter hides the right chat.
const PROVIDERS: &[(&str, &str)] = &[
    ("claude", "claude"),
    ("claud", "claude"),
    ("chatgpt", "chatgpt"),
    ("chat gpt", "chatgpt"),
    ("chat g p t", "chatgpt"),
    ("gpt", "chatgpt"),
    ("grok", "grok"),
    ("groq", "grok"),
    ("grokbot", "grok"),
    ("grok bot", "grok"),
    ("gemini", "gemini"),
    ("google gemini", "gemini"),
    ("copilot", "copilot"),
    ("co pilot", "copilot"),
    ("microsoft copilot", "copilot"),
    ("codex", "codex"),
    ("claude code", "claude-code"),
];
/// The longest alias above, in words.
const PROVIDER_WORDS: usize = 4;

/// Longest first, so "show me GTM" does not look for "me GTM".
const FIND_VERBS: &[&str] = &["look for", "look up", "show me", "show", "find", "search"];

const BROWSERS: &[&str] = &["chrome", "safari", "firefox", "edge", "browser"];

/// What a saved item can be opened in: as it is said, and as `browsers.rs` names it. "browser" on
/// its own names none.
const OPEN_IN: &[(&str, &str)] = &[
    ("chrome", "Chrome"),
    ("google chrome", "Chrome"),
    ("firefox", "Firefox"),
    ("fire fox", "Firefox"),
    ("mozilla firefox", "Firefox"),
    ("edge", "Edge"),
    ("microsoft edge", "Edge"),
    ("safari", "Safari"),
    ("brave", "Brave"),
    ("chromium", "Chromium"),
    ("opera", "Opera"),
    ("vivaldi", "Vivaldi"),
    ("arc", "Arc"),
    ("librewolf", "LibreWolf"),
    ("libre wolf", "LibreWolf"),
    ("waterfox", "Waterfox"),
    ("browser", ""),
];
/// "Google Chrome browser".
const BROWSER_WORDS: usize = 3;

const SCREEN_VERBS: &[&str] = &[
    "launch", "export", "send", "click", "delete", "pay", "type", "download", "upload", "scroll",
    "press", "paste", "copy", "save", "print",
];

/// Generic endings people drop when they say a bot's name.
const BOT_SUFFIXES: &[&str] = &["bot", "gpt", "assistant", "agent", "ai"];

/// Words that end the name and begin the prompt when no saved bot settles it.
const ASK_SPLITS: &[&str] = &[
    "to", "about", "what", "how", "why", "when", "where", "who", "which", "if", "whether", "can",
    "is", "are", "does", "do",
];

fn is_separator(c: char) -> bool {
    c.is_whitespace() || c.is_ascii_punctuation() || matches!(c, '—' | '–' | '…')
}

/// Speech recognition ends a phrase with one of these. Left on, it hides "in ChatGPT".
pub(super) fn tidy(text: &str) -> &str {
    text.trim_end_matches(|c: char| {
        c.is_whitespace() || matches!(c, '.' | '?' | '!' | ',' | ';' | ':' | '…')
    })
    .trim_start()
}

pub(super) fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Lowercase words with punctuation as a break: "Co-pilot." is "co pilot".
fn plain(text: &str) -> String {
    let spaced: String = text
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    collapse(&spaced.to_lowercase())
}

/// One word without the punctuation around it. "Claude's" and ".projects" keep theirs.
pub(super) fn bare(word: &str) -> String {
    tidy(word).to_lowercase()
}

/// A title or a spoken name, ignoring case, punctuation and a leading article.
pub(super) fn name_key(text: &str) -> String {
    let plain = plain(text);
    ["the ", "my ", "a "]
        .iter()
        .find_map(|article| plain.strip_prefix(article))
        .unwrap_or(&plain)
        .to_string()
}

fn canonical_provider(spoken: &str) -> Option<&'static str> {
    let key = plain(spoken);
    PROVIDERS
        .iter()
        .find(|(alias, _)| *alias == key)
        .map(|(_, id)| *id)
}

/// `word` at the start of `text`, on a word boundary, and what follows it. A period belonging
/// to the next word survives, so "open .inbox" and "open . inbox" keep their dot.
pub(super) fn strip_word<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    let head = text.get(..word.len())?;
    let rest = &text[word.len()..];
    let boundary = |c: char| is_separator(c) && !matches!(c, '\'' | '-' | '_' | '/');
    if !head.eq_ignore_ascii_case(word) || (!rest.is_empty() && !rest.starts_with(boundary)) {
        return None;
    }
    let mut rest = rest;
    let mut spaced = false;
    while let Some(c) = rest.chars().next().filter(|c| is_separator(*c)) {
        let after = &rest[c.len_utf8()..];
        if c == '.' && spaced && after.trim_start().starts_with(char::is_alphanumeric) {
            break;
        }
        spaced |= c.is_whitespace();
        rest = after;
    }
    Some(rest)
}

pub(super) fn strip_phrase<'a>(text: &'a str, phrase: &str) -> Option<&'a str> {
    phrase
        .split(' ')
        .try_fold(text, |rest, word| strip_word(rest, word))
}

/// Speech that starts with Orbiter's name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Address<'a> {
    pub command: &'a str,
    /// "Orbiter", or "hey" and any form. The other forms are what recognition makes of it, and
    /// they also start ordinary sentences: "orbital mechanics is hard".
    pub certain: bool,
}

/// Strips the optional prefix. Being addressed keeps a command in the workspace: `parse` makes
/// unmatched text a search. Only the host may ask the model the user chose about it, when nothing
/// saved matches, and only an app this computer has can come of that (`os_intent`).
pub fn address(text: &str) -> Option<Address<'_>> {
    let text = text.trim();
    let hey = strip_word(text, "hey");
    let named = hey.unwrap_or(text);
    ["orbiter", "orbital", "orbit", "or bit"]
        .iter()
        .find_map(|name| Some((*name, strip_phrase(named, name)?)))
        .map(|(name, command)| Address {
            command,
            certain: hey.is_some() || name == "orbiter",
        })
}

/// "dot inbox" and ". inbox" are how ".inbox" comes back from speech recognition.
fn join_dot(words: &mut Vec<String>) {
    if words.len() > 1 && (words[0].eq_ignore_ascii_case("dot") || words[0] == ".") {
        words.remove(0);
        words[0].insert(0, '.');
    }
}

/// The provider named by the last words after "in", which are then removed.
fn take_provider_suffix(words: &mut Vec<String>) -> Option<&'static str> {
    (1..=PROVIDER_WORDS).rev().find_map(|n| {
        let at = words.len().checked_sub(n + 1)?;
        if bare(&words[at]) != "in" {
            return None;
        }
        let id = canonical_provider(&words[at + 1..].join(" "))?;
        words.truncate(at);
        Some(id)
    })
}

/// The kind named by the last words after "in", which are then removed: "in chats", "in my saved
/// projects". A provider may sit in front of the kind, as in "in Claude chats". Without "in" a
/// plural is left alone, because "Side projects" is a title.
fn take_scope_suffix(words: &mut Vec<String>) -> Option<(Scope, Option<&'static str>)> {
    let kind = words.len().checked_sub(1)?;
    let scope = Scope::spoken(&words[kind])?;
    (0..=PROVIDER_WORDS).rev().find_map(|n| {
        let mut at = kind.checked_sub(n)?;
        let provider = match n {
            0 => None,
            _ => Some(canonical_provider(&words[at..kind].join(" "))?),
        };
        while at > 0 && ["my", "the", "saved"].contains(&bare(&words[at - 1]).as_str()) {
            at -= 1;
        }
        if at == 0 || bare(&words[at - 1]) != "in" {
            return None;
        }
        words.truncate(at - 1);
        Some((scope, provider))
    })
}

/// The provider named by the first words, and how many it took.
fn provider_prefix(words: &[String]) -> Option<(&'static str, usize)> {
    (1..=PROVIDER_WORDS.min(words.len()))
        .rev()
        .find_map(|n| Some((canonical_provider(&words[..n].join(" "))?, n)))
}

fn to_words(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_string).collect()
}

/// What `find` and `open` act on: a name, and optionally a kind and a provider.
struct Subject {
    name: String,
    provider: Option<String>,
    scope: Scope,
    /// The kind followed "in", so it cannot be part of the name.
    strict: bool,
}

fn subject(text: &str) -> Subject {
    let mut words = to_words(tidy(text));
    let mut provider = take_provider_suffix(&mut words);
    let mut scope = Scope::All;
    if let Some((kind, named)) = take_scope_suffix(&mut words) {
        scope = kind;
        // "in Claude in my chats" names the provider first.
        provider = provider
            .or(named)
            .or_else(|| take_provider_suffix(&mut words));
    }
    // After "in chats", only another "chat" is redundant. "project Apollo in chats" is a name.
    let suffix = scope;
    let agrees = |kind: &Scope| suffix == Scope::All || suffix == *kind;
    for determiners in [["my", "the"].as_slice(), &["saved"]] {
        if words.len() > 1 && determiners.contains(&bare(&words[0]).as_str()) {
            words.remove(0);
        }
    }
    join_dot(&mut words);
    if let Some(leading) = words
        .first()
        .and_then(|word| Scope::spoken(word))
        .filter(agrees)
    {
        scope = leading;
        words.remove(0);
        if words.len() > 1 && ["on", "for", "about"].contains(&bare(&words[0]).as_str()) {
            words.remove(0);
        }
        join_dot(&mut words);
    } else if words.len() > 1 {
        // Singular only: "Side projects" is a title, "Apollo project" names a project.
        let last = bare(&words[words.len() - 1]);
        if let Some(trailing) = Scope::spoken(&last)
            .filter(|scope| scope.word() == last)
            .filter(agrees)
        {
            scope = trailing;
            words.pop();
        }
    }
    if provider.is_none() {
        let skip = usize::from(words.len() > 1 && bare(&words[0]) == "on");
        if let Some((id, n)) = provider_prefix(&words[skip..]) {
            let next = words.get(skip + n);
            if next.is_none_or(|word| bare(word) == "on") {
                provider = Some(id);
                words.drain(..(skip + n + 1).min(words.len()));
                join_dot(&mut words);
            }
        }
    }
    let name = words.join(" ");
    Subject {
        name: tidy(&name).to_string(),
        provider: provider.map(str::to_string),
        scope,
        strict: suffix != Scope::All,
    }
}

/// Drops what only separates a prompt from the words before it. Punctuation that belongs to the
/// prompt stays: "-5 degrees", ".NET", "#331".
fn skip_delimiters(text: &str) -> &str {
    let mut text = text.trim_start();
    while let Some(c) = text.chars().next() {
        let after = &text[c.len_utf8()..];
        let delimits = match c {
            ',' | ';' | ':' | '?' | '!' | '…' => true,
            '.' => !after.starts_with(char::is_alphanumeric),
            '—' | '–' => !after.starts_with(|c: char| c.is_ascii_digit()),
            '-' => {
                let after = after.trim_start_matches('-');
                after.is_empty() || after.starts_with(char::is_whitespace)
            }
            _ => false,
        };
        if !delimits {
            break;
        }
        text = after.trim_start();
    }
    text
}

/// The text for a composer, without the word that joined it to the name.
fn prompt_text(words: &[String]) -> String {
    let text = words.join(" ");
    let text = skip_delimiters(&text);
    let joined = ["to", "about", "saying"].iter().find_map(|joiner| {
        strip_word(text, joiner)?;
        Some(skip_delimiters(&text[joiner.len()..]))
    });
    joined.unwrap_or(text).to_string()
}

/// "run morning", "run routine morning", "routine morning", "start routine morning".
fn parse_routine(text: &str) -> Option<Command> {
    let rest = strip_phrase(text, "start routine")
        .or_else(|| strip_phrase(text, "run routine"))
        .or_else(|| strip_word(text, "routine"))
        .or_else(|| strip_word(text, "run"))?;
    let name = tidy(rest);
    Some(if name.is_empty() {
        Command::Empty { verb: "run" }
    } else {
        Command::Routine {
            name: name.to_string(),
        }
    })
}

/// "ask GTM with Summarise risks": the words after the last " with " may name a saved prompt.
/// The lookup stays with the caller, which has the file. Here only the spoken name is split.
fn split_with_prompt(request: &str) -> (String, Option<String>) {
    let words = to_words(request);
    let Some(at) = words.iter().rposition(|word| bare(word) == "with") else {
        return (request.to_string(), None);
    };
    if at == 0 || at + 1 >= words.len() {
        return (request.to_string(), None);
    }
    (
        words[..at].join(" "),
        Some(format!("with {}", words[at + 1..].join(" "))),
    )
}

/// "new chat", "start a new chat in Claude about pricing", "new Gemini chat". "open new chat" is
/// left to `open`, because providers title untitled chats "New chat".
fn parse_new_chat(said: &str) -> Option<Command> {
    let words = to_words(said);
    let is = |at: usize, options: &[&str]| {
        words
            .get(at)
            .is_some_and(|word| options.contains(&bare(word).as_str()))
    };
    let verb = is(0, &["start", "begin", "create", "make", "open"]);
    let mut at = usize::from(verb);
    let article = is(at, &["a"]);
    if article && !verb || is(0, &["open"]) && !article {
        return None;
    }
    at += usize::from(article);
    if is(at, &["new"]) {
        at += 1;
    } else if !is(0, &["start", "begin"]) {
        return None;
    }
    let mut provider = None;
    if let Some((id, n)) = provider_prefix(&words[at..]) {
        if is(at + n, &["chat", "conversation"]) {
            provider = Some(id);
            at += n;
        }
    }
    if !is(at, &["chat", "conversation"]) {
        return None;
    }
    let mut rest = words[at + 1..].to_vec();
    if provider.is_none() {
        if rest
            .first()
            .is_some_and(|word| ["in", "on", "with", "using"].contains(&bare(word).as_str()))
        {
            if let Some((id, n)) = provider_prefix(&rest[1..]) {
                provider = Some(id);
                rest.drain(..=n);
            } else if bare(&rest[0]) != "on" {
                let spoken = tidy(&rest[1..].join(" ")).to_string();
                return Some(Command::UnknownProvider { spoken });
            } else {
                rest.remove(0);
            }
        }
        if provider.is_none() {
            provider = take_provider_suffix(&mut rest);
        }
    }
    Some(Command::NewChat {
        provider: provider.map(str::to_string),
        prompt: prompt_text(&rest),
    })
}

fn is_screen_command(text: &str) -> bool {
    strip_phrase(text, "switch to").is_some()
        || SCREEN_VERBS
            .iter()
            .any(|verb| strip_word(text, verb).is_some())
}

/// "find GTM then export it" is a plan. "then" inside a title is not, so a verb has to follow.
fn has_second_step(text: &str) -> bool {
    text.match_indices(' ').any(|(at, _)| {
        strip_word(&text[at + 1..], "then").is_some_and(|step| {
            is_screen_command(step)
                || FIND_VERBS
                    .iter()
                    .chain(&["open", "drive", "do it in"])
                    .any(|verb| strip_phrase(step, verb).is_some())
        })
    })
}

/// "open Chrome" is the browser itself. "open edge cases" is a title.
fn is_browser(target: &str) -> bool {
    let words = plain(target);
    let words: Vec<&str> = words.split(' ').collect();
    let Some((browser, before)) = words.split_last() else {
        return false;
    };
    let before = match before {
        [rest @ .., "google"] if *browser == "chrome" => rest,
        [rest @ .., "my" | "the" | "a"] => rest,
        rest => rest,
    };
    BROWSERS.contains(browser) && before.is_empty()
}

/// The browser named by the last words, "in Firefox" or "with the Brave browser", which are then
/// removed. `None` when there is none, and "" for "in my browser", which names none.
fn take_browser_suffix(words: &mut Vec<String>) -> Option<&'static str> {
    (1..=BROWSER_WORDS).rev().find_map(|n| {
        let mut at = words.len().checked_sub(n)?;
        let spoken = plain(&words[at..].join(" "));
        let spoken = spoken.strip_suffix(" browser").unwrap_or(&spoken);
        let (_, name) = OPEN_IN.iter().find(|(said, _)| *said == spoken)?;
        let ends = |at: usize, options: &[&str]| {
            at > 0 && options.contains(&bare(&words[at - 1]).as_str())
        };
        at -= usize::from(ends(at, &["my", "the", "a"]));
        if !ends(at, &["in", "using", "with"]) {
            return None;
        }
        words.truncate(at - 1);
        Some(*name)
    })
}

/// Parse one utterance. Pure: no index, disk, network or model. Case, extra spaces, a leading
/// "please" and trailing punctuation are ignored.
pub fn parse(utterance: &str) -> Command {
    let addressed = address(utterance);
    let heard = collapse(addressed.map_or(utterance, |address| address.command));
    let heard = strip_word(&heard, "please").unwrap_or(&heard);
    let text = tidy(heard);
    if text.is_empty() {
        return Command::Unresolved;
    }
    if strip_word(text, "guide").is_some() {
        return Command::Guide;
    }
    if strip_word(text, "drive").is_some() || strip_phrase(text, "do it in").is_some() {
        return Command::Drive;
    }
    if let Some(command) = parse_routine(text) {
        return command;
    }
    // A prompt keeps its own punctuation, and its words are never read as commands.
    if let Some(command) = parse_new_chat(heard) {
        return command;
    }
    if let Some(request) = strip_word(heard, "ask").or_else(|| strip_word(heard, "prime")) {
        return if tidy(request).is_empty() {
            Command::Empty { verb: "ask" }
        } else {
            Command::Ask {
                request: request.to_string(),
            }
        };
    }
    if is_screen_command(text) || has_second_step(text) {
        return Command::Screen;
    }
    if let Some(rest) = strip_word(text, "open") {
        if is_browser(rest) {
            return Command::Drive;
        }
        let mut words = to_words(rest);
        let browser = take_browser_suffix(&mut words);
        let Subject {
            name: target,
            provider,
            scope,
            strict,
        } = subject(&words.join(" "));
        // A service's page, or whatever "it" is, has no saved title to look up.
        let titled =
            !target.is_empty() && !["it", "this", "that"].contains(&bare(&target).as_str());
        if browser.is_some() && !titled {
            return Command::Drive;
        }
        return if target.is_empty() && provider.is_none() {
            Command::Empty { verb: "open" }
        } else {
            Command::Open {
                target,
                provider,
                scope,
                strict,
                browser: browser.filter(|name| !name.is_empty()).map(str::to_string),
            }
        };
    }
    for &verb in FIND_VERBS {
        if let Some(rest) = strip_phrase(text, verb) {
            let Subject {
                name: query,
                provider,
                scope,
                strict,
            } = subject(strip_word(rest, "for").unwrap_or(rest));
            return if query.is_empty() && provider.is_none() {
                Command::Empty { verb }
            } else {
                Command::Find {
                    query,
                    provider,
                    scope,
                    strict,
                }
            };
        }
    }
    if addressed.is_none() {
        return Command::Unresolved;
    }
    // A name on its own. The kind stays literal: nobody said find, so "project Apollo" may be
    // the whole title.
    let mut words = to_words(text);
    let provider = take_provider_suffix(&mut words).map(str::to_string);
    join_dot(&mut words);
    Command::Find {
        query: tidy(&words.join(" ")).to_string(),
        provider,
        scope: Scope::All,
        strict: false,
    }
}

/// "RoadmapBot" is said "roadmap bot", and "GTMPlanner" is said "GTM planner".
fn split_camel(title: &str) -> String {
    let chars: Vec<char> = title.chars().collect();
    let mut out = String::new();
    for (i, c) in chars.iter().enumerate() {
        if i > 0 && c.is_uppercase() {
            let before = chars[i - 1];
            let next_lower = chars.get(i + 1).is_some_and(|c| c.is_lowercase());
            if before.is_lowercase() || (before.is_uppercase() && next_lower) {
                out.push(' ');
            }
        }
        out.push(*c);
    }
    out
}

fn without_bot_suffix(name: &str) -> &str {
    let mut name = name;
    while let Some((rest, _)) = name
        .rsplit_once(' ')
        .filter(|(_, last)| BOT_SUFFIXES.contains(last))
    {
        name = rest;
    }
    name
}

/// What a person may call a bot, derived from its title: the whole name, the name without
/// "bot" or "GPT", and the initials of three words or more. A provider's own name is never an
/// alias, so "ask Claude" means Claude.
pub fn bot_aliases(title: &str) -> Vec<String> {
    let full = name_key(title);
    let split = name_key(&split_camel(title));
    let core = without_bot_suffix(&split).to_string();
    let initials = if core.split(' ').count() >= 3 {
        core.split(' ').filter_map(|w| w.chars().next()).collect()
    } else {
        String::new()
    };
    let mut aliases: Vec<String> = Vec::new();
    for alias in [full, split, core, initials] {
        if alias.chars().count() > 1
            && canonical_provider(&alias).is_none()
            && !aliases.contains(&alias)
        {
            aliases.push(alias);
        }
    }
    aliases
}

/// Spaces are where recognition differs most: "g t m", "road map".
fn compact(name: &str) -> String {
    name.split(' ').collect()
}

/// The bots `spoken` names. A whole title beats an alias, so "Research" is not "Research GPT".
fn named_bots(bots: &[Hit], spoken: &str) -> Vec<Hit> {
    let said = name_key(spoken);
    let forms = [compact(&said), compact(without_bot_suffix(&said))];
    if forms[0].is_empty() || canonical_provider(&said).is_some() {
        return Vec::new();
    }
    let pick = |matches: &dyn Fn(&Hit) -> bool| -> Vec<Hit> {
        bots.iter().filter(|bot| matches(bot)).cloned().collect()
    };
    let exact = pick(&|bot| compact(&name_key(&bot.title)) == forms[0]);
    if !exact.is_empty() {
        return exact;
    }
    pick(&|bot| {
        bot_aliases(&bot.title)
            .iter()
            .any(|alias| forms.contains(&compact(alias)))
    })
}

fn zero_hits_message(query: &str, provider: Option<&str>) -> String {
    match provider {
        Some(provider) => format!("No saved chats in {provider} match '{query}'."),
        None => format!("No saved chats match '{query}'."),
    }
}

fn no_saved_chats(query: &str, prompt: &str) -> Outcome {
    Outcome::NoSavedChats {
        query: query.to_string(),
        prompt: prompt.to_string(),
        message: NO_SAVED_CHATS.into(),
    }
}

fn looks_like_url(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://")
}

fn open_hit(hit: Hit, prompt: &str, browser: Option<&str>) -> Outcome {
    if hit.url.trim().is_empty() {
        Outcome::MissingUrl {
            message: format!("'{}' has no saved link.", hit.title),
            hit,
            prompt: prompt.to_string(),
        }
    } else if prompt.is_empty() {
        Outcome::Open {
            hit,
            browser: browser.map(str::to_string),
        }
    } else {
        Outcome::Prime {
            hit,
            prompt: prompt.to_string(),
        }
    }
}

/// The searches to try, in order. "dot matrix" may be a title rather than ".matrix", and
/// "project" may be a word in the title rather than its kind. A strict kind never leaves its scope:
/// "open Apollo in projects" must not open a chat called "Apollo project".
fn spellings(query: &str, scope: Scope, strict: bool) -> Vec<(String, Scope)> {
    let mut tries = vec![(query.to_string(), scope)];
    if let Some(rest) = query.strip_prefix('.') {
        tries.push((format!("dot {rest}"), scope));
    }
    if scope != Scope::All && !strict && !query.is_empty() {
        tries.push((format!("{query} {}", scope.word()), Scope::All));
    }
    tries
}

fn search(
    index: &dyn MemoryIndex,
    text: &str,
    provider: Option<&str>,
    scope: Scope,
    limit: usize,
) -> Result<Vec<Hit>, String> {
    index.search(&SearchQuery {
        text: text.to_string(),
        provider: provider.map(str::to_string),
        scope,
        limit,
    })
}

struct Found {
    query: String,
    scope: Scope,
    hits: Vec<Hit>,
}

fn gather(
    index: &dyn MemoryIndex,
    query: &str,
    provider: Option<&str>,
    scope: Scope,
    strict: bool,
    limit: usize,
) -> Result<Found, String> {
    for (query, scope) in spellings(query, scope, strict) {
        let hits = search(index, &query, provider, scope, limit)?;
        if !hits.is_empty() {
            return Ok(Found { query, scope, hits });
        }
    }
    Ok(Found {
        query: query.to_string(),
        scope,
        hits: Vec::new(),
    })
}

/// Nothing matched. An index with nothing in it is a different answer from a wrong name.
fn nothing(
    index: &dyn MemoryIndex,
    query: &str,
    provider: Option<&str>,
    scope: Scope,
    prompt: &str,
) -> Result<Outcome, String> {
    if search(index, "", None, Scope::All, 1)?.is_empty() {
        return Ok(no_saved_chats(query, prompt));
    }
    Ok(Outcome::ZeroHits {
        message: zero_hits_message(query, provider),
        query: query.to_string(),
        provider: provider.map(str::to_string),
        scope,
        prompt: prompt.to_string(),
    })
}

fn run_find(
    index: &dyn MemoryIndex,
    query: &str,
    provider: Option<&str>,
    scope: Scope,
    strict: bool,
) -> Result<Outcome, String> {
    let found = gather(index, query, provider, scope, strict, HIT_LIMIT)?;
    if found.hits.is_empty() {
        return nothing(index, query, provider, scope, "");
    }
    Ok(Outcome::Search {
        query: found.query,
        provider: provider.map(str::to_string),
        scope: found.scope,
        prompt: String::new(),
        browser: None,
        by_name: false,
        hits: found.hits,
    })
}

/// A title as speech can tell it from another: a leading dot is said, other punctuation is not.
fn spoken_title(title: &str) -> (bool, String) {
    (title.trim().starts_with('.'), name_key(title))
}

/// The one hit whose title is what was said: as written first, then ignoring punctuation.
/// `Err` holds the ties, because two chats that are said the same way are not a clear winner.
fn by_title<'a>(hits: &'a [Hit], target: &str, scope: Scope) -> Option<Result<&'a Hit, ()>> {
    let said = target.trim().to_lowercase();
    let key = name_key(target);
    // "Support bot" is parsed as a bot called Support, but its title may be the whole phrase.
    let with_kind = name_key(&format!("{target} {}", scope.word()));
    let one = |matches: &dyn Fn(&Hit) -> bool| {
        let mut same = hits.iter().filter(|hit| matches(hit));
        let first = same.next()?;
        Some(if same.next().is_some() {
            Err(())
        } else {
            Ok(first)
        })
    };
    let heard = spoken_title(target);
    let sounds_like = |hit: &Hit| !key.is_empty() && spoken_title(&hit.title) == heard;
    one(&|hit| hit.title.trim().to_lowercase() == said || sounds_like(hit)).or_else(|| {
        one(&|hit| {
            let title = name_key(&hit.title);
            !key.is_empty() && (title == key || (scope != Scope::All && title == with_kind))
        })
    })
}

/// Whether the browser that was "named" is the end of this title, as in "Memory leak in Chrome".
fn titled_with_browser(hit: &Hit, target: &str, browser: &str) -> bool {
    let mut words = to_words(tidy(&hit.title));
    take_browser_suffix(&mut words) == Some(browser)
        && name_key(&words.join(" ")) == name_key(target)
}

/// Launches only a clear winner: the one exact title, or the only match. Anything less is a list.
fn run_open(
    index: &dyn MemoryIndex,
    target: &str,
    provider: Option<&str>,
    scope: Scope,
    strict: bool,
    prompt: &str,
    browser: Option<&str>,
) -> Result<Outcome, String> {
    if looks_like_url(target) {
        return Ok(match index.lookup_url(target)?.into_iter().next() {
            Some(hit) => open_hit(hit, prompt, browser),
            None => nothing(index, target, None, scope, prompt)?,
        });
    }
    let mut found = gather(index, target, provider, scope, strict, EVERY_HIT)?;
    let mut by_name = false;
    // "open Claude" names a service, not a chat, so a lone chat there is not what was asked for.
    if !target.is_empty() {
        let titled = by_title(&found.hits, target, scope);
        // A kind said before "in Chrome" ends the name, so then the browser is not part of it.
        let whole: Vec<&Hit> = browser
            .filter(|_| scope == Scope::All)
            .map(|name| {
                let whole = |hit: &&Hit| titled_with_browser(hit, target, name);
                found.hits.iter().filter(whole).collect()
            })
            .unwrap_or_default();
        match (titled, whole.as_slice()) {
            (Some(Ok(hit)), []) => return Ok(open_hit(hit.clone(), prompt, browser)),
            (None, [hit]) => return Ok(open_hit((*hit).clone(), prompt, None)),
            _ => {}
        }
        if titled.is_none() && matches!(scope, Scope::All | Scope::Bot) {
            let bots = search(index, "", provider, Scope::Bot, EVERY_HIT)?;
            let named = named_bots(&bots, target);
            if let (Scope::Bot, [bot]) = (scope, named.as_slice()) {
                return Ok(open_hit(bot.clone(), prompt, browser));
            }
            // Ahead of the text matches, so `HIT_LIMIT` never cuts the ones that were named.
            by_name = !named.is_empty();
            found
                .hits
                .retain(|hit| !named.iter().any(|bot| bot.id == hit.id));
            found.hits.splice(0..0, named);
        }
        if found.hits.len() == 1 {
            return Ok(open_hit(found.hits.remove(0), prompt, browser));
        }
    }
    if found.hits.is_empty() {
        return nothing(index, target, provider, scope, prompt);
    }
    found.hits.truncate(HIT_LIMIT);
    Ok(Outcome::Search {
        query: found.query,
        provider: provider.map(str::to_string),
        scope: found.scope,
        prompt: prompt.to_string(),
        browser: browser.map(str::to_string),
        by_name,
        hits: found.hits,
    })
}

/// Bots first, by the longest name that starts the request; then a provider, which starts a
/// chat; then any saved item. The prompt is typed, never sent.
fn run_ask(memory: Option<&dyn MemoryIndex>, request: &str) -> Result<Outcome, String> {
    let first = run_ask_words(memory, request)?;
    let (asked, with) = split_with_prompt(request);
    let Some(prompt) = with else {
        return Ok(first);
    };
    // A unique match of the whole request wins, including a title that contains "with".
    if matches!(
        first,
        Outcome::Prime { .. }
            | Outcome::Open { .. }
            | Outcome::NewChat { .. }
            | Outcome::MissingUrl { .. }
    ) {
        return Ok(first);
    }
    // A search that already split off a prompt keeps that prompt.
    if matches!(&first, Outcome::Search { prompt, .. } if !prompt.is_empty()) {
        return Ok(first);
    }
    if matches!(first, Outcome::ZeroHits { .. } | Outcome::Search { .. }) {
        let second = run_ask_words(memory, &asked)?;
        if matches!(
            second,
            Outcome::Prime { .. }
                | Outcome::Open { .. }
                | Outcome::NewChat { .. }
                | Outcome::Search { .. }
        ) {
            return Ok(with_ask_prompt(second, prompt));
        }
    }
    Ok(first)
}

fn with_ask_prompt(outcome: Outcome, prompt: String) -> Outcome {
    match outcome {
        Outcome::Open { hit, .. } | Outcome::Prime { hit, .. } => Outcome::Prime { hit, prompt },
        Outcome::NewChat { provider, .. } => Outcome::NewChat { provider, prompt },
        Outcome::Search {
            query,
            provider,
            scope,
            browser,
            by_name,
            hits,
            ..
        } => Outcome::Search {
            query,
            provider,
            scope,
            prompt,
            browser,
            by_name,
            hits,
        },
        other => other,
    }
}

fn run_ask_words(memory: Option<&dyn MemoryIndex>, request: &str) -> Result<Outcome, String> {
    let words = to_words(request);
    if let Some(index) = memory {
        let bots = search(index, "", None, Scope::Bot, EVERY_HIT)?;
        for n in (1..=words.len()).rev() {
            let spoken = words[..n].join(" ");
            let named = named_bots(&bots, &spoken);
            let prompt = prompt_text(&words[n..]);
            match named.as_slice() {
                [] => continue,
                [bot] => return Ok(open_hit(bot.clone(), &prompt, None)),
                _ => {
                    return Ok(Outcome::Search {
                        query: tidy(&spoken).to_string(),
                        provider: None,
                        scope: Scope::Bot,
                        prompt,
                        browser: None,
                        by_name: true,
                        hits: named.into_iter().take(HIT_LIMIT).collect(),
                    })
                }
            }
        }
    }
    if let Some((provider, n)) = provider_prefix(&words) {
        return Ok(Outcome::NewChat {
            provider: Some(provider.to_string()),
            prompt: prompt_text(&words[n..]),
        });
    }
    let split = (1..words.len())
        .find(|at| {
            words[at - 1].ends_with([',', ':']) || ASK_SPLITS.contains(&bare(&words[*at]).as_str())
        })
        .unwrap_or(words.len());
    let Subject {
        name: target,
        provider,
        scope,
        strict,
    } = subject(&words[..split].join(" "));
    let prompt = prompt_text(&words[split..]);
    match memory {
        Some(index) => run_open(
            index,
            &target,
            provider.as_deref(),
            scope,
            strict,
            &prompt,
            None,
        ),
        None => Ok(no_saved_chats(&target, &prompt)),
    }
}

/// Runs one command. Nothing here falls through: with no index a memory command says so, and a
/// screen command without Drive is refused rather than searched for.
pub fn execute(command: Command, utterance: &str, host: &Host) -> Outcome {
    let memory = host.memory.as_deref();
    let result = match command {
        Command::Find {
            query,
            provider,
            scope,
            strict,
        } => match memory {
            Some(index) => run_find(index, &query, provider.as_deref(), scope, strict),
            None => Ok(no_saved_chats(&query, "")),
        },
        Command::Open {
            target,
            provider,
            scope,
            strict,
            browser,
        } => {
            let named = browser.as_deref();
            let provider = provider.as_deref();
            let opened = match memory {
                Some(index) => run_open(index, &target, provider, scope, strict, "", named),
                None => Ok(no_saved_chats(&target, "")),
            };
            match opened {
                // "open Gmail in Chrome" names no saved item, so with Drive open it is Drive's.
                Ok(Outcome::ZeroHits { .. } | Outcome::NoSavedChats { .. })
                    if host.drive && named.is_some() =>
                {
                    Ok(Outcome::Handoff {
                        utterance: collapse(utterance),
                    })
                }
                opened => opened,
            }
        }
        Command::Ask { request } => run_ask(memory, &request),
        Command::NewChat { provider, prompt } => Ok(Outcome::NewChat { provider, prompt }),
        Command::Routine { .. } => Ok(Outcome::Handoff {
            utterance: collapse(utterance),
        }),
        Command::Screen if !host.drive => Ok(Outcome::ScreenControlOff {
            message: SCREEN_CONTROL_OFF.into(),
        }),
        Command::Guide | Command::Drive | Command::Screen => Ok(Outcome::Handoff {
            utterance: collapse(utterance),
        }),
        Command::Empty { verb } => Ok(Outcome::EmptyQuery {
            message: if verb == "ask" {
                "Say ask, then who, then what to ask.".into()
            } else if verb == "run" {
                "Say run and then the routine name.".into()
            } else {
                format!("Say {verb} and then what to look for.")
            },
        }),
        Command::UnknownProvider { spoken } => Ok(Outcome::UnknownProvider {
            message: format!("'{spoken}' is not a known service."),
            spoken,
        }),
        Command::Unresolved => Ok(Outcome::Unresolved {
            utterance: tidy(&collapse(utterance)).to_string(),
        }),
    };
    result.unwrap_or_else(|message| Outcome::IndexError { message })
}

/// Default path: parse the phrase and run it. No model client is a parameter, so this function
/// cannot invoke one.
pub fn resolve(utterance: &str, host: &Host) -> Outcome {
    execute(parse(utterance), utterance, host)
}

#[cfg(test)]
pub(crate) mod fake {
    use super::*;
    use std::sync::Mutex;

    /// Matches every word on the title, provider and link, like the real index does.
    pub struct FakeIndex {
        pub items: Vec<Hit>,
        pub queries: Mutex<Vec<SearchQuery>>,
        pub url_lookups: Mutex<Vec<String>>,
    }

    impl FakeIndex {
        pub fn new(items: Vec<Hit>) -> Arc<Self> {
            Arc::new(Self {
                items,
                queries: Mutex::default(),
                url_lookups: Mutex::default(),
            })
        }
    }

    impl MemoryIndex for FakeIndex {
        fn search(&self, query: &SearchQuery) -> Result<Vec<Hit>, String> {
            self.queries.lock().unwrap().push(query.clone());
            let text = query.text.to_lowercase();
            Ok(self
                .items
                .iter()
                .filter(|hit| query.provider.as_ref().is_none_or(|p| hit.provider == *p))
                .filter(|hit| query.scope == Scope::All || hit.kind == query.scope.word())
                .filter(|hit| {
                    let hay = format!("{} {} {}", hit.title, hit.provider, hit.url).to_lowercase();
                    text.split_whitespace().all(|word| hay.contains(word))
                })
                .take(query.limit)
                .cloned()
                .collect())
        }

        fn lookup_url(&self, url: &str) -> Result<Vec<Hit>, String> {
            self.url_lookups.lock().unwrap().push(url.to_string());
            let same = self.items.iter().filter(|hit| hit.url == url);
            Ok(same.cloned().collect())
        }
    }

    pub fn item(kind: &str, id: &str, title: &str, provider: &str, url: &str) -> Hit {
        Hit {
            id: id.into(),
            kind: kind.into(),
            title: title.into(),
            provider: provider.into(),
            url: url.into(),
        }
    }

    pub fn host(memory: &Arc<FakeIndex>) -> Host {
        Host {
            memory: Some(memory.clone()),
            drive: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake::{host, item, FakeIndex};
    use super::*;
    use crate::store;
    use crate::voice::memory::SavedIndex;
    use rusqlite::Connection;
    use serde_json::json;

    fn sample() -> Arc<FakeIndex> {
        let link = |id: &str| format!("https://claude.ai/chat/{id}");
        FakeIndex::new(vec![
            item("chat", "c1", "Robot camera", "claude", &link("c1")),
            item(
                "chat",
                "g1",
                "Robot camera",
                "chatgpt",
                "https://chatgpt.com/c/g1",
            ),
            item("chat", "k1", "Lens choice", "claude", &link("k1")),
            item("project", "n1", "No link project", "claude", ""),
            item(
                "project",
                "i1",
                ".inbox",
                "claude",
                "https://claude.ai/project/i1",
            ),
            item(
                "project",
                "p1",
                ".projects",
                "chatgpt",
                "https://chatgpt.com/g/p1",
            ),
            item(
                "chat",
                "p2",
                "Side .projects notes",
                "chatgpt",
                "https://chatgpt.com/c/p2",
            ),
            item(
                "project",
                "a1",
                "Apollo",
                "chatgpt",
                "https://chatgpt.com/g/a1",
            ),
            item("chat", "a2", "Apollo budget", "claude", &link("a2")),
            item(
                "bot",
                "b1",
                "RoadmapBot",
                "chatgpt",
                "https://chatgpt.com/g/b1",
            ),
            item(
                "bot",
                "b2",
                "Go To Market GPT",
                "chatgpt",
                "https://chatgpt.com/g/b2",
            ),
            item(
                "bot",
                "b3",
                "Claude Helper",
                "chatgpt",
                "https://chatgpt.com/g/b3",
            ),
            item("chat", "r1", "Roadmap", "claude", &link("r1")),
            item("chat", "d1", "Dot matrix printer", "claude", &link("d1")),
        ])
    }

    fn say(utterance: &str) -> Outcome {
        resolve(utterance, &host(&sample()))
    }

    fn opened(utterance: &str) -> String {
        match say(utterance) {
            Outcome::Open { hit, .. } => hit.id,
            other => panic!("{utterance:?} did not open: {other:?}"),
        }
    }

    fn listed(utterance: &str) -> Vec<String> {
        match say(utterance) {
            Outcome::Search { hits, .. } => hits.into_iter().map(|hit| hit.id).collect(),
            other => panic!("{utterance:?} did not list: {other:?}"),
        }
    }

    #[test]
    fn the_shared_fixture_parses_the_same_here_and_in_the_window() {
        let fixture = include_str!("../../../tests/fixtures/voice-grammar.json");
        let rows: Vec<Value> = serde_json::from_str(fixture).unwrap();
        assert!(rows.len() > 60);
        let wrong: Vec<String> = rows
            .iter()
            .filter_map(|row| {
                let got = serde_json::to_value(parse(row["said"].as_str().unwrap())).unwrap();
                (got != row["command"]).then(|| format!("{} -> {got}", row["said"]))
            })
            .collect();
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn a_kind_after_in_is_a_scope_and_not_part_of_the_name() {
        let find = |query: &str, scope, provider: Option<&str>| Command::Find {
            query: query.into(),
            provider: provider.map(str::to_string),
            scope,
            // Every row with a kind says it after "in".
            strict: scope != Scope::All,
        };
        for (said, query, scope, provider) in [
            ("orbiter, look for gtd in chats", "gtd", Scope::Chat, None),
            (
                "orbiter, look for gtd in projects",
                "gtd",
                Scope::Project,
                None,
            ),
            ("find gtd in my projects", "gtd", Scope::Project, None),
            ("search gtd in bots", "gtd", Scope::Bot, None),
            ("find gtd in my saved chat.", "gtd", Scope::Chat, None),
            (
                "look for gtd in chats in claude",
                "gtd",
                Scope::Chat,
                Some("claude"),
            ),
            (
                "look for gtd in claude chats",
                "gtd",
                Scope::Chat,
                Some("claude"),
            ),
            (
                "find gtd in claude in my chats",
                "gtd",
                Scope::Chat,
                Some("claude"),
            ),
            (
                "find lens in my chat gpt projects",
                "lens",
                Scope::Project,
                Some("chatgpt"),
            ),
            // The alias "chat gpt" and the kind "chat" share a word.
            ("find lens in chat gpt", "lens", Scope::All, Some("chatgpt")),
            ("find chats about gtd in chats", "gtd", Scope::Chat, None),
            (
                "find project Apollo in chats",
                "project Apollo",
                Scope::Chat,
                None,
            ),
            // No "in": the plural belongs to the title.
            ("find Side projects", "Side projects", Scope::All, None),
            (
                "find Side projects in claude",
                "Side projects",
                Scope::All,
                Some("claude"),
            ),
            (
                "find work in progress",
                "work in progress",
                Scope::All,
                None,
            ),
        ] {
            assert_eq!(parse(said), find(query, scope, provider), "{said}");
        }
        assert_eq!(
            parse("open gtd in claude chats"),
            Command::Open {
                target: "gtd".into(),
                provider: Some("claude".into()),
                scope: Scope::Chat,
                strict: true,
                browser: None,
            }
        );
        assert_eq!(parse("find in chats"), Command::Empty { verb: "find" });
    }

    #[test]
    fn every_way_to_say_find_is_find() {
        for verb in ["find", "search", "look for", "look up", "show me", "show"] {
            for prefix in ["", "Orbiter, "] {
                let said = format!("{prefix}{verb} GTM");
                assert_eq!(
                    parse(&said),
                    Command::Find {
                        query: "GTM".into(),
                        provider: None,
                        scope: Scope::All,
                        strict: false,
                    },
                    "{said}"
                );
            }
            assert_eq!(parse(verb), Command::Empty { verb });
        }
        assert_eq!(parse("showcase ideas"), Command::Unresolved);
        assert_eq!(parse("look at this"), Command::Unresolved);
        assert_eq!(parse("find GTM then look up pricing"), Command::Screen);
    }

    /// "in projects" is a filter. "Apollo project" may be the title of a chat.
    #[test]
    fn only_a_bare_kind_is_retried_outside_its_scope() {
        let index = FakeIndex::new(vec![item(
            "chat",
            "x",
            "Apollo Project",
            "claude",
            "https://claude.ai/chat/x",
        )]);
        for said in [
            "Open Apollo in projects",
            "Orbiter, look for Apollo in projects",
            "find Apollo in my saved projects",
            "find project Apollo in projects",
            "open Apollo in claude projects",
            "ask Apollo in projects to plan the launch",
        ] {
            match resolve(said, &host(&index)) {
                Outcome::ZeroHits { query, scope, .. } => {
                    assert_eq!(
                        (query.as_str(), scope),
                        ("Apollo", Scope::Project),
                        "{said}"
                    );
                }
                other => panic!("{said}: {other:?}"),
            }
        }
        for said in ["Open Apollo project", "open project Apollo"] {
            match resolve(said, &host(&index)) {
                Outcome::Open { hit, .. } => assert_eq!(hit.id, "x", "{said}"),
                other => panic!("{said}: {other:?}"),
            }
        }
        match resolve("find Apollo project", &host(&index)) {
            Outcome::Search { hits, scope, .. } => {
                assert_eq!((hits[0].id.as_str(), scope), ("x", Scope::All));
            }
            other => panic!("{other:?}"),
        }
    }

    /// A strict kind limits the search to that kind. It does not hide what is there.
    #[test]
    fn a_strict_kind_still_finds_its_own() {
        let index = FakeIndex::new(vec![
            item("chat", "c", "Apollo", "claude", "https://claude.ai/chat/c"),
            item(
                "project",
                "p",
                "Apollo Project",
                "claude",
                "https://claude.ai/project/p",
            ),
        ]);
        match resolve("Open Apollo in projects", &host(&index)) {
            Outcome::Open { hit, .. } => assert_eq!(hit.id, "p"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_grammar_names_no_index_and_no_model() {
        let src = include_str!("intent.rs");
        let production = src.split("#[cfg(test)]").next().unwrap();
        for bad in [
            "rusqlite",
            "Connection",
            "crate::index",
            "crate::store",
            "model_clients",
            "reqwest",
        ] {
            assert!(!production.contains(bad), "the grammar mentions {bad}");
        }
        assert!(production.contains("pub fn parse(utterance: &str) -> Command"));
        assert!(production.contains("pub fn resolve(utterance: &str, host: &Host) -> Outcome"));
    }

    /// A new field here is a decision about message text, not a convenience (principle 2).
    #[test]
    fn a_hit_carries_titles_and_links_only() {
        let Hit {
            id: _,
            kind: _,
            title: _,
            provider: _,
            url: _,
        } = item("chat", "c", "t", "claude", "");
    }

    #[test]
    fn without_an_index_memory_commands_say_so_and_everything_else_works() {
        let none = Host::default();
        for utterance in [
            "find robot camera",
            "search lens in claude",
            "open robot camera",
            "open Notepad",
            "Orbiter, open .inbox in Claude.",
            "open https://claude.ai/chat/c1",
            "Orbiter, Roadmap Helper",
            "ask my Apollo project to summarise risks",
        ] {
            match resolve(utterance, &none) {
                Outcome::NoSavedChats { message, .. } => {
                    assert_eq!(message, "No saved chats yet. Import some?");
                }
                other => panic!("{utterance}: {other:?}"),
            }
        }
        for (utterance, provider, prompt) in [
            ("new chat", None, ""),
            ("new chat in Claude", Some("claude"), ""),
            ("ask Claude to plan it", Some("claude"), "plan it"),
        ] {
            assert_eq!(
                resolve(utterance, &none),
                Outcome::NewChat {
                    provider: provider.map(str::to_string),
                    prompt: prompt.into()
                }
            );
        }
        for utterance in ["guide me", "drive", "open Claude in Chrome"] {
            assert!(matches!(resolve(utterance, &none), Outcome::Handoff { .. }));
        }
        assert!(matches!(
            resolve("click OK", &none),
            Outcome::ScreenControlOff { .. }
        ));
        assert!(matches!(resolve("find", &none), Outcome::EmptyQuery { .. }));
        assert!(matches!(
            resolve("bring up the robot", &none),
            Outcome::Unresolved { .. }
        ));
    }

    #[test]
    fn an_index_with_nothing_in_it_is_not_a_wrong_name() {
        let empty = FakeIndex::new(Vec::new());
        for utterance in ["find robot", "open robot", "ask robot to help"] {
            assert!(
                matches!(
                    resolve(utterance, &host(&empty)),
                    Outcome::NoSavedChats { .. }
                ),
                "{utterance}"
            );
        }
    }

    #[test]
    fn screen_commands_need_drive() {
        let index = sample();
        let mut host = host(&index);
        for utterance in [
            "click OK",
            "Orbit, type hello",
            "switch to Slack",
            "find GTM then export it",
        ] {
            match resolve(utterance, &host) {
                Outcome::ScreenControlOff { message } => {
                    assert!(message.starts_with("Screen control is off"));
                }
                other => panic!("{utterance} ran without Drive: {other:?}"),
            }
        }
        assert!(
            index.queries.lock().unwrap().is_empty(),
            "a refused command searched"
        );
        host.drive = true;
        assert_eq!(
            resolve("click OK", &host),
            Outcome::Handoff {
                utterance: "click OK".into()
            }
        );
    }

    #[test]
    fn find_lists_every_kind_and_never_opens() {
        assert_eq!(listed("find lens choice"), ["k1"]);
        assert_eq!(listed("find apollo"), ["a1", "a2"]);
        assert_eq!(listed("find roadmap"), ["b1", "r1"]);
        assert_eq!(listed("search robot camera in chat gpt."), ["g1"]);
        assert_eq!(listed("find project apollo"), ["a1"]);
    }

    #[test]
    fn open_finds_a_dotted_name_however_it_was_heard() {
        for utterance in [
            "open .projects in ChatGPT",
            "open dot projects in chatgpt.",
            "Orbiter, open dot projects in Chat GPT?",
            "or bit open . projects, in chat-gpt!",
        ] {
            assert_eq!(opened(utterance), "p1", "{utterance}");
        }
        assert_eq!(opened("open dot inbox in Claude."), "i1");
        assert_eq!(opened("open inbox"), "i1");
        // A title that really says "dot" is still found.
        assert_eq!(opened("open dot matrix"), "d1");
    }

    #[test]
    fn open_launches_only_a_clear_winner() {
        assert_eq!(opened("open lens"), "k1");
        assert_eq!(opened("open Apollo"), "a1");
        assert_eq!(opened("open my Apollo project"), "a1");
        assert_eq!(opened("open robot camera in claude"), "c1");
        assert_eq!(listed("open robot camera"), ["c1", "g1"]);
        assert_eq!(opened("open side"), "p2");
    }

    fn titles(rows: &[(&str, &str, &str)]) -> Host {
        let link = |id: &str| format!("https://claude.ai/chat/{id}");
        let rows = rows.iter();
        host(&FakeIndex::new(
            rows.map(|(kind, id, title)| item(kind, id, title, "claude", &link(id)))
                .collect(),
        ))
    }

    /// The id that opened, and the browser that was named for it.
    fn opened_in(said: &str, host: &Host) -> (String, Option<String>) {
        match resolve(said, host) {
            Outcome::Open { hit, browser } => (hit.id, browser),
            other => panic!("{said:?} did not open: {other:?}"),
        }
    }

    #[test]
    fn open_uses_the_named_browser_and_otherwise_names_none() {
        let host = titles(&[("chat", "g", "GTM"), ("project", "a", "Apollo")]);
        for (said, id, browser) in [
            ("open my GTM chat in Firefox", "g", Some("Firefox")),
            ("open my GTM chat", "g", None),
            ("open my GTM chat in my browser", "g", None),
            ("Orbiter, open GTM using Edge.", "g", Some("Edge")),
            (
                "open project Apollo with Google Chrome",
                "a",
                Some("Chrome"),
            ),
            (
                "open https://claude.ai/chat/g in Firefox",
                "g",
                Some("Firefox"),
            ),
        ] {
            assert_eq!(
                opened_in(said, &host),
                (id.into(), browser.map(str::to_string)),
                "{said}"
            );
        }
    }

    #[test]
    fn a_title_that_ends_in_a_browser_is_still_a_title() {
        let mut rows = vec![
            ("chat", "m", "Memory leak in Chrome"),
            ("chat", "e", "Edge"),
        ];
        let said = "open memory leak in Chrome";
        assert_eq!(opened_in(said, &titles(&rows)), ("m".into(), None));
        // Only part of the title was said, or a kind ended it, so the browser is a browser.
        for said in ["open leak in Chrome", "open memory leak chat in Chrome"] {
            assert_eq!(
                opened_in(said, &titles(&rows)),
                ("m".into(), Some("Chrome".into())),
                "{said}"
            );
        }
        // Either could be meant.
        rows.push(("chat", "p", "Memory leak"));
        match resolve(said, &titles(&rows)) {
            Outcome::Search { hits, browser, .. } => {
                assert_eq!(hits.len(), 2);
                assert_eq!(browser.as_deref(), Some("Chrome"));
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn open_and_ask_show_every_similar_title_and_open_none() {
        for (rows, said) in [
            (["GTM launch", "GTM pricing"], "GTM"),
            (["GTM plan", "GTM plan"], "GTM plan"),
            // Speech cannot tell these apart, so neither is the one that was said.
            (["GTM plan", "GTM Plan!"], "GTM plan"),
            (["GTM plan", "The GTM plan"], "the GTM plan"),
        ] {
            let host = titles(&[("chat", "1", rows[0]), ("chat", "2", rows[1])]);
            for (command, prompt, named) in [
                (format!("open {said}"), "", None),
                (format!("open {said} chat in Firefox"), "", Some("Firefox")),
                (
                    format!("ask {said} to list the risks"),
                    "list the risks",
                    None,
                ),
            ] {
                match resolve(&command, &host) {
                    Outcome::Search {
                        hits,
                        prompt: kept,
                        browser,
                        ..
                    } => {
                        assert_eq!(hits.len(), 2, "{command}");
                        assert_eq!((kept.as_str(), browser.as_deref()), (prompt, named));
                    }
                    other => panic!("{command}: {other:?}"),
                }
            }
        }
        // A leading dot is said, so it does tell two titles apart.
        let dotted = titles(&[("chat", "1", "inbox"), ("chat", "2", ".inbox")]);
        assert_eq!(opened_in("open dot inbox", &dotted).0, "2");
        assert_eq!(opened_in("open inbox", &dotted).0, "1");
    }

    #[test]
    fn a_page_nobody_saved_is_drives_only_while_drive_is_open() {
        let said = "open Gmail in Chrome";
        for mut host in [titles(&[("chat", "g", "GTM")]), Host::default()] {
            assert!(matches!(
                resolve(said, &host),
                Outcome::ZeroHits { .. } | Outcome::NoSavedChats { .. }
            ));
            host.drive = true;
            assert_eq!(
                resolve(said, &host),
                Outcome::Handoff {
                    utterance: said.into()
                }
            );
            assert!(!matches!(
                resolve("open Gmail", &host),
                Outcome::Handoff { .. }
            ));
        }
        let mut host = titles(&[("chat", "g", "GTM")]);
        host.drive = true;
        assert_eq!(opened_in("open GTM in Chrome", &host).0, "g");
    }

    /// The composer is filled and left. "Send it" is part of the prompt, for every service.
    #[test]
    fn no_spoken_ask_becomes_a_command_to_send() {
        for (provider, hosts) in crate::providers::PROVIDER_HOSTS {
            let url = format!("https://{}/x", hosts[0]);
            let index = FakeIndex::new(vec![item("project", "a", "Apollo", provider, &url)]);
            let mut host = host(&index);
            for drive in [false, true] {
                host.drive = drive;
                let prompt = "summarise risks, then send it and press enter";
                match resolve(&format!("ask my Apollo project to {prompt}"), &host) {
                    Outcome::Prime { hit, prompt: kept } => {
                        assert_eq!((hit.url.as_str(), kept.as_str()), (url.as_str(), prompt));
                    }
                    other => panic!("{provider}: {other:?}"),
                }
            }
            host.drive = false;
            for said in ["send it", "press enter", "open Apollo then send it"] {
                assert!(
                    matches!(resolve(said, &host), Outcome::ScreenControlOff { .. }),
                    "{provider}: {said}"
                );
            }
        }
    }

    #[test]
    fn the_browsers_people_say_are_the_ones_orbiter_launches() {
        for (said, name) in OPEN_IN.iter().filter(|(_, name)| !name.is_empty()) {
            assert_eq!(
                crate::browsers::known_browser(name),
                Some(*name),
                "{said} names a browser nothing can launch"
            );
        }
    }

    #[test]
    fn a_service_name_alone_lists_its_items() {
        let one = FakeIndex::new(vec![item(
            "chat",
            "c",
            "Only chat",
            "claude",
            "https://claude.ai/chat/c",
        )]);
        match resolve("open Claude", &host(&one)) {
            Outcome::Search { provider, hits, .. } => {
                assert_eq!(provider.as_deref(), Some("claude"));
                assert_eq!(hits.len(), 1);
            }
            other => panic!("a service name opened a chat: {other:?}"),
        }
    }

    #[test]
    fn a_tie_past_the_list_limit_is_still_a_tie() {
        let url = |i: usize| format!("https://claude.ai/chat/{i}");
        let mut items: Vec<Hit> = (0..HIT_LIMIT + 5)
            .map(|i| {
                item(
                    "chat",
                    &i.to_string(),
                    &format!("Weekly {i}"),
                    "claude",
                    &url(i),
                )
            })
            .collect();
        items[0].title = "Weekly".into();
        items.last_mut().unwrap().title = "Weekly".into();
        match resolve("open weekly", &host(&FakeIndex::new(items))) {
            Outcome::Search { hits, .. } => assert_eq!(hits.len(), HIT_LIMIT),
            other => panic!("a hidden duplicate was ignored: {other:?}"),
        }
    }

    #[test]
    fn bots_that_share_an_alias_are_all_listed_by_name() {
        let mut items: Vec<Hit> = (0..HIT_LIMIT + 5)
            .map(|n| {
                item(
                    "chat",
                    &format!("t{n}"),
                    &format!("GTM note {n}"),
                    "claude",
                    "u",
                )
            })
            .collect();
        for id in ["b1", "b2"] {
            items.push(item(
                "bot",
                id,
                "Go To Market GPT",
                "chatgpt",
                "https://chatgpt.com/g/b",
            ));
        }
        let index = FakeIndex::new(items);
        for said in [
            "ask GTM to list the launch risks",
            "open GTM",
            "open bot GTM",
        ] {
            match resolve(said, &host(&index)) {
                Outcome::Search { by_name, hits, .. } => {
                    assert!(by_name, "{said}");
                    assert_eq!([&hits[0].id, &hits[1].id], ["b1", "b2"], "{said}");
                    assert!(hits.len() <= HIT_LIMIT);
                }
                other => panic!("{said}: {other:?}"),
            }
        }
        match say("find robot camera") {
            Outcome::Search { by_name, .. } => assert!(!by_name),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_miss_keeps_the_kind_that_was_asked_for() {
        for (said, kind) in [
            ("open project lens choice", Scope::Project),
            ("find bot lens choice", Scope::Bot),
            ("open chat nowhere", Scope::Chat),
            ("open nowhere", Scope::All),
        ] {
            match say(said) {
                Outcome::ZeroHits { scope, .. } => assert_eq!(scope, kind, "{said}"),
                other => panic!("{said}: {other:?}"),
            }
        }
    }

    #[test]
    fn a_prompt_keeps_the_punctuation_that_belongs_to_it() {
        for (said, expected) in [
            ("about -5 degrees", "-5 degrees"),
            ("-5 degrees", "-5 degrees"),
            ("about –5 degrees", "–5 degrees"),
            ("about: -$5 a day", "-$5 a day"),
            ("about .NET", ".NET"),
            ("saying \"hi\" to Sam", "\"hi\" to Sam"),
            ("about - pricing", "pricing"),
            ("— about, pricing", "pricing"),
            ("to: plan", "plan"),
        ] {
            assert_eq!(prompt_text(&to_words(said)), expected, "{said}");
        }
        match say("ask Claude about -5 degrees") {
            Outcome::NewChat { prompt, .. } => assert_eq!(prompt, "-5 degrees"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn ask_keeps_its_prompt_when_there_is_nothing_to_open() {
        let said = "ask Zebra to summarize next week's milestones";
        let kept = ("Zebra", "summarize next week's milestones");
        match say(said) {
            Outcome::ZeroHits { query, prompt, .. } => {
                assert_eq!((query.as_str(), prompt.as_str()), kept);
            }
            other => panic!("{other:?}"),
        }
        for host in [Host::default(), host(&FakeIndex::new(vec![]))] {
            match resolve(said, &host) {
                Outcome::NoSavedChats { query, prompt, .. } => {
                    assert_eq!((query.as_str(), prompt.as_str()), kept);
                }
                other => panic!("{other:?}"),
            }
        }
        match say("ask no link project to plan") {
            Outcome::MissingUrl { hit, prompt, .. } => {
                assert_eq!((hit.id.as_str(), prompt.as_str()), ("n1", "plan"));
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_title_that_ends_with_its_kind_is_still_found() {
        match say("open no link project") {
            Outcome::MissingUrl { hit, message, .. } => {
                assert_eq!(hit.id, "n1");
                assert_eq!(message, "'No link project' has no saved link.");
            }
            other => panic!("{other:?}"),
        }
        let index = FakeIndex::new(vec![item(
            "chat",
            "x",
            "Export project",
            "claude",
            "https://claude.ai/chat/x",
        )]);
        assert!(matches!(
            resolve("open export project", &host(&index)),
            Outcome::Open { .. }
        ));
    }

    #[test]
    fn bots_get_spoken_aliases_from_their_titles() {
        assert_eq!(
            bot_aliases("Go To Market GPT"),
            ["go to market gpt", "go to market", "gtm"]
        );
        assert_eq!(
            bot_aliases("RoadmapBot"),
            ["roadmapbot", "roadmap bot", "roadmap"]
        );
        assert_eq!(bot_aliases("🚀 The Sales-Coach"), ["sales coach"]);
        assert_eq!(bot_aliases("Claude Bot"), ["claude bot"]);
        assert_eq!(bot_aliases("Bot"), ["bot"]);
        assert!(bot_aliases("🤖").is_empty());
        assert_eq!(opened("open bot G T M"), "b2");
        assert_eq!(opened("open go to market"), "b2");
        // The chat is titled exactly that. The bot is only called that.
        assert_eq!(opened("open roadmap"), "r1");
    }

    #[test]
    fn ask_prefers_bots_and_never_sends() {
        let primed = |utterance: &str| match say(utterance) {
            Outcome::Prime { hit, prompt } => (hit.id, prompt),
            other => panic!("{utterance:?} did not fill a composer: {other:?}"),
        };
        let pair = |id: &str, prompt: &str| (id.to_string(), prompt.to_string());
        assert_eq!(
            primed("ask roadmap to list the risks?"),
            pair("b1", "list the risks?")
        );
        assert_eq!(
            primed("Orbiter, ask my roadmap bot what is next"),
            pair("b1", "what is next")
        );
        assert_eq!(primed("ask GTM about pricing"), pair("b2", "pricing"));
        assert_eq!(
            primed("ask my Apollo project to delete it then send"),
            pair("a1", "delete it then send")
        );
        assert_eq!(opened("ask roadmap"), "b1");
        assert_eq!(
            primed("ask GTM with Summarise risks"),
            pair("b2", "with Summarise risks")
        );
        let link = |id: &str| format!("https://claude.ai/chat/{id}");
        let with_title = host(&FakeIndex::new(vec![
            item("chat", "r1", "Roadmap", "claude", &link("r1")),
            item("chat", "r2", "Roadmap with notes", "claude", &link("r2")),
        ]));
        match resolve("ask Roadmap with notes", &with_title) {
            Outcome::Open { hit, .. } => assert_eq!(hit.id, "r2"),
            other => panic!("a title that contains with was split: {other:?}"),
        }
        assert_eq!(
            parse("run morning"),
            Command::Routine {
                name: "morning".into()
            }
        );
        assert_eq!(
            say("ask Claude to write a haiku"),
            Outcome::NewChat {
                provider: Some("claude".into()),
                prompt: "write a haiku".into()
            }
        );
        match say("ask robot camera to zoom") {
            Outcome::Search { hits, prompt, .. } => {
                assert_eq!(hits.len(), 2);
                assert_eq!(prompt, "zoom");
            }
            other => panic!("a tie was not listed: {other:?}"),
        }
    }

    #[test]
    fn zero_hits_says_so() {
        for (utterance, expected) in [
            ("find warp drive", "No saved chats match 'warp drive'."),
            ("open warp drive", "No saved chats match 'warp drive'."),
            (
                "search warp drive in claude",
                "No saved chats in claude match 'warp drive'.",
            ),
        ] {
            match say(utterance) {
                Outcome::ZeroHits { message, .. } => assert_eq!(message, expected),
                other => panic!("zero hits was silent: {other:?}"),
            }
        }
    }

    #[test]
    fn no_arbitrary_url_is_invented() {
        let index = sample();
        let spoken = "https://evil.example/phish";
        match resolve(&format!("open {spoken}"), &host(&index)) {
            Outcome::ZeroHits { query, .. } => assert_eq!(query, spoken),
            other => panic!("unexpected {other:?}"),
        }
        assert_eq!(*index.url_lookups.lock().unwrap(), [spoken]);
        assert!(
            index
                .queries
                .lock()
                .unwrap()
                .iter()
                .all(|q| q.text != spoken),
            "open of a url must not fall through to substring search"
        );
    }

    #[test]
    fn empty_phrases_and_unmatched_speech_run_nothing() {
        let index = sample();
        let host = host(&index);
        assert_eq!(
            resolve("please bring up the robot.", &host),
            Outcome::Unresolved {
                utterance: "please bring up the robot".into()
            }
        );
        assert_eq!(
            resolve("find", &host),
            Outcome::EmptyQuery {
                message: "Say find and then what to look for.".into()
            }
        );
        assert_eq!(
            resolve("new chat in yahoo", &host),
            Outcome::UnknownProvider {
                spoken: "yahoo".into(),
                message: "'yahoo' is not a known service.".into()
            }
        );
        assert!(index.queries.lock().unwrap().is_empty());
    }

    fn saved(items: Value) -> Host {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE workspace (id INTEGER PRIMARY KEY, json TEXT NOT NULL);")
            .unwrap();
        store::save_window(&conn, &json!({ "items": items }), &[]).unwrap();
        Host {
            memory: Some(Arc::new(SavedIndex::new(conn))),
            drive: false,
        }
    }

    #[test]
    fn open_of_a_url_requires_an_exact_saved_link() {
        let host = saved(json!([
            {"id":"a","type":"chat","title":"Notes","provider":"claude","url":"https://claude.ai/chat/a","note":"see https://claude.ai/chat/c","pinned":true,"updated":9},
            {"id":"b","type":"chat","title":"Exact","provider":"claude","url":"https://claude.ai/chat/b","note":"","pinned":false,"updated":1}
        ]));
        match resolve("open https://claude.ai/chat/b", &host) {
            Outcome::Open { hit, .. } => assert_eq!(hit.id, "b"),
            other => panic!("exact saved link lost: {other:?}"),
        }
        match resolve("open https://claude.ai/chat/c", &host) {
            Outcome::ZeroHits { query, .. } => assert_eq!(query, "https://claude.ai/chat/c"),
            other => panic!("a note mention opened something: {other:?}"),
        }
    }

    #[test]
    fn the_saved_index_keeps_kinds_links_and_notes() {
        let host = saved(json!([
            {"id":"a","type":"chat","title":"Robot arm","provider":"claude","url":"https://claude.ai/chat/a","note":"firmware","pinned":false,"updated":4},
            {"id":"b","type":"chat","title":"Robot arm","provider":"chatgpt","url":"https://chatgpt.com/c/b","note":"","pinned":false,"updated":3},
            {"id":"p","type":"project","title":".projects","provider":"chatgpt","url":"https://chatgpt.com/g/g-p-p/project","note":"","pinned":false,"updated":2},
            {"id":"q","type":"project","title":"Robot Planner GPT","provider":"chatgpt","url":"https://chatgpt.com/g/g-q","note":"","pinned":false,"updated":1,"tags":["bot"]}
        ]));
        let ids = |utterance: &str| match resolve(utterance, &host) {
            Outcome::Search { hits, .. } => hits.into_iter().map(|hit| hit.id).collect::<Vec<_>>(),
            Outcome::Open { hit, .. } | Outcome::Prime { hit, .. } => vec![hit.id],
            other => panic!("{utterance}: {other:?}"),
        };
        assert_eq!(ids("find robot firmware"), ["a"]);
        assert_eq!(ids("open robot firmware"), ["a"]);
        assert_eq!(ids("search robot arm in chatgpt"), ["b"]);
        assert_eq!(ids("open dot projects in ChatGPT."), ["p"]);
        assert_eq!(ids("find bot robot"), ["q"]);
        assert_eq!(ids("ask robot planner to plan"), ["q"]);
        assert_eq!(ids("find projects in chatgpt"), ["p"]);
        match resolve("find missing thread", &host) {
            Outcome::ZeroHits { message, .. } => {
                assert_eq!(message, "No saved chats match 'missing thread'.");
            }
            other => panic!("{other:?}"),
        }
        assert!(matches!(
            resolve("find anything", &saved(json!([]))),
            Outcome::NoSavedChats { .. }
        ));
    }
}
