---
issue: 4
title: Linux / * - in low res screens the bot is too bit ,and the panel takes up too much screen space
state: done
opened: 2026-10-20
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/4
owner: github
arkitype: [04]
prerequisites: []
---

# Responsive window

## What

The widget was hard-coded to 510x820 logical pixels. On a 1280x680 logical work area that is most
of the screen, and Preferences fell off the bottom edge entirely.

## Why it matters

A companion that covers the work is not a companion. This was reported from use, not guessed.

## State

Built, not committed. The open widget now stays inside 20% of the monitor's work area, scaling
down from the design size and clamped to a 330x430 minimum, with a tighter layout below 430px
wide and one-line list rows. Measured at 330x529 open — 20.0% of the work area — and 330x205
collapsed. The panel scrolls inside the window instead of overflowing it.

A 3D-robot toggle was added on top of this (2026-10-23): off, the stage collapses to a flat mark
and gives ~100px of height back, and Three.js is never fetched.

## Ruled out

`"resizable": false` in `tauri.conf.json`. It looks right for a fixed widget and it silently makes
every programmatic `setSize` a no-op — hours were lost to that. It must stay `true`.

## State, 2026-10-23 (second pass)

Built against the four acceptance criteria still open on the issue:

```yaml
pill_on_hover: built — native only, and keyboard focus shows it too; the browser preview keeps it
double_click_to_tray: >
  built — only when a tray exists. A collapsed robot's single click waits 220ms; an open robot
  closes at once, so the delay is only paid where a double-click is possible
tray_double_click: built for Windows; macOS opens its menu on click; Linux reports no tray clicks
positioned_in_real_estate: >
  built as placement anchored on the robot — src/placement.mjs, unit-tested for every edge, a
  corner, a top bar, and a monitor at negative coordinates
alfred_modal: not built — see Ruled out
```

Seen on Linux X11 (this VM, 3200x2400, one monitor), with the native debug build:

```yaml
verified:
  - resting shows the robot alone; hovering shows the pill
  - with room below, the panel opens below; near the bottom it opens above, pill between the two
  - closing either way returns the window to the exact robot position it opened from
  - double-click on the robot hides Orbit; the shortcut brings it back open
not_reachable_here:
  - tray double-click — a Linux AppIndicator tray reports no clicks; Windows only, needs a Windows run
  - the robot sliding toward a side edge — this window manager will not let a window sit partly off
    screen, so the 510-wide window reaches the edge before the robot needs to slide; unit-tested only
traps_found:
  - X11 window managers keep a window on screen by the size they last saw. Moving a tall window low
    and then shrinking it leaves it pushed up — in either order, because setSize has not landed when
    setPosition arrives. Shrink, wait until outerSize reports the new height, then move.
  - getCurrentWindow().hide() needs core:window:allow-hide in capabilities; without it the call is
    refused and nothing says so.
  - the rendered robot stage stretched to fill a collapsed window, so its offsetHeight was not the
    stage height. It is now pinned to the window edge (flex: 0 0 auto), and the placement maths
    also counts the window's own 8-point padding above and below it (WINDOW_PAD); without that the
    robot jumped 16 points whenever the pill flipped.
  - the window started at the 820-point design height. On a 720-line screen KWin maximised it
    vertically, and a maximised window ignores every setSize after it — the widget filled the screen
    height in both states. It now starts collapsed (270) and is unmaximised before every resize.
second_display_size: >
  1280x720 (676-point work area): 330x205 collapsed, 330x527 open — 20.1% of the work area — where
  it was 330x676 in both states before the fix above. 3200x2400: 510x270 and 510x820.
```

macOS 26.6 (child session, real dmg) on the first build: hover, double-click hide, tray menu,
shortcut and accessory mode passed; three placement faults were found and fixed:

```yaml
pushed_up_near_dock: closing clamped the whole 270-point window above the Dock; now only the robot must fit
moved_in_the_middle: a 747-point panel fit neither side of a 1085-point work area, so the robot was
  dragged along and stayed moved; now the panel shortens to the larger side, and closing restores
  the exact position it opened from
corner_jump: the robot could slide only to half its stage width from the edge; the drawn robot is
  about 0.3 of the stage (ROBOT_REACH), so it now slides that much further
open_question: dragging into a screen corner let macOS tiling resize the window, because it must
  stay resizable — the next open restored the size
```

Closed pill near the Dock or taskbar (owner's choice): where the pill would land behind it, it moves
above the robot and the window moves up so the robot does not; re-checked 250 ms after a drag
settles. Linux cannot show it, since KWin will not let a window sit under the panel, so it is
covered by placement tests plus both native runs below.

```yaml
windows_0cfa2de: Server 2022, real NSIS installer — hover, double-click hide, tray double-click
  reopens on Find, tray right-click menu, shortcut, placement, corners, exact restore, Find search
  box unclipped; the pill flips with a 0-point robot move
macos_0cfa2de: 26.6 arm64, real dmg — placement middle / near the Dock / corners, exact restore,
  the pill flips above near the Dock and back below mid-screen
corner_shift: while open in a corner the robot shifts 13-45 points so the window stays in the work
  area; it returns exactly on close
```

## Ruled out (second pass)

A separate centred command window for Alfred-style use. The criterion was a "maybe", and a second
window means a second set of always-on-top, focus and dialog-parenting fixes on three platforms —
the ones that took a round of Windows and macOS testing to get right for one. Placement solves the
stated problem, a panel with nowhere to go, inside the window that already works.

## State, 2026-12-12 (with #98)

The open size went to 12% of the work area in #108. Two things were still big: the closed window
kept the open panel's width, an invisible always-on-top strip up to 510 points wide, and on a short
screen the compact robot and pill were about two fifths of the 330x430 open window. The closed
window is now only as wide as the pill, and work areas under 900 points high get a smaller robot.
Detail in `issue.0098.compact-windows-companion.md`.

## Done when

Committed, and confirmed on a second display size. Remaining unverified: the rendered result was
never seen at the new sizes, because driving the GUI was declined — see `.arkitype/agent.local.md`.
