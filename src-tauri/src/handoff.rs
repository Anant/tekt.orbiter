//! Prompts typed in Find that Orbiter Link has not placed yet.
//!
//! The window opens the chat with a one-time id in the link's fragment. Orbiter Link sees that id
//! in the tab, claims the prompt on the paired loopback channel, types it, and says what happened.
//! The prompt itself is never in the link, and it is held in memory only: it is not saved work.

use crate::providers;
use serde::Serialize;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// The fragment name. `browser-extension/prime.js` reads the same one.
pub const MARK: &str = "orbiter-prime";
/// `PROMPT_LIMIT` in `browser-extension/prime.js`.
const PROMPT_LIMIT: usize = 4000;
/// A browser that was closed has to start first. The window withdraws the prompt before this, so
/// it is the backstop for a window that went away.
const TTL: Duration = Duration::from_secs(60);
const KEPT: usize = 8;
const REPORT_LIMIT: usize = 400;

struct Row {
    id: String,
    provider: String,
    url: String,
    /// Taken by the one claim that gets it.
    prompt: Option<String>,
    queued: Instant,
}

#[derive(Default)]
pub struct Handoffs(Mutex<Vec<Row>>);

#[derive(Debug, Serialize)]
pub struct Queued {
    pub id: String,
    /// The chat's link with the id in its fragment. This is what the browser opens.
    pub url: String,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Claimed {
    id: String,
    provider: String,
    url: String,
    prompt: String,
}

/// What Orbiter Link said, for the window's notice.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Placed {
    pub id: String,
    pub ok: bool,
    pub report: String,
}

impl Handoffs {
    fn live(&self, now: Instant) -> MutexGuard<'_, Vec<Row>> {
        let mut rows = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        rows.retain(|row| now.duration_since(row.queued) < TTL);
        rows
    }

    pub fn queue(
        &self,
        id: String,
        provider: &str,
        url: &str,
        prompt: &str,
        now: Instant,
    ) -> Result<Queued, String> {
        let prompt = prompt.trim();
        if prompt.is_empty() {
            return Err("There is no prompt to hand over.".into());
        }
        if prompt.chars().count() > PROMPT_LIMIT {
            return Err(format!(
                "Orbiter places at most {PROMPT_LIMIT} characters and does not shorten a prompt."
            ));
        }
        let mut link = providers::validate_chat_url(url, provider)?;
        link.set_fragment(None);
        let clean = link.to_string();
        link.set_fragment(Some(&format!("{MARK}={id}")));
        let mut rows = self.live(now);
        if rows.len() >= KEPT {
            rows.remove(0);
        }
        rows.push(Row {
            id: id.clone(),
            provider: provider.into(),
            url: clean,
            prompt: Some(prompt.into()),
            queued: now,
        });
        Ok(Queued {
            id,
            url: link.to_string(),
        })
    }

    /// Hands the prompt out once. A reloaded tab still carries the id and gets nothing.
    pub fn claim(&self, id: &str, now: Instant) -> Option<Claimed> {
        let mut rows = self.live(now);
        let row = rows.iter_mut().find(|row| row.id == id)?;
        Some(Claimed {
            prompt: row.prompt.take()?,
            id: row.id.clone(),
            provider: row.provider.clone(),
            url: row.url.clone(),
        })
    }

    /// Only a claimed prompt has a result, and it has one.
    pub fn report(&self, id: &str, ok: bool, report: &str, now: Instant) -> Option<Placed> {
        let mut rows = self.live(now);
        let at = rows
            .iter()
            .position(|row| row.id == id && row.prompt.is_none())?;
        rows.remove(at);
        Some(Placed {
            id: id.into(),
            ok,
            report: report.trim().chars().take(REPORT_LIMIT).collect(),
        })
    }

    /// The window has waited long enough. `waiting` means nobody asked for the prompt, and now
    /// nobody can. `claimed` means Orbiter Link has it. `gone` means the result already arrived.
    pub fn withdraw(&self, id: &str, now: Instant) -> &'static str {
        let mut rows = self.live(now);
        let Some(at) = rows.iter().position(|row| row.id == id) else {
            return "gone";
        };
        if rows[at].prompt.is_none() {
            return "claimed";
        }
        rows.remove(at);
        "waiting"
    }

    /// Forget pairing revokes the browser that would have claimed these.
    pub fn clear(&self) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHAT: &str = "https://claude.ai/chat/abc";

    fn queued(handoffs: &Handoffs, id: &str, now: Instant) -> Queued {
        handoffs
            .queue(id.into(), "claude", CHAT, " update > now ", now)
            .unwrap()
    }

    #[test]
    fn the_link_carries_the_id_and_never_the_prompt() {
        let handoffs = Handoffs::default();
        let now = Instant::now();
        let link = queued(&handoffs, "ph-1", now);
        assert_eq!(link.url, format!("{CHAT}#orbiter-prime=ph-1"));
        assert!(!link.url.contains("update"));
        let claimed = handoffs.claim("ph-1", now).unwrap();
        assert_eq!(claimed.prompt, "update > now");
        assert_eq!(claimed.url, CHAT);
        assert_eq!(claimed.provider, "claude");
    }

    #[test]
    fn a_prompt_is_claimed_once_and_reported_once() {
        let handoffs = Handoffs::default();
        let now = Instant::now();
        queued(&handoffs, "ph-1", now);
        assert_eq!(handoffs.report("ph-1", true, "early", now), None);
        assert!(handoffs.claim("ph-other", now).is_none());
        assert!(handoffs.claim("ph-1", now).is_some());
        assert!(handoffs.claim("ph-1", now).is_none());
        assert_eq!(handoffs.withdraw("ph-1", now), "claimed");
        let placed = handoffs.report("ph-1", true, " In the composer. ", now);
        assert_eq!(placed.unwrap().report, "In the composer.");
        assert_eq!(handoffs.report("ph-1", true, "again", now), None);
        assert_eq!(handoffs.withdraw("ph-1", now), "gone");
    }

    #[test]
    fn a_withdrawn_expired_or_forgotten_prompt_cannot_be_claimed() {
        let handoffs = Handoffs::default();
        let now = Instant::now();
        queued(&handoffs, "ph-1", now);
        assert_eq!(handoffs.withdraw("ph-1", now), "waiting");
        assert!(handoffs.claim("ph-1", now).is_none());
        queued(&handoffs, "ph-2", now);
        assert!(handoffs.claim("ph-2", now + TTL).is_none());
        queued(&handoffs, "ph-3", now);
        handoffs.clear();
        assert!(handoffs.claim("ph-3", now).is_none());
    }

    #[test]
    fn a_bad_link_or_prompt_queues_nothing() {
        let handoffs = Handoffs::default();
        let now = Instant::now();
        for (provider, url, prompt) in [
            ("claude", "https://evil.example/chat/abc", "hi"),
            ("chatgpt", CHAT, "hi"),
            ("claude", CHAT, "  "),
            ("claude", CHAT, &"x".repeat(PROMPT_LIMIT + 1)),
        ] {
            assert!(handoffs
                .queue("ph-1".into(), provider, url, prompt, now)
                .is_err());
        }
        assert!(handoffs.claim("ph-1", now).is_none());
    }
}
