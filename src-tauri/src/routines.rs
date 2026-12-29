//! Saved prompts and spoken routines (#344).
//!
//! The person's own words, kept in `routines.json` beside the index. Not in the workspace
//! document: the window and the companion service already share that, and a writer that has
//! not seen a field must not drop it. A missing file is an empty book. A file that is not
//! this shape is reported and left unchanged.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const FILE_NAME: &str = "routines.json";
pub const MAX_PROMPTS: usize = 50;
pub const MAX_ROUTINES: usize = 50;
pub const MAX_STEPS: usize = 20;
pub const MAX_NAME: usize = 80;
pub const MAX_TEXT: usize = 4000;
pub const MAX_STEP: usize = 500;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Book {
    #[serde(default = "one")]
    pub version: u32,
    #[serde(default)]
    pub prompts: Vec<Prompt>,
    #[serde(default)]
    pub routines: Vec<Routine>,
}

fn one() -> u32 {
    1
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Prompt {
    pub id: String,
    pub name: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Routine {
    pub id: String,
    pub name: String,
    pub steps: Vec<String>,
}

/// Fields a prompt may name. A hit carries no note, so the window fills `{note}` from the row.
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Clone, Debug, Default)]
pub struct Fill {
    pub title: String,
    pub url: String,
    pub provider: String,
    pub note: String,
}

pub fn book_path(db_path: &Path) -> PathBuf {
    db_path.parent().unwrap_or(db_path).join(FILE_NAME)
}

pub fn load(path: &Path) -> Result<Book, String> {
    if !path.exists() {
        return Ok(Book {
            version: 1,
            ..Book::default()
        });
    }
    let raw =
        fs::read_to_string(path).map_err(|e| format!("Could not read {}: {e}", path.display()))?;
    let book: Book = serde_json::from_str(&raw).map_err(|e| {
        format!(
            "{} is not a saved-prompts file Orbiter can read: {e}. The file was left unchanged.",
            path.display()
        )
    })?;
    sanitize(book).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn save(path: &Path, book: Book) -> Result<Book, String> {
    // A file that cannot be read is left alone. Overwriting it would drop recoverable prompts.
    if path.exists() {
        load(path)?;
    }
    let book = sanitize(book)?;
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("Could not write {}: {e}", path.display()))?;
    }
    let json = serde_json::to_string_pretty(&book)
        .map_err(|e| format!("Could not write {}: {e}", path.display()))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json + "\n").map_err(|e| format!("Could not write {}: {e}", path.display()))?;
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("Could not write {}: {e}", path.display())
    })?;
    Ok(book)
}

pub fn sanitize(mut book: Book) -> Result<Book, String> {
    book.version = 1;
    if book.prompts.len() > MAX_PROMPTS {
        return Err(format!("At most {MAX_PROMPTS} saved prompts."));
    }
    if book.routines.len() > MAX_ROUTINES {
        return Err(format!("At most {MAX_ROUTINES} routines."));
    }
    let mut prompt_names = Vec::new();
    for prompt in &mut book.prompts {
        prompt.id = kept_id(&prompt.id)?;
        prompt.name = kept_name(&prompt.name, "prompt")?;
        prompt.text = kept_text(&prompt.text, MAX_TEXT, "A prompt")?;
        if prompt_names
            .iter()
            .any(|name: &String| name.eq_ignore_ascii_case(&prompt.name))
        {
            return Err(format!("Two prompts are named {}.", prompt.name));
        }
        prompt_names.push(prompt.name.clone());
    }
    let mut routine_names = Vec::new();
    for routine in &mut book.routines {
        routine.id = kept_id(&routine.id)?;
        routine.name = kept_name(&routine.name, "routine")?;
        if routine.steps.len() > MAX_STEPS {
            return Err(format!(
                "Routine {} has more than {MAX_STEPS} steps.",
                routine.name
            ));
        }
        if routine.steps.is_empty() {
            return Err(format!("Routine {} has no steps.", routine.name));
        }
        let mut steps = Vec::new();
        for step in &routine.steps {
            steps.push(kept_text(step, MAX_STEP, "A routine step")?);
        }
        routine.steps = steps;
        if routine_names
            .iter()
            .any(|name: &String| name.eq_ignore_ascii_case(&routine.name))
        {
            return Err(format!("Two routines are named {}.", routine.name));
        }
        routine_names.push(routine.name.clone());
    }
    Ok(book)
}

