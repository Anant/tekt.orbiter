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
early connection. The issue stays open for the safety work.

## What

Settings already names a Guide & Drive model. The Drive Preview panel now takes a request and runs it:

1. Read the pinned window through the tree reader. Before an app is open, list the open apps.
2. Ask the model for the next step, and keep only the first acting line it returns.
3. Pass it through the review gate, resolve the live control, classify it, and ask here.
4. On approval, review and resolve it again, run it, and go back to 1. Twelve steps at most.

"Open Notepad" and "switch to Slack" need no model. They have one approval and send nothing.

`assist/drive/safety.rs` is the only place that holds exclusions, sensitive names and risk. The
stage and the loop call the `Safety` trait. The full classifier replaces `PreviewSafety` and nothing
else has to move.

## Where it works

- **Windows**: the whole loop.
- **Linux on X11, macOS**: opening and switching apps only. There is no tree reader there, so a
  request that needs one is refused before anything is asked or sent.

## What this rules out

- **Running a plan of several steps.** The second step was chosen for a screen the first one changed.
- **Pinning whichever window appears next after a launch.** A notification would be driven instead.
  The window must match the app that was approved.
- **Focusing by name after approval.** Two windows can share a name. The approved window id is used.
- **Taking a target, a risk or a model from the webview.** It supplies the words of the request.
- **A default or fallback model id.** The one chosen in Settings must be in the provider's live list
  before the first request is sent. A provider without a list (a CLI, an OpenAI-compatible server,
  Ollama on another port) reports a missing model itself.
- **Letting the classifier wave a step through.** It only raises risk. Only pointer moves and scrolls
  over a control with no risky name count down; every click, key and typed text is approved by hand.
- **Undoing on Stop.** Drive cannot undo. The report names the steps that ran, and any that may have
  partly run.

## Bugs found on the way

- The launcher killed an app five seconds after opening it: the wait for a window doubled as a
  process timeout.
- Both input adapters read `delete` as forward delete, and did not know `return` or `option`, the
  names the line parser produces for Backspace, Enter and Alt.
- The Windows wheel ran backwards.

## Still open in #338

- The production classifier and lists. `PreviewSafety` is English word lists over control names.
- "Text on screen can never change a step." The model reads screen text, quoted and bounded, so a
  hostile page can still influence what it *proposes*. It cannot approve anything.
- Stop from the tray. Stop in the panel, double Esc, and taking the mouse or keyboard do work.
- Tree readers for macOS and Linux.

## How we know it is done

Tests cover the loop, the gate, the stage and the safety hook with fakes. An ignored test opens and
switches a real app under Xvfb. The Windows loop has been type-checked, not run: it needs a pass on a
real desktop (open Notepad, type a line, Stop halfway) before the preview label is discussed.
