---
issue: draft
title: Route any spoken or typed request for an app to Drive
state: in-progress
opened: 2026-12-25
closed:
github:
owner: file
arkitype: [03, 04]
prerequisites: [issue.0338.drive-observe-act-preview.md]
---

# Route any spoken or typed request for an app to Drive

Lane 1 of three. Lane 2 is the Drive engine, lane 3 the Windows app catalog and capture. They merge
in the order 3, 2, 1.

## What was wrong

"Open <app> to <task>" was typed into the focused field when dictation was on, and searched for among
saved chats when it was off. No voice path asked the launcher. Two refusals said that Orbiter cannot
run other apps, which stopped being true with #338.

## What

- `voice/os_intent.rs` holds the rule: the whole utterance is "open/launch/start <app>", with or
  without "to/and/then <task>", or "switch to/focus <app>". The app has to be installed or open.
- It runs before dictation, before the window gets addressed speech, and first in `voice_run`.
- Other phrasing ("use <app> to <task>") goes to the intent model, if one is chosen and confirmed.
  It can now answer `launch_app`, `drive_app` or `switch_app`.
- Both end in the existing `drive_start`. The panel shows the request running, with its Stop, and
  the report or refusal the Start Drive button would have got.

## What this rules out

- **A list of app names.** The launcher and switcher say what exists. A test checks the file.
- **Taking a saved name.** An exact saved title wins, for the rule and for the model.
- **The launcher's prefix matching, here.** It is right once an app was asked for. Before that,
  "focus right now" would match an app called R. A name is whole words of the app's name, and in
  dictation "the" needs all of them, because a wrong yes loses what the user dictated.
- **Sending dictation to the model.** With dictation on it hears only speech addressed to Orbiter,
  and only when no saved item matches. The list of installed apps is never sent.
- **Trusting the model's app name.** One this computer does not have, or no task for `drive_app`,
  leaves the words where they went before.
- **Starting Drive after a stop.** The voice session has to end cleanly before Drive takes over.
- **Changing approvals.** What Drive asks before it acts is lane 2's.

## Known limits

- A request goes to Drive as it was said. "Bring up <app>" is understood by the intent model, but Drive
  only opens without a model of its own when the words are "open", "launch", "start" or "switch to".
  Otherwise it needs the Guide & Drive model.
- Store apps resolve once lane 3 lists them.

## How we know it is done

Tests cover the rule, the matching, the model's answers and the order of the seam with fakes, and
`tests/drive-stop.test.mjs` covers the panel in Chrome. Nothing here ran on Windows. By hand there:
with dictation on and off, "open <app> and <task>" for two different apps, "switch to <app>", a
sentence that only starts with "start the", a saved chat named like an app, and Esc-Esc while
recognition is still working.

## Where it stands (2026-12-26)

Merged to `dev` in #387, reconciled with #342: an installed app goes straight to Drive, and an
`open` that names nothing saved goes back to the window for its Drive panel. Review fixes went in
with it: a Stop pressed before Drive has a session is kept for it, "open Notepad, please" stays
model-free, and "Roadmap in Claude" counts as saved the way the window searches it. The hand check
on Windows above has not been done.
