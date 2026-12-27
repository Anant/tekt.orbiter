---
issue: 130
title: Move the pill to a chosen place on the active screen
state: done
opened: 2026-12-09
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/130
owner: file
arkitype: [03, 04]
prerequisites: []
---

# Move the pill to the active screen

## What

A second global shortcut moves the floating pill onto the screen the person is using — the monitor under the mouse cursor. On Windows, when the cursor cannot be read, it is the monitor holding the focused window, and the pill goes to the centre of that screen. macOS and Linux have no reading of another app's window, and the shortcut says the cursor could not be read. About chooses where on that screen:

- Under the cursor. The pill's center goes to the pointer, then the whole window is clamped inside that monitor's work area.
- Center of the screen.
- A corner: top left, top right, bottom left, bottom right. The work area is used, not the full bounds, so the pill does not sit under the menu bar, Dock, or taskbar. A 16px margin keeps it off the edge, and is given up only when the window cannot fit.

The choice is saved with the rest of the workspace. After the move, the window position is remembered the same way a drag is.

The chord is **Cmd + Option + Shift + M** on macOS and **Ctrl + Alt + Shift + M** elsewhere. It is shown in About. It is not rebindable: the summon chord is not either.

## Why it matters

The pill stays where it was last put. On a second screen that is the wrong place. The shortcut brings it to the screen in use without a drag.

## Ruled out

- Reusing Ctrl/Cmd + Shift + Space. That summons and hides Orbiter. Ctrl/Cmd + Shift + C and + P are the in-window search scopes. Cmd + Option + M minimises every window of the front app, so the move chord adds Shift.
- A rebinding control. Nothing in the app rebinds a shortcut. A control that only this chord honoured would be a second settings system. The chord is written next to the choice.
- Full-screen bounds. The work area already excludes the menu bar, Dock, and taskbar.
- `setPosition(LogicalPosition)` on Windows, and `setPosition(PhysicalPosition)` on macOS and Linux. Each is scaled by the monitor the window is on *now*, so a move onto a screen with a different scale factor lands in the wrong place.
- Tao's macOS cursor as the only reading. It multiplies global points by the primary scale and flips Y with the pixel height, so a 2x built-in beside a 1x external disagrees with the work areas. The pointer is read with `CGEventGetLocation` (global points, both Apple chips). Tao's cursor is the fallback, divided back by the primary scale.
- A second conversion for a foreign window's frame on macOS. AppKit's origin is the bottom-left. A mismatched one would pick the wrong display. The pointer is the active screen. On Windows, the focused window's center is the fallback when the cursor cannot be read. Linux has no equivalent that is right on both X11 and Wayland.
- Trusting Wayland's cursor. Tao reports `(0, 0)` when it cannot see the pointer. The shortcut says the cursor position is not available and leaves the pill where it is.

## Done when

The shortcut moves the pill to the chosen place on the active screen, the choice survives a restart, the new position is the one a later launch restores, and the placement tests cover the cursor clamp, the center, each corner, and two monitors with different scale factors.
