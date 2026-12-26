---
issue: draft
title: End-to-end harness for Windows OS operations and Orbiter Link
state: done
opened: 2026-12-25
closed: 2026-12-26
github:
owner: file
arkitype: [01, 03, 04]
prerequisites: []
---

# End-to-end harness for Windows OS operations and Orbiter Link

The unit tests fake the desktop and the companion. They cannot show that a real
Notepad window appears, that UI Automation can read it, that Windows Graphics
Capture can photograph it, or that Orbiter Link in a real Chrome pairs and
searches. This harness does that, and keeps the ordinary CI jobs from depending
on an interactive desktop.

## What

Two runnable suites, plus the wiring to start them:

1. Windows OS operations, as crate tests and the `os_operations` cargo test
   target. With `ORBITER_E2E_OS=1` they launch Notepad and Calculator through
   the real launcher and switcher, read the live UI Automation tree, take a
   WGC frame, encode it in memory, type through the Drive `SendInput` path,
   read the result back, and close the windows. Without that flag, Windows
   still runs a deterministic check: catalog, window list, capture remaining
   off until assist, and a synthetic PNG encode.
2. Chrome and Orbiter Link, under `tests/e2e/`, started by `pnpm test:e2e`.
   The built extension loads in a real Chrome with a throwaway profile. The
   harness starts the desktop binary when it can, otherwise a loopback
   companion that speaks the same `/health`, `/pair`, `/search`, `/chats` and
   `/proof` routes. Pairing uses the real `/pair` window, then `/proof` on the
   workspace API (#373). The panel is opened, search and provider chips are
   exercised, and a chat is saved and found again.

`.github/workflows/e2e.yml` runs on pull requests, pushes to `dev`, and
`workflow_dispatch`. It is not part of CI Gate.

## Why it matters

Guide, Drive, launch and Link all sit on OS and browser surfaces that change
without notice. A silent unit-test pass is how those breaks stay hidden
(principle 6).

## Ruled out

- Putting the interactive Windows run, or the Chrome run, inside the required
  CI Gate. Hosted runners flake on focus, and a red E2E must not block a
  docs-only merge.
- Driving the user's own Chrome profile, or a signed-in provider session.
  The import round-trip posts a synthetic chat through the paired extension
  path; it does not read Claude or ChatGPT.
- Writing captured frames to disk, logs or the workspace (principle 2).
- Opening the pairing window on a normal launch. `ORBITER_E2E_PAIR=1` is the
  only way the harness opens it without a click.
- `ORBITER_E2E_PAIR=1` on any folder but a marked throwaway one. It opens
  pairing with nobody to approve it, and the first version did so on the live
  workspace on macOS and Windows: Tauri's data folder ignores `APPDATA` and
  `XDG_DATA_HOME` there, so the run left a synthetic chat and a pairing in the
  developer's own index. The desktop now refuses, naming the path, and the
  harness pairs only with a process that wrote back the folder it was given.
- Typing test keystrokes without the target check. Drive's `post` with no
  target skips the foreground test, so a focus change sent the rest of the
  fixture to whatever window was in front.
- Converting the desktop crate into a library solely so an integration test
  can import private modules. The OS suite stays inside the crate; the cargo
  test target checks the gate, the sources and the flag.

## Done when

- `ORBITER_E2E_OS=1 cargo test --manifest-path src-tauri/Cargo.toml --test os_operations -- --nocapture`
  and the crate tests under `os::windows::e2e` exercise launch, UIA, WGC,
  Drive input and cleanup on a Windows desktop.
- `cargo test` on Windows without that flag stays deterministic and does not
  open Notepad.
- `pnpm test:e2e:chrome` builds the extension, loads it in Chrome, pairs,
  searches and completes a chat round-trip.
- `pnpm test:e2e:os` and `pnpm test:e2e` are documented for a local machine
  and for `.github/workflows/e2e.yml`.
- Source-matching tests accept a CRLF checkout.
