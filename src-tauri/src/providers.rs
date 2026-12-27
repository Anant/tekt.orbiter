//! Official provider hosts. Mirrors `src/providers.mjs`; native code validates again before opening.

pub const OFFICIAL_HOSTS: &[&str] = &[
    "claude.ai",
    "chatgpt.com",
    "grok.com",
    "gemini.google.com",
    "copilot.microsoft.com",
    "copilot.com",
    "m365.cloud.microsoft",
];

pub fn validate_official_url(raw: &str) -> Result<url::Url, String> {
    let parsed = url::Url::parse(raw).map_err(|_| "Invalid URL".to_string())?;
    let host = parsed.host_str().unwrap_or_default();
    if parsed.scheme() != "https"
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.port().is_some()
        || !OFFICIAL_HOSTS.contains(&host)
    {
        return Err("Only official HTTPS service links can be opened.".into());
    }
    Ok(parsed)
}

/// Provider ids and the hosts their conversation links may use. Mirrors the `hosts` map in `src/providers.mjs`.
pub const PROVIDER_HOSTS: &[(&str, &[&str])] = &[
    ("claude", &["claude.ai"]),
    ("chatgpt", &["chatgpt.com"]),
    ("codex", &["chatgpt.com"]),
    ("claude-code", &["claude.ai"]),
    ("grok", &["grok.com"]),
    ("gemini", &["gemini.google.com"]),
    (
        "copilot",
        &[
            "copilot.microsoft.com",
            "copilot.com",
            "m365.cloud.microsoft",
        ],
    ),
];

/// Launcher apps, in the same order as `LAUNCH_IDS` in `src/providers.mjs`.
const LAUNCH_IDS: &[&str] = &["claude", "chatgpt", "grok", "gemini", "copilot"];

/// "claude, chatgpt, and grok" — the services a rejection can name.
pub fn known_services() -> String {
    let ids: Vec<&str> = PROVIDER_HOSTS.iter().map(|(id, _)| *id).collect();
    match ids.split_last() {
        None => String::new(),
        Some((last, [])) => (*last).to_string(),
        Some((last, rest)) => format!("{}, and {last}", rest.join(", ")),
    }
}

/// A conversation link must be official *and* belong to the service it claims.
pub fn validate_chat_url(raw: &str, provider: &str) -> Result<url::Url, String> {
    let hosts = PROVIDER_HOSTS
        .iter()
        .find(|(id, _)| *id == provider)
        .map(|(_, hosts)| *hosts)
        .ok_or_else(|| "Unknown service.".to_string())?;
    let parsed = validate_official_url(raw)?;
    if !hosts.contains(&parsed.host_str().unwrap_or_default()) {
        return Err("That link does not belong to the service it names.".into());
    }
    Ok(parsed)
}

