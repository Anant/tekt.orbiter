---
issue: 11
title: Send a prompt to a found chat — prime the composer, never submit
state: in-progress
opened: 2026-10-23
closed:
github: https://github.com/Anant/tekt.orbiter/issues/11
owner: file
arkitype: [03, 04]
prerequisites: []
---

# Prime a chat from Orbit

## What

From a found entry in Orbit, open that conversation with a prompt already typed into its composer.
Orbit does not press send.

```yaml
new_chat:
  how: a URL parameter — claude.ai/new?q=... and chatgpt.com/?q=...
  cost: nothing; no extension involved
  status: unverified here, undocumented upstream. One manual click settles each.
existing_thread:
  how: >
    the extension opens or focuses the tab, waits for the composer, and inserts the text. Both
    composers are contenteditable rich-text editors, so this is an input event the editor accepts,
    not setting .value.
  already_in_place: host permissions for both sites, the `scripting` permission, and background.js
                    already opens a provider tab inactive and closes it again for the import fallback
ui: >
  in Find, the row you have landed on takes the prompt inline — Ctrl+K, type to find the chat,
  then `>` and the text. No modal.
```

## Why it matters

It turns Orbit from a bookmark list into somewhere you start work. The tab opens **inactive**, so
the answer is waiting when you switch to it — "queue a question at a chat and come back" is the
actual feature.

## Ruled out

**Submitting.** Decided 2026-10-23: *"lets not prime the chat directly from the widget and hit run,
maybe if it primes it and stays put that could be useful."* See knowledge principle 5 for the
reasoning — quota, the wrong window, and the fact that the send control is the most redesign-prone
part of the page. This also makes the feature *navigation* rather than automation, with the same
mental model for a new chat and an existing one.

**Doing it without a browser.** That means calling model APIs, which means API keys and a bill.
Knowledge principle 1.

**Grok `?q=`.** Several 2026 checks found `https://grok.com/?q=` sends the prompt on load. That is
submitting, so the parameter is not attached. Gemini ignores `?q=` and `?prompt=`. Copilot's `?q=`
was removed. Those three open without a prompt in the link, and the notice says which.

**A second selector.** Each provider that can be typed into has one composer selector. A miss, or
two matches, is a report. Trying the next element would be a guess, and the send button is the
element most likely to be guessed.

**Clobbering a draft, and typing while the setting is off.** An existing composer that already has
text is left alone. In-thread typing stays off until the person turns it on.

**Storing the prompt.** The text stays in the Find box and, for a new Claude or ChatGPT chat, in
the link the browser opens. It is not written into the workspace.

## Decided 2026-12-13

Rahul, on the three open questions:

1. **Yes — prefill a new Claude chat with `?q=`** (`https://claude.ai/new?q=`). Claude has been
   seen to fill and wait. If the composer is empty, the notice says Claude ignored `q`.
   ChatGPT was included in the same yes. It is not used: a signed-out ChatGPT session has been
   seen to send `?q=` on load, Orbiter cannot see that session before the page opens, and a
   notice after the fact cannot undo the send. ChatGPT is typed into only when in-thread typing
   is on, the same as Grok. No other provider gets `q`.
2. **Yes, as an option — the extension may type into an open composer.** The setting is
   **Type into an open chat**, under Settings → Behavior, **off** by default. The off state and
   the on state are both written on the switch. It never presses Enter. Orbiter Link does the
   typing, because only the extension can reach the page. The desktop Find box opens the chat and
   hands the prompt to Orbiter Link
   ([#354](issue.0354.desktop-find-prompt-handoff.md)). It used to tell the person to repeat the
   query in Orbiter Link, which left them nowhere.
3. **No provider is skipped silently.** Claude, ChatGPT, Grok, and Gemini each have one composer
   selector for in-thread typing. Copilot, Codex, and Claude Code report that they have no safe
   composer. A new Grok, Gemini, or Copilot chat says why `q` was not used.

## Two rules that make it tolerable

- **Degrade, never guess.** If the composer cannot be found after a redesign, do not click
  something else — report it. "It's typed, press Enter" is a fine failure.
- **Never clobber a draft.** If the composer already has text, stop.

## Done when

A prompt typed in Find lands in the right composer, unsent, in a tab that was already open and in
one that was not; a new Claude or ChatGPT chat opens with `?q=` and does not send; a provider that
cannot take the prompt says so; and a deliberately wrong selector reports rather than acts.

The selector and draft cases are unit-tested. A live pass on each provider is still Rahul's to
confirm — the composers and `?q=` are undocumented and move.