fn kept_id(id: &str) -> Result<String, String> {
    let id = id.trim();
    if id.is_empty() || id.len() > 80 || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    {
        return Err("A saved prompt or routine needs an id of letters, digits or hyphens.".into());
    }
    Ok(id.to_string())
}

fn kept_name(name: &str, kind: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(format!("Give this {kind} a name."));
    }
    if name.len() > MAX_NAME {
        return Err(format!("A {kind} name is at most {MAX_NAME} characters."));
    }
    if name.chars().any(|c| c.is_control()) {
        return Err(format!("A {kind} name cannot contain control characters."));
    }
    Ok(name.to_string())
}

fn kept_text(text: &str, max: usize, what: &str) -> Result<String, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err(format!("{what} cannot be empty."));
    }
    if text.len() > max {
        return Err(format!("{what} is at most {max} characters."));
    }
    Ok(text.to_string())
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn find_prompt<'a>(book: &'a Book, name: &str) -> Result<&'a Prompt, String> {
    named(&book.prompts, name, "prompt", |prompt| prompt.name.as_str())
}

pub fn find_routine<'a>(book: &'a Book, name: &str) -> Result<&'a Routine, String> {
    named(&book.routines, name, "routine", |routine| {
        routine.name.as_str()
    })
}

fn named<'a, T>(
    rows: &'a [T],
    name: &str,
    kind: &str,
    label: impl Fn(&T) -> &str,
) -> Result<&'a T, String> {
    let want = name.trim();
    if want.is_empty() {
        return Err(format!("Say the {kind} name."));
    }
    let hits: Vec<&T> = rows
        .iter()
        .filter(|row| label(row).eq_ignore_ascii_case(want))
        .collect();
    match hits.as_slice() {
        [one] => Ok(*one),
        [] => Err(format!("No saved {kind} named {want}.")),
        _ => Err(format!("Several saved {kind}s are named {want}.")),
    }
}

/// `{title}` `{url}` `{provider}` `{note}`. Any other braces stay as written.
#[cfg_attr(not(test), allow(dead_code))]
pub fn fill_prompt(text: &str, fill: &Fill) -> String {
    text.replace("{title}", &fill.title)
        .replace("{url}", &fill.url)
        .replace("{provider}", &fill.provider)
        .replace("{note}", &fill.note)
}

