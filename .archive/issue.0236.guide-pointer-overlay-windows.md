---
issue: 236
title: "[W7-1.12c] Guide pointer overlay (Windows)"
state: done
opened: 2026-12-21
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/236
owner: github
arkitype: [03]
prerequisites: []
---

# Guide pointer overlay (Windows)

GitHub issue #236 (`W7-1.12c`). This file is our reading of it.

## What

A Windows overlay Guide mode (#226) uses to highlight a rectangle or a point and show a short
explanation. The overlay is transparent, always on top, and click-through
(`WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE`). It never takes input from the app
underneath and never acts.

It only accepts a target tied to a permitted capture. An excluded application is never
highlighted. Esc-Esc and the kill switch hide it immediately. The window is created only when
Guide mode asks to show a cue: Phase 1A still requests no screen-capture permission, and nothing
on startup opens this overlay.

Shared types and validation live in `os/mod.rs`. The Win32 window lives under `os/windows/`.
Linux and macOS compile a stub that reports the overlay as unsupported.

## Why it matters

Guide mode points and explains; it never acts. A highlight that can steal a click, cover an
excluded app, or stay on screen after stop would break principles 5, 8 and 9.

## Ruled out

- **A clickable overlay**, including a close button. Dismissal is Esc-Esc, the kill switch, or
  Guide hiding it. `WS_EX_TRANSPARENT` plus `HTTRANSPARENT` so the app underneath still gets the
  click.
- **Highlighting a target that is not tied to a permitted capture**, or any excluded app. Empty
  `app_id` is refused (fail closed).
- **Creating the overlay, or asking for screen capture, on startup.**
- **`#[cfg(target_os)]` or Win32 outside `os/windows/`.**
- **Copying overlay code from `freefall-windows`.** Ideas only (#205).
- **Acting** — no `SendInput`, no focus steal, no method on the trait that could click or type.

## Done when

The PR merges to `dev` with the acceptance criteria of #236, unit tests for validation,
excluded-app refusal, click-through state and Esc-Esc dismissal, and CI green.
