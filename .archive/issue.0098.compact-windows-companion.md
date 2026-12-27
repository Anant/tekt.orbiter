---
issue: 98
title: Make the Windows desktop robot and panel more compact and responsive
state: done
opened: 2026-12-08
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/98
owner: github
arkitype: [04]
prerequisites: [issue.0004.responsive-window.md]
---

# Compact companion on Windows

## What

Reported on Windows: the robot and the open panel take too much of the screen, the head turns too
slowly, and the widget feels clunky with other windows open. Asked for: a faster, smoother head
where motion is allowed; a smaller default footprint; a panel that opens deliberately and does not
cover the work; controls that stay readable in a small window; reduced motion respected.

## Why it matters

The common Windows laptop is a 1920x1080 panel at 125%, a 1536x824 logical work area. That is a
low-resolution screen as far as the widget is concerned, so this is #4 on the platform most people
will install it on.

## State

```yaml
head_speed: done in #108 — glance phase accumulated at 0.9 rad/s idle, 1.6 open; reduced motion holds it
open_footprint: done in #108 — 12% of the work area, never below the 330x430 floor
closed_width: >
  the closed window was as wide as the open panel (up to 510) and, transparent or not, always on
  top and taking the clicks of whatever was under it. It is now only as wide as the pill with its
  labels: 354 normal, 318 compact. src/footprint.mjs
tiny_layout: >
  a work area under 900 logical points high (1366x768, 1280x720, 1080p at 125% or 150%) gets a
  100-point robot stage and a slimmer pill. At the 330x430 floor the panel gets ~273 points where
  it had ~241; the closed window is 318x180, the window's own minimum height.
layout_source: >
  the compact class used to follow window.innerWidth. With a narrower closed window that would
  flip the layout on every open and close, so the sizing pass now picks one layout per monitor.
deliberate_panel: already true — a single click opens it; the pill shows on hover or focus only
reduced_motion: already true — global animation and transition reset, and the head is held still
```

Launch restore waits for the first sizing pass. The remembered place is the closed window's
top-left at its closed width; restoring it onto the 510-wide window the app starts with, and
then narrowing around the centre, would move the robot 78 points on every launch.

Moves made by the app itself (launch restore, the move shortcut) are skipped by the move
listener, so on their own they never re-sized for the screen they landed on: a robot sent to a
short screen kept the 354-wide strip and the normal layout. Both now run the sizing pass after
moving. The robot is read with the stage the window is drawn with (`drawnStage`), not the
destination's — with the panel above, that difference put the remembered robot 26 points low
between the compact and tiny layouts. `restoreAt` and `keptClosed` in src/footprint.mjs.

Upgrade note: a place remembered by an older build was the top-left of a wider window, so the
robot comes back up to 78 points left of where it was, once.

## Ruled out

- Making the closed window click-through instead of narrower. Tauri has no per-region hit testing;
  `setIgnoreCursorEvents` is all or nothing, and the robot has to stay draggable and clickable.
- Choosing the layout from the window's height. The closed window is short on every screen, so
  that would put every closed robot in the tiny layout and resize it on every open.
- A user-facing size setting. The work area decides it; nobody asked to choose.
- Changing `minWidth`/`minHeight` or the starting size in `tauri.conf.json`. The first pass sizes
  the window anyway, and a request below the minimum is refused (see CLAUDE.md).

## Done when

Seen on a Windows display at 125%: closed 318x180, open 330x460, nothing clipped, robot returns to
the same place after open, close, and a relaunch. Not yet verified on a native window; the sizes
are unit-tested and the layouts were rendered in Chromium at each size.