/// Which launcher apps are on. Mirrors `appSettings` in `src/providers.mjs`.
///
/// An older workspace has no `apps` object: Claude, ChatGPT, and Grok all stay on. The old
/// Show Grok flag only hid the launcher, so it is not read as an off switch. A provider this
/// build adds also stays on when the saved object does not name it. A save that turned every
/// app off is repaired to Claude.
pub fn launch_apps(settings: &serde_json::Value) -> serde_json::Value {
    let stored = settings.get("apps").filter(|value| value.is_object());
    let mut apps = serde_json::Map::new();
    for id in LAUNCH_IDS {
        let on = match stored {
            Some(map) => map
                .get(*id)
                .and_then(|value| value.as_bool())
                .unwrap_or(true),
            None => true,
        };
        apps.insert((*id).to_string(), serde_json::Value::Bool(on));
    }
    if LAUNCH_IDS
        .iter()
        .all(|id| apps[*id].as_bool() == Some(false))
    {
        apps.insert("claude".to_string(), serde_json::Value::Bool(true));
    }
    let requested = settings
        .get("defaultApp")
        .and_then(|value| value.as_str())
        .unwrap_or("");
    let default_app = if LAUNCH_IDS.contains(&requested) && apps[requested].as_bool() == Some(true)
    {
        requested
    } else {
        ""
    };
    let insert_draft = settings
        .get("insertDraft")
        .and_then(|value| value.as_bool())
        .unwrap_or(false);
    serde_json::json!({
        "apps": apps,
        "defaultApp": default_app,
        "insertDraft": insert_draft,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_official_links() {
        for url in [
            "https://claude.ai/new",
            "https://chatgpt.com/codex",
            "https://grok.com/",
            "https://gemini.google.com/app",
            "https://copilot.microsoft.com/",
            "https://copilot.com/",
            "https://claude.ai/code",
        ] {
            assert!(validate_official_url(url).is_ok(), "{url}");
        }
    }

    #[test]
    fn rejects_hostile_links() {
        for url in [
            "javascript:alert(1)",
            "http://claude.ai/chat/1",
            "https://claude.ai.evil.com/",
            "https://evil.com/?claude.ai",
            "https://user:pass@claude.ai/chat/1",
            "https://claude.ai:8443/chat/1",
            "file:///etc/passwd",
            "file:///C:/Windows",
        ] {
            assert!(validate_official_url(url).is_err(), "{url}");
        }
    }

    #[test]
    fn chat_links_must_match_their_service() {
        assert!(validate_chat_url("https://claude.ai/chat/abc", "claude").is_ok());
        assert!(validate_chat_url("https://chatgpt.com/c/abc", "chatgpt").is_ok());
        assert!(validate_chat_url("https://chatgpt.com/codex/abc", "codex").is_ok());
        // Official, but the wrong service for the link.
        assert!(validate_chat_url("https://claude.ai/chat/abc", "chatgpt").is_err());
        assert!(validate_chat_url("https://grok.com/c/abc", "claude").is_err());
        assert!(validate_chat_url("https://gemini.google.com/app/c_abc", "gemini").is_ok());
        assert!(validate_chat_url("https://gemini.google.com/gem/abc", "gemini").is_ok());
        assert!(validate_chat_url("https://gemini.google.com/app/c_abc", "claude").is_err());
        assert!(validate_chat_url("https://copilot.microsoft.com/chats/abc", "copilot").is_ok());
        assert!(validate_chat_url("https://copilot.com/chat/conversation/abc", "copilot").is_ok());
        assert!(validate_chat_url(
            "https://m365.cloud.microsoft/chat/conversation/abc",
            "copilot"
        )
        .is_ok());
        assert!(validate_chat_url("https://copilot.microsoft.com/chats/abc", "gemini").is_err());
        assert!(validate_chat_url("https://copilot.com/chat/conversation/abc", "gemini").is_err());
        // Unknown provider ids and hostile links stay rejected.
        assert!(validate_chat_url("https://claude.ai/chat/abc", "pirate").is_err());
        assert!(validate_chat_url("http://claude.ai/chat/abc", "claude").is_err());
    }

    #[test]
    fn launch_apps_follow_the_saved_choice_and_keep_one_on() {
        let fresh = launch_apps(&serde_json::json!({}));
        assert_eq!(fresh["apps"]["claude"], true);
        assert_eq!(fresh["insertDraft"], false);
        let typing = launch_apps(&serde_json::json!({ "insertDraft": true }));
        assert_eq!(typing["insertDraft"], true);
        assert_eq!(fresh["apps"]["chatgpt"], true);
        assert_eq!(fresh["apps"]["grok"], true);
        assert_eq!(fresh["apps"]["gemini"], true);
        assert_eq!(fresh["apps"]["copilot"], true);
        assert_eq!(fresh["defaultApp"], "");

        // The old Show Grok flag does not hide Grok once the app list is the control.
        let legacy = launch_apps(&serde_json::json!({ "grok": false }));
        assert_eq!(legacy["apps"]["grok"], true);
        let hidden = launch_apps(&serde_json::json!({
            "apps": { "claude": true, "chatgpt": true, "grok": false }
        }));
        assert_eq!(hidden["apps"]["grok"], false);
        // A save from before Gemini and Copilot does not name them, so they stay on.
        assert_eq!(hidden["apps"]["gemini"], true);
        assert_eq!(hidden["apps"]["copilot"], true);

        let repaired = launch_apps(&serde_json::json!({
            "apps": { "claude": false, "chatgpt": false, "grok": false, "gemini": false, "copilot": false }
        }));
        assert_eq!(repaired["apps"]["claude"], true);
        assert_eq!(repaired["apps"]["chatgpt"], false);
        assert_eq!(repaired["apps"]["gemini"], false);
        assert_eq!(repaired["apps"]["copilot"], false);

        let cleared = launch_apps(&serde_json::json!({
            "apps": { "claude": true, "chatgpt": false, "grok": true },
            "defaultApp": "chatgpt"
        }));
        assert_eq!(cleared["defaultApp"], "");

        let kept = launch_apps(&serde_json::json!({
            "apps": { "claude": false, "chatgpt": true, "grok": false },
            "defaultApp": "chatgpt"
        }));
        assert_eq!(kept["apps"]["claude"], false);
        assert_eq!(kept["defaultApp"], "chatgpt");
    }
}
