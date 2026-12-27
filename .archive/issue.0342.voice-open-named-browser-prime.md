---
issue: 342
title: "[N23] Voice: open a saved item in a named browser, and prime a chat"
state: done
opened: 2026-12-22
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/342
owner: github
arkitype: [03, 04]
prerequisites: [331, 354]
---

# Open in a named browser, and prime a chat, by voice

The GitHub issue is the request. This file is the reading used while building it.

## What was built

```yaml
grammar:   "open <item> in|using|with <browser>", at the end only, from the fixed list OPEN_IN.
           voice/intent.rs and voice-routing.mjs, held together by tests/fixtures/voice-grammar.json
browser:   the named one, else the one Link recorded for the item, else the default-browser settings
missing:   open_in_browser falls back to the system default, and the notice says which one was missing
several:   all are listed and none opens. A named browser and a spoken prompt wait for the choice
ask:       opens the item and goes through the #354 handoff. The composer is filled and left
```

- **No voice path sends.** `tests/voice-no-submit.test.mjs` runs every provider in
  `providers/registry.js` through open, named-browser open, ask and new chat, on a page that records
  clicks, submits and keys. A provider with no row there fails the suite.
- Titles that differ only by punctuation or an article sound the same, so they count as a tie.
- `landedOn` told ChatGPT projects apart by the last part of the path, which is `/project` for all
  of them. It now compares the project id, so a prompt cannot land in another project.

## Decisions

- "open Gmail in Chrome" and "open my GTM chat in Chrome" are the same sentence. The index decides:
  a saved item opens. With no match, Drive gets it only while its panel is open, and otherwise it
  is a miss like any other.
- "open Claude in Chrome" and "open Chrome" name no saved item, so they stay with Drive.
- A saved title that ends in a browser ("Memory leak in Chrome") is that title when it was said
  whole. If "Memory leak" is saved too, both are listed.
- An exact title still wins over longer ones that contain it (#331).

## Ruled out

- **Refusing to open when the browser is missing.** The person asked for the chat. It opens, and the
  notice says it is not in the browser they named.
- **A browser on `ask`.** "ask Apollo to test it in Chrome" is a prompt. `ask` uses the recorded one.
- **Guessing a browser that is not on the list.** "in Netscape" stays part of the title.
- **Saying which profile.** Link records none, so none can be used.
- **Typing with the setting off.** "Type into an open chat" decides, as it does for a typed prompt.
  The chat opens, the prompt stays on screen, and the notice says how to turn it on.
- **Named browsers over Orbiter Link's own intent route.** Whichever browser claims that command
  opens it, so a named one is refused rather than ignored.

## Not verified

The composers were exercised in a test page, not in a signed-in account at each provider.

## Done when

The PR merges to `dev` with the acceptance tests green on both suites.
