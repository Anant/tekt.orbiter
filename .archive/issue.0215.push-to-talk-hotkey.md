---
issue: 215
title: "[W7-1.2] Push-to-talk hotkey and settings"
state: done
opened: 2026-12-20
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/215
owner: github
arkitype: [03, 04]
prerequisites: [issue.0209.os-traits-fakes-capabilities.md]
---

# Push-to-talk hotkey and settings

GitHub issue #215 (`W7-1.2`). This file is our reading of it.

## What

- Windows `Hotkey` adapter on the existing `tauri-plugin-global-shortcut` crate, written fresh.
  `RegisterHotKey` reports key-down; the plugin's Windows backend polls the key and reports
  key-up, so `supports_release()` is true on Windows.
- Hold mode (hold to talk, release to send) where release is reported, and Toggle mode (press to
  start, press to stop) as an explicit setting and as the automatic fallback where release is
  not reported.
- Persistence and validation of the push-to-talk chord and hold/toggle mode.
- Conflict detection so the chord cannot clash with the summon chord, the move chord, or the
  in-window search chords. A clash is a named error and the chord is not registered.

## Why it matters

Voice search starts from a global chord (R8). If that chord is the summon chord, every talk
attempt also shows or hides the robot. If hold is requested on a backend that never reports
release, listening would never stop.

## Ruled out

- Code from `sourabhsinha396/opendive`. `freefall-windows` is UX inspiration only (#205).
- A `WH_KEYBOARD_LL` hook for this chord. The existing plugin already reports release on Windows.
- Registering Escape as the push-to-talk key. That takes Esc from every other application; the
  kill switch observes Esc without consuming it.
- Screen-capture permission or prompts. Phase 1A stays voice, search and dictation (principle 8).
- Registering the default chord on first launch. The global hotkey stays off until the user turns it on.
- Linux and macOS adapters. Those stay skeletons; this issue is Windows first. Shared settings,
  conflict checks and the talk-mode state machine are tested on every platform.

## Done when

The PR merges to `dev` with hold, toggle, conflict and settings round-trip tests passing, and
Linux and macOS still compiling.
