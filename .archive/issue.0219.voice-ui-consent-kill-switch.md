---
issue: 219
title: "[W7-1.6] Voice UI, consent and Esc-Esc kill switch"
state: done
opened: 2026-12-20
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/219
owner: github
arkitype: [03, 04]
prerequisites: [issue.0209.os-traits-fakes-capabilities.md]
---

# Voice UI, consent and Esc-Esc kill switch

GitHub issue #219 (`W7-1.6`). This file is our reading of it, and a record of how it was built.

## What

- First-run microphone consent. The mic is off until the user grants it. Neither consent button
  is focused by default. "Not now" leaves the mic off.
- A live indicator while the microphone is open, and a push-to-talk overlay that names the
  session phase (listening, working, inserting). The indicator is also a stop control.
- Esc-Esc stops listening and dictation on the client, with no model in the loop. Windows uses
  `SetWindowsHookExW(WH_KEYBOARD_LL)` under `os/windows/`, feeding `EscEscDetector`. The hook
  observes and forwards every key (`CallNextHookEx`); a single Esc still reaches other apps.
- Stop cancels every worker of the session (STT, search, model routing, pending commands)
  through `session::Controller`. `/voice/stop` and the kill switch call `Controller::stop`,
  which returns without waiting on a worker.
- Phase 1A shows no screen-capture permission prompt.

## Why it matters

Principle 8: the microphone is a separate consent, off by default, with an indicator while it
is live. Principle 9: stop always wins, including while STT or a model call is running.

## Ruled out

- Opening the microphone before consent, or treating a missing answer as a yes.
- Registering Esc as a global shortcut, which would take Esc away from every other application.
- A hook that swallows keys or records which other keys were pressed.
- Running STT, search or a model call on the companion-service thread, where it would block
  `/voice/stop`.
- Any screen-capture permission prompt, usage string or `Capture` call in Phase 1A.
- `#[cfg(target_os)]` or an OS crate outside `os/<platform>/`, and any Tauri or platform name
  in `voice/`.
- Code from `opendive`. Ideas from opensky for the consent screen only.

## Done when

The PR merges to `dev` with the acceptance checks: consent before mic use, a live indicator,
Esc-Esc stop within 200 ms, and no screen-capture prompt.
