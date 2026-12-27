---
issue: 218
title: "[W7-1.5] Dictation into the focused field"
state: done
opened: 2026-12-20
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/218
owner: github
arkitype: [03]
prerequisites: [issue.0209.os-traits-fakes-capabilities.md]
---

# Dictation into the focused field

GitHub issue #218 (`W7-1.5`). This file is our reading of it, and a record of how it was built.

## What

- `os/windows/insert.rs`: the insert engine. Paced UTF-16 units, clipboard snapshotted and
  restored, focus and the focused field revalidated before every unit. Compiles on every CI
  target; tests drive `FakeHost`.
- `os/windows/native.rs`: the Win32 host, built only on Windows. `SendInput` with
  `KEYEVENTF_UNICODE`, never `VK_RETURN`. Clipboard Unicode snapshot and restore. Focus from
  `GetForegroundWindow` plus `GetGUIThreadInfo.hwndFocus`. Password refusal from UI Automation
  `IsPassword`, then Win32 `ES_PASSWORD` / `EM_GETPASSWORDCHAR`. An uninspectable field is
  refused.
- `FocusTarget` now carries `control`, so tabbing to another field is a focus move.
- `voice/dictation.rs`: the platform-neutral dictation controller. Press binds the focused
  window and control; release transcribes and inserts only into that target.

## Why it matters

Dictation types into whatever has focus. If that is a password field, or a different window
from the one that had focus when the user started talking, the text must not land. And
insertion is not submission (principle 5): Enter is never posted.

## Ruled out

- Pressing Enter, sending Ctrl+Enter, or clicking a send control after insert.
- Translating a dictated line break into a space or an Enter. `InsertText` still refuses it.
- Inserting when the focused field cannot be inspected. Unknown is treated as secure.
- Clipboard paste as the primary path. Paste would put the dictated text on the clipboard;
  paced Unicode never does. The clipboard is still saved and restored in case something else
  changed it.
- `#[cfg(target_os)]` or an OS crate outside `os/<platform>/`. `voice/` still names no Tauri
  or OS type.
- Wiring the adapter into the tray, hotkey or preferences. That is later W7-1.x work.

## Done when

The PR merges to `dev` with all four CI jobs green.
