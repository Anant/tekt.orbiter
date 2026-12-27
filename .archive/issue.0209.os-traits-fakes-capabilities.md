---
issue: 209
title: "[W7-0.5] os/ traits, fakes and capability report in src-tauri"
state: done
opened: 2026-12-20
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/209
owner: github
arkitype: [03]
prerequisites: [issue.0205.principles-prd-voice-assist.md]
---

# os/ traits, fakes and capability report

GitHub issue #209 (`W7-0.5`). This file is our reading of it, and a record of how it was built.

## What

- `src-tauri/src/os/mod.rs`: the contracts voice, dictation and assist depend on.
  - `AudioIn` / `AudioStream`: 16 kHz mono `i16` frames, typed `AudioError`. Dropping the stream
    releases the microphone, so a stop cannot leave it open.
  - `Hotkey`: press and release edges, and `supports_release()`. Without release, push-to-talk
    becomes press-to-start, press-to-stop.
  - `Focus` / `FocusTarget`: app id, pid and window handle. No window title, because titles hold
    message text.
  - `TextInput`: insert only. It takes an `InsertText`, which can't be built from text holding a
    line break or a control character, so dictation can't press Enter (R9).
  - `Capture`: defined for Phase 1B. Nothing implements it, and nothing in Phase 1A asks for
    screen-capture permission.
  - `KillSwitch` plus `EscEscDetector`: double Esc through a low-level hook that observes every key
    and forwards it.
  - `Capabilities`: one row per capability, in PRD §9's five states, with a reason, the backend
    and a fallback.
- `os/fake.rs`: fakes for every trait. The fake kill switch runs the real detector and records
  each key it forwarded.
- `os/windows/`, `os/linux/`, `os/macos/`: skeletons. Each holds a real capability table that says
  what is unavailable and which OS mechanism will back it. Linux has separate tables for X11,
  Wayland and an unknown session. `report()` answers only on its own OS (`cfg!` inside the platform
  module), so all three tables compile and are tested on every CI target.
- `session.rs`: the session controller. It owns session state and the `CancelToken`s, and keeps
  workers bounded (refused when full, never queued). It binds dictation to a focus target and
  checks it again before every insert. `stop` cancels and returns without waiting on a worker, and
  `Worker::join` discards any result that lands after a stop.
- `voice/`: the `Transcriber` trait, a push-to-talk driver and `insert_dictation`. These are enough
  to test the flow end to end with fakes.
- `assist/`: a doc-only placeholder that records what Phase 1B may rely on.

## Why it matters

Voice, dictation, Guide and Drive have to share one stop path (principle 9). `service.rs` handles
requests one at a time, so a long STT or model call would block `/voice/stop` if it ran inline.
Here, stop never waits behind inference. The capability report is how Orbiter avoids implying that
something works when it doesn't (PRD §9, "say what is unavailable").

## Ruled out

- **Taking Esc away from other applications.** `tauri-plugin-global-shortcut` can't register Esc
  without doing that. The kill switch is a hook that consumes nothing: `WH_KEYBOARD_LL` +
  `CallNextHookEx`, a listen-only `CGEventTap`, XRecord rather than a grab. A hook that records
  which other keys were pressed is also ruled out: `ObservedKey` has only `Escape` and `Other`.
- **`#[cfg(target_os)]` or an OS crate outside `os/<platform>/`**, and any Tauri or platform name
  in `voice/` or `assist/`. The test `os::tests::platform_code_stays_under_os_platform_dirs`
  enforces it. Older modules (`screen.rs`, `main.rs`, `terminal.rs`) predate the rule and are not
  moved here.
- **Queuing work without a bound.** A full pool refuses with `SpawnError::Full`.
- **Applying a result after a stop.** That includes a job that ignored its token and finished
  anyway.
- **Translating a dictated line break into Enter.** It is refused.
- **Any code from `opendive`.** Everything was written fresh (#205, decision 2).
- **New crates.** The contracts use `std` and `serde` only, so `cargo-deny` and the licence list
  are unchanged.

## Verified

- `cargo test`: all new tests pass. That includes a push-to-talk run with no device, a toggle run
  for a hotkey without release, and Esc-Esc cancelling a slow STT worker within a second while all
  four Esc events are forwarded. A single Esc doesn't trip; neither does a slow pair, a held Esc, or
  a pair with another key between.
- The new modules pass `cargo check --all-targets` with no warnings for
  `x86_64-unknown-linux-gnu`, `x86_64-pc-windows-msvc`, `aarch64-apple-darwin` and
  `x86_64-apple-darwin`, in a scratch crate that links them in, and `cargo clippy` is clean. The
  full Tauri crate compiles for Windows and macOS only on CI.
- Not verified: any real device, hook or window. No adapter exists yet. Every row reports
  `unsupported` or `unknown` until W7-1.x builds them.

## Done when

The PR merges to `dev` with all four CI jobs green.
