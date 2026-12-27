---
issue: 366
title: Make the Orbiter window solid, opaque and out of the way
state: done
opened: 2026-12-23
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/366
owner: github
arkitype: [00, 01, 03, 04]
prerequisites: []
---

# An ordinary window instead of a floating one

## What

The companion was a transparent, always-on-top window. Text behind it showed through the panel, its
invisible margin took clicks meant for whatever was under it, and it covered its own Settings.

It is now an ordinary opaque window that starts hidden and is summoned. The panel fills it, so
nothing it covers is invisible. The floating robot and pill are kept as an opt-in, off by default.

## Decisions

- **The window is the panel.** `transparent: false`, `#10171c`, no blur, no alpha, square corners.
  A header with the flat robot, the name, Pair and a hide button replaces the 3D stage.
- **Never held on top.** Summoning raises the window once. Anything clicked afterwards covers it.
- **Hidden at launch.** With no tray to call it from, it waits minimised in the taskbar instead.
- **A press of the shortcut on a visible, unfocused window raises it.** It used to hide it. That was
  right for a window that was always on top; an ordinary one may be buried, and hiding it there
  looks like nothing happened.
- **Settings stands beside Orbiter, and above it where the screen cannot hold both.** Orbiter moves
  over when that alone makes room. At 1366x768 the two overlap and Settings is the one on top.
- **The microphone brings the window up.** It is the visible indicator (principle 8). The window goes
  away again when voice ends with nothing to show. Hiding the window stops a live capture.
- **An open microphone holds the window on top until it closes.** Raised once is not enough: a
  locked capture outlives the switch to a maximised window. The hold follows the capture itself, not
  a status event, so however the capture ends it lets go. Where nothing can hold it (minimised, or a
  Wayland compositor once Orbiter loses focus) the microphone closes instead.
- **Settings is not raised where it would hide Orbiter.** Maximised, it keeps its size and the
  summoned window comes up over it. While the microphone is open the same goes for the voice row.
- **A summon leaves an idle voice drawer for Find.** Drive at work keeps its drawer, because the
  approval it waits for is shown nowhere else.
- **`floatingRobot` is a new setting**, false for every existing workspace.

## Ruled out

- Reusing `robot` for the opt-in. It is true in every saved workspace, so everyone would have been
  opted in to the behaviour this issue retires.
- Settings as an owned or child window. It would move, hide and stack with its owner.
- Raising the window again whenever something covers it. Nothing reports being covered, and polling
  for it would fight whatever the user had just opened.
- Always on top while focused. Focus moves to Settings first and the flag clears late.
- A transparent window for the floating robot only. `transparent` is fixed when a window is created,
  so the opt-in robot sits on a solid `#10171c` square. That is the cost of the opt-in.
- A separate voice strip window. One more window to place, raise and keep off Settings.

## Not here

The docked rail is #367 and the edge sliver is #368. `browser-extension/` is untouched.
`macOSPrivateApi` is no longer needed by a window that is not transparent; removing it needs a Mac
to check on.

## State

```yaml
built: yes
seen_running: >
  the debug binary under Xvfb and openbox at 1920x1080 and 1366x768, with and without a tray host.
  See .arkitype/agent.local.md
microphone: >
  on Linux with a noise file as the ALSA default device: held over a maximised window, let go when
  the capture ends, closed when the window is minimised or hidden
not_seen: Windows, macOS, Wayland, more than one monitor, a real microphone
```
