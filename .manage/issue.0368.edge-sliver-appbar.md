---
issue: 368
title: "[UI/Parity] P2: Collapsed flush edge sliver in OS & browser + Windows AppBar reserved docking"
state: in-progress
opened: 2026-12-23
closed:
github: https://github.com/Anant/tekt.orbiter/issues/368
owner: github
arkitype: [00, 03, 04]
prerequisites: [366, 367]
---

# The rail collapses to a handle, and keeps its own space while it is open

GitHub issue #368. This file is our reading of it.

## What was built: the desktop handle

- `src-tauri/src/sliver.rs` and `sliver.html`: a second window, 4 x 48 points (8 on Windows), 24 x 48
  under the pointer, flush with the edge the rail docks to. The window is exactly what is drawn, it
  cannot take the keyboard, and it holds no screen space.
- A click opens the rail. A drag moves it up and down only, and the height is kept for each screen as a
  share of the work area, in `edge-sliver.json` in the data folder. A right click offers the other side,
  Hide for now and Always hide.
- The rail's header has a collapse button. Esc and the shortcut collapse too.
- It goes away for a full-screen window, for Settings on the same spot, and for a browser in front whose
  tab shows Orbiter Link's own handle. `src-tauri/src/front.rs` says what is in front.

## What was built: the browser handle

- `browser-extension/sliver.js`: the same handle in a closed shadow root, on the sites Orbiter Link may
  already use. It is off until **Edge handle on chat sites** is ticked in Link's settings.
- It stands beside a scrollbar, not over it. Side, height and hidden are kept per site.
- It goes away in full screen and while the side panel is open in that window.
- A click opens the side panel. `sidePanel.open()` accepts a click relayed from a content script as long as
  nothing is awaited first; when a browser refuses, the quick panel opens in a small window.
- `POST /handle` tells the desktop that a tab has a handle in sight: the tab's number and yes or no.

## What was built: the space

- `src-tauri/src/reserve.rs`: an AppBar on Windows, `_NET_WM_STRUT_PARTIAL` on X11. `layer.rs`: a
  `zwlr_layer_shell_v1` surface on Wayland compositors that have it. macOS has nothing of the kind.
- It is held while the rail is on screen and let go when it is collapsed, hidden, minimised, floating or
  closed, and when Orbiter exits.

## Decisions

- **Collapse and hide are different.** Esc, the shortcut and the collapse button leave the handle. X, the
  tray and closing leave nothing. Which one it was is remembered across a restart. "Hide for now" is a
  hide; "Always hide" turns the setting off.
- **Orbiter ignores its own reservation when it measures.** The system takes our strip off the work area for
  us as well. Placing the rail in what is left walks it inward by its own width at every look, so
  everything goes by `reserve::free_area`.
- **Which handle shows is decided on the desktop.** A tab says it has a handle; that word lasts 45 seconds
  and is repeated every 20, so a browser that crashed is not believed for long. Where the desktop does not say
  what is in front (Wayland), any live handle is enough: one too few, never two.
- **The strut is written 120 ms after the rail is placed.** Openbox moves a window that asks for a place
  inside a strut, its own included.
- **No strut on an edge between two screens.** A strut is measured from the edge of the whole desktop, so it
  would take the other screen with it. The rail lies over the work there, as before.
- **A window manager that pushes the rail out of its own room is not asked again** that session.
- **The Linux menu is a plain GTK one.** Tauri's waits in a loop for the menu to say it closed. On Wayland a
  click elsewhere closes it without a word, and the handle was never answered again.
- **On Windows, on-top is set with `SetWindowPos`.** tao hides a window it did not show itself when any of
  its flags change. This changes how the microphone hold of #366 is done, not when.

## Ruled out

- **Shrinking the rail's own window into the handle.** It cannot go below `minWidth`, and asking is the trap
  written down in `CLAUDE.md`.
- **A transparent margin that makes the handle easier to hit.** It would take clicks meant for the window under it.
- **The handle in the browser by default, or a new permission for it.** It is a mark on someone else's page.
- **`content_scripts` in the manifest.** They would run before anyone turned the handle on.
- **Sending the page's address or site to the desktop.** The desktop needs one bit, not where someone is.
- **A setting for reserving the space.** Collapsing gives it back.
- **Linking gtk-layer-shell.** Orbiter would not start where it is missing. It is looked for at run time.
- **`runtime.getContexts` to tell whether the panel is open.** Chrome lists a side panel with window -1. The
  panel is asked and answers for its own window.
- **Following the pointer live on Wayland.** Compositors disagree on what a pointer position means while the
  surface under it moves. The handle moves when it is let go.
- **The floating robot switched on live under layer shell.** Such a surface cannot float; it takes a restart, and
  Settings says so.

## Checked by hand

The debug build on Linux, Xvfb and openbox: room taken and given back on both edges, by collapse, hide,
side change, SIGTERM and SIGKILL; hover, drag, click, the menu and dismissing it by a click elsewhere; the
handle kept after a restart; the focused window keeping its focus; two faked screens, with the handle on
each and no strut between them. Headless sway, right edge only: room taken and
given back by collapse, hover, drag, click, the menu, and dismissing it.

Chromium with the built extension and the real desktop app: the panel opening from the handle, the fallback, full
screen, the panel open and shut, hidden on a site, and one handle at a time through minimising, switching tabs and
killing the browser.

Not checked: **Windows and macOS have only been type-checked.** The AppBar calls, the 8-point window and the
Windows menu have never run. Nor have Firefox, Edge, KDE, GNOME on Wayland, or screens with different scales.

Known on Wayland: a rail opened from the handle has the keyboard only after a click in it, so Esc does nothing until then.

## Done when

It is on `dev`, someone has seen the space taken and given back on Windows, and the issue's list is ticked.
