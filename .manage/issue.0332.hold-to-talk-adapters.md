---
issue: 332
title: Connect hold-to-talk on macOS and X11
state: open
opened: 2026-12-27
closed:
github: https://github.com/Anant/tekt.orbiter/issues/332
arkitype: []
prerequisites: []
---

# Connect hold-to-talk on macOS and X11

## What

`main.rs` asked for the Windows hotkey adapter on every OS, and that adapter is `None` off
Windows, so the macOS event tap and the X11 grab were built and never reached. `talk_hotkey`
now picks by OS: the plugin adapter on Windows, `os::macos::hotkey()` on macOS,
`os::linux::hotkey(X11)` on an X11 session, none on Wayland or an unknown session.

All three come back as `Box<dyn Hotkey>`, so the slot no longer names a Windows type.

## Why it matters

Hold-to-talk was Windows only while Settings told everyone else their adapter had not been built.

## Ruled out

- **Giving Wayland the Linux adapter.** It answers `Unsupported` to every chord, so Settings
  would offer a chord that can never fire. No adapter means Settings says click-to-talk.
- **Registering the macOS tap at startup.** The tap needs Input Monitoring. Push-to-talk is off
  until the person turns it on (principle 8), and the tap starts on the first registration.
- **The XDG GlobalShortcuts portal for Wayland.** It has no release edge on most compositors
  yet, which is the whole of hold-to-talk. Worth its own issue when that changes.

## Done when

- [x] macOS and X11 use their own adapter.
- [x] Wayland keeps click-to-talk and Settings says so.
- [ ] Held and released on a Mac, with the Input Monitoring prompt answered both ways.
- [ ] Held and released on an X11 session, with the chord already taken by another app.