/// `with Summarise risks` names a saved prompt. Anything else is the person's own words.
#[cfg_attr(not(test), allow(dead_code))]
pub fn with_prompt_name(prompt: &str) -> Option<&str> {
    let text = prompt.trim();
    let rest = text
        .get(..5)
        .filter(|head| head.eq_ignore_ascii_case("with "))
        .map(|_| text[5..].trim())?;
    (!rest.is_empty()).then_some(rest)
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn expand_prompt(prompt: &str, book: &Book, fill: &Fill) -> Result<String, String> {
    match with_prompt_name(prompt) {
        Some(name) => match find_prompt(book, name) {
            Ok(saved) => Ok(fill_prompt(&saved.text, fill)),
            // No prompt of that name: the words were the prompt, including "with".
            Err(_) => Ok(fill_prompt(prompt, fill)),
        },
        None => Ok(fill_prompt(prompt, fill)),
    }
}

/// What a routine step is allowed to do next. The runner uses this so a test can hold the gates
/// without a window.
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StepGate {
    Continue,
    Stop { message: String },
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn gate_after_search(hits: usize, remaining: usize) -> StepGate {
    if hits == 1 {
        StepGate::Continue
    } else if hits == 0 {
        StepGate::Stop {
            message: remaining_line("Nothing saved matched that step.", remaining),
        }
    } else {
        StepGate::Stop {
            message: remaining_line(
                "Several saved items match. Choose one. Remaining steps were not run.",
                remaining,
            ),
        }
    }
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn remaining_line(said: &str, remaining: usize) -> String {
    if remaining == 0 {
        said.to_string()
    } else {
        format!(
            "{said} {remaining} later step{} not run.",
            if remaining == 1 { "" } else { "s were" }
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prompt(name: &str, text: &str) -> Prompt {
        Prompt {
            id: format!("p-{}", name.replace(' ', "-")),
            name: name.into(),
            text: text.into(),
        }
    }

    #[test]
    fn a_missing_file_is_an_empty_book() {
        let dir = tempfile::tempdir().unwrap();
        let book = load(&dir.path().join(FILE_NAME)).unwrap();
        assert!(book.prompts.is_empty());
        assert!(book.routines.is_empty());
    }

    #[test]
    fn a_saved_book_round_trips_as_readable_json() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE_NAME);
        let saved = save(
            &path,
            Book {
                version: 1,
                prompts: vec![prompt("Summarise risks", "Summarise the risks in {title}.")],
                routines: vec![Routine {
                    id: "r-morning".into(),
                    name: "morning".into(),
                    steps: vec!["open my GTM chat".into()],
                }],
            },
        )
        .unwrap();
        let raw = fs::read_to_string(&path).unwrap();
        assert!(raw.contains('\n'));
        assert!(raw.contains("Summarise risks"));
        assert_eq!(load(&path).unwrap(), saved);
    }

    #[test]
    fn save_refuses_to_replace_an_unreadable_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE_NAME);
        fs::write(&path, "{nope").unwrap();
        let error = save(
            &path,
            Book {
                version: 1,
                prompts: vec![prompt("Risks", "one")],
                routines: vec![],
            },
        )
        .unwrap_err();
        assert!(error.contains("left unchanged"), "{error}");
        assert_eq!(fs::read_to_string(&path).unwrap(), "{nope");
    }

    #[test]
    fn a_corrupt_file_is_reported_and_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE_NAME);
        fs::write(&path, "{nope").unwrap();
        let error = load(&path).unwrap_err();
        assert!(error.contains("left unchanged"), "{error}");
        assert_eq!(fs::read_to_string(&path).unwrap(), "{nope");
    }

    #[test]
    fn two_prompts_cannot_share_a_name() {
        let error = sanitize(Book {
            version: 1,
            prompts: vec![prompt("Risks", "one"), prompt("risks", "two")],
            routines: vec![],
        })
        .unwrap_err();
        assert!(error.contains("Two prompts"), "{error}");
    }

    #[test]
    fn fill_replaces_only_the_named_variables() {
        let filled = fill_prompt(
            "Read {title} at {url} ({provider}): {note}. Keep {other}.",
            &Fill {
                title: "GTM".into(),
                url: "https://claude.ai/chat/1".into(),
                provider: "claude".into(),
                note: "pricing".into(),
            },
        );
        assert_eq!(
            filled,
            "Read GTM at https://claude.ai/chat/1 (claude): pricing. Keep {other}."
        );
    }

    #[test]
    fn with_a_saved_name_expands_and_unknown_with_stays() {
        let book = Book {
            version: 1,
            prompts: vec![prompt("Summarise risks", "Risks in {title}")],
            routines: vec![],
        };
        let fill = Fill {
            title: "GTM".into(),
            ..Fill::default()
        };
        assert_eq!(
            expand_prompt("with Summarise risks", &book, &fill).unwrap(),
            "Risks in GTM"
        );
        assert_eq!(
            expand_prompt("with care", &book, &fill).unwrap(),
            "with care"
        );
    }

    #[test]
    fn several_matches_stop_the_routine() {
        assert_eq!(gate_after_search(1, 2), StepGate::Continue);
        match gate_after_search(2, 2) {
            StepGate::Stop { message } => {
                assert!(message.contains("Several saved items"), "{message}");
                assert!(message.contains("2 later steps"), "{message}");
            }
            other => panic!("{other:?}"),
        }
    }
}
