---
issue: 338
title: "[N19] Drive: observe-act loop, risk classifier, sensitive targets, exclusions, then connect"
state: in-progress
opened: 2026-12-23
closed:
github: https://github.com/Anant/tekt.orbiter/issues/338
owner: github
arkitype: [03, 04]
prerequisites: []
---

# Drive: the observe-act loop, connected early as a preview

GitHub issue 338 is the request. It says "then connect". Rahul overrode that order so there is a
working demo on top of the launcher, switcher and tree reader from #353. This file covers that
early connection, and then the safety work that followed it.

## What

Settings already names a Guide & Drive model. The Drive Preview panel now takes a request and runs it:

1. Read the pinned window through the tree reader. Before an app is open, list the open apps.
2. Ask the model for the next step, and keep only the first acting line it returns.
3. Pass it through the review gate, resolve the live control, classify it, and ask here.
4. On approval, review and resolve it again, run it, and go back to 1. Twelve steps at most.

"Open Notepad" and "switch to Slack" need no model. They have one approval and send nothing.

`assist/drive/safety.rs` is the only place that holds exclusions, sensitive names and risk, with its
words in `safety/lists.rs`. The stage and the loop call the `Safety` trait.

## The safety work (2026-12-29)

The issue asks that "automatic steps only move and scroll". Principle 5 was decided after it, on
2026-12-25, and wins: routine clicks, keys and typing in the app the user named run after a countdown
with Cancel, and everything else asks.

- **Classifier.** A step counts down only on evidence: the control is in the tree, its role is known,
  its name is readable, and nothing in it is on a risk list. Send, delete, pay, install, close and
  sign in ask. So does anything unknown, which includes a name that is not plain ASCII, a button with
  no name, a chord that is not on the short allow-list, and running a file.
- **Screen text.** It cannot approve a step or add one. Text Drive wants to type that is on the
  screen and not in the user's request is `Copied`, and asks, saying where it came from.
- **Paste.** Always asks since 2026-12-31, for the reason in `issue.draft.drive-observe-macos-linux.md`.
- **Twice.** Every step is classified at planning, and a counted-down one is read and classified
  again right before it runs. If it is no longer routine, nothing is sent.
- **Exclusions.** The user's list holds for Drive, launch included, as well as for Guide. Kinds of app
  (bank, wallet, vault, authenticator, password, keychain) are excluded by the words in the name. A
  list that cannot be read stops Drive before it starts. It is checked again before every step, an
  approved one included, and before "open the provider in Chrome".
- **Stop.** The tray has it, and it holds while the app is still being looked up. During a countdown a key, a scroll or a click outside Orbiter takes over.

## Where it works

- **Windows**: the whole loop.
- **Linux on X11**: the whole loop, run there against real GTK windows.
- **macOS**: the whole loop, once Accessibility and Input Monitoring are on. Never run on a Mac.
- **Linux on Wayland**: opening apps only. A request that needs more is refused before anything is
  asked or sent.

`issue.draft.drive-observe-macos-linux.md` connected the last three.

## What this rules out

- **Running a plan of several steps.** The second step was chosen for a screen the first one changed.
- **Pinning whichever window appears next after a launch.** A notification would be driven instead.
  The window must match the app that was approved.
- **Focusing by name after approval.** Two windows can share a name. The approved window id is used.
- **Taking a target, a risk or a model from the webview.** It supplies the words of the request.
- **A default or fallback model id.** The one chosen in Settings must be in the provider's live list
  before the first request is sent. A provider without a list (a CLI, an OpenAI-compatible server,
  Ollama on another port) reports a missing model itself.
- **Counting a step down because nothing looked risky.** A missing word would then run a risky
  button. Not knowing is itself a reason to ask.
- **Asking the model how risky its own step is.** It has read the screen, so the screen could answer.
- **Dropping the approval for text copied from the screen.** It is how a page would get its own words
  typed somewhere else.
- **Starting with the built-in list when the user's cannot be read.** Drive would open the one app
  they excluded and nobody would see why.
- **Treating a click on Cancel or Now as taking over.** The hook asks which process owns the window
  under the pointer, and lets Orbiter's own through.
- **Undoing on Stop.** Drive cannot undo. The report names the steps that ran, and any that may have
  partly run. Every Stop keeps the drawer open for that report; Back is the way to leave it.
- **Sending in an AI chat, even with approval.** Principle 5. In Claude, ChatGPT, Grok, Gemini and
  Copilot, as apps or as pages, Drive scrolls, types, clicks into text fields and starts a new chat.
  Enter, Space, Send and suggestion chips are refused. A browser page whose address cannot be read is
  treated as a chat, so in a browser with a non-English interface Drive only types.
- **Asking for the last check before the slow part.** Finding an app or a window takes long enough to
  press Stop. The launcher and switcher ask once more right before the platform acts.
- **Matching a name that differs only by `+` or `#`.** Notepad never answers for Notepad++, even when
  nothing else is installed.
- **Trusting `open` on macOS.** It succeeds when it hands the request over. The switch counts once
  `lsappinfo` says the app is in front.
- **Tying the Escape hook to the microphone.** It is on while voice is on, or while a Drive approval
  is open, and off otherwise. Where nothing can observe keys outside Orbiter (Wayland, or macOS
  without Input Monitoring) the approval says so instead of promising it.
- **Rejecting negative positions in Drive.** A screen left of or above the primary one has them. Guide
  still refuses them, because a screenshot has no negative side.

## Bugs found on the way

- The launcher killed an app five seconds after opening it: the wait for a window doubled as a
  process timeout.
- The macOS switcher expected `lsappinfo` fields in an order and spelling it does not use, so a real
  list could come back empty. It now reads both spellings, and a test on macOS checks the live output.
- Both input adapters read `delete` as forward delete, and did not know `return` or `option`, the
  names the line parser produces for Backspace, Enter and Alt.
- The Windows wheel ran backwards.

## Still open in #338

- The pass on a real Windows desktop, below. The preview label stays until then.
- A hostile page can still influence what the model *proposes*, because it reads screen text, quoted
  and bounded. It cannot approve anything, and copied text asks.
- A stored exclusion list that is not a list stops Drive, but the next unrelated voice setting that is
  saved replaces it with an empty one. Only something other than Settings can store such a list.
- Names come from the app. A button that deletes and is called "Continue" counts down.
- Role names are matched in English. On a Windows in another language that translates them, every step
  asks: slower, not less safe.
- The word lists have met Windows apps and small GTK windows, not real macOS or Linux apps. A browser
  they do not name is not taken for one.
- An AI chat running inside a terminal. Drive sees a terminal, so Enter there is an approval that
  says the effect is unknown, not a refusal.

## How we know it is done

Tests cover the loop, the gate, the stage and the classifier with fakes. `tests/drive-stop.test.mjs`
runs the real App in Chrome against a pretend Tauri bridge. It tests a production build, not the Vite
dev server: there, a lazy import that fails while the page runs blanks the whole App. On CI a missing
Chrome fails it, because skipping had let Windows and macOS look tested. An ignored test opens and
switches a real app under Xvfb. The Windows loop has been type-checked, not run: it needs a pass on a
real desktop before the preview label is discussed: open Notepad and type a line; Stop halfway, once
from the panel and once from the tray; click in Notepad during a countdown, and on Now; add an app to
the list in Settings and ask Drive to open it.
