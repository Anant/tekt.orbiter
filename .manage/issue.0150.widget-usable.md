---
issue: 150
title: widget is near useless when you see it like this
state: in-progress
opened: 2026-12-12
closed:
github: https://github.com/Anant/tekt.orbiter/issues/150
owner: github
arkitype: [04]
prerequisites: []
---

# A panel you can resize, pair from, and set up in order

The GitHub issue is the request, with three screenshots. This file records the reading used while building it.

## What changed

The open panel's provider chips (All tools, Claude, ChatGPT, and the rest) sat above the saved rows and were most of what a short panel could show. They are now the last block in that panel, under the rows. Search, scope, and sort stay above the rows: those are the chat, project, and bot controls.

The open window draws a corner grip. South-east when the panel hangs below the robot, north-west when the panel is above — the collapse control already occupies the north-east. The grip starts a resize drag. A closed window has no grip, because the next layout pass would put that size back.

When the desktop app has heard from the companion service and no browser is paired, the robot carries a red Pair bubble. It opens Settings on Connect and moves focus to the pairing actions. Until the service has answered, the bubble stays off. The browser preview does not show it.

Settings is one tab at a time, in setup order: Pair, Apps, Sync, About, Updates. Opening Settings grows the window by a fixed amount from the size the layout pass last applied, clamped to the work area and never under the window minimum. Closing Settings, or collapsing, restores through the same `place()` path the open and close already use, so the robot stays put. The design footprint in `src/footprint.mjs` is unchanged. The remembered size is the size last requested, not `outerSize`.

## Ruled out

- A second stacked accordion under the tabs. It spends the height the strip just saved.
- Raising the design footprint so Settings fits. The growth is temporary, and the floor and the 12% cap stay what they are.
- Reading `outerSize` to remember the pre-Settings size. GTK counts a resize border there and not in `setSize`, so the window would walk.
- Showing Pair before the service answers, or on the browser preview. A bubble there would be a claim that had not been checked.
- Reordering the pill. The chips covering the rows were the apps section in the screenshot, not the New chat action.
- Putting the grip on a closed window. That size belongs to the robot and the pill.
- Pinning the provider strip with `overflow: hidden`. On the 330×430 floor the search, a result minimum, and the strip are taller than the panel body, so the strip was clipped and could not be scrolled to. The strip stays under the rows, and the panel body keeps its one scrollbar.
- Calling `startResizeDragging` without `core:window:allow-start-resize-dragging`. `core:default` does not include it, and the drag is refused with no resize. A refused drag says so.

## Done when

The apps block is under the saved rows, the grip is on the outer corner of the open panel, Pair opens Connect when nothing is paired, Settings lands on Pair and can be switched from the tab strip, and leaving Settings returns the window to the size the layout pass had applied. `tests/companion-affordance.test.mjs` and `tests/preferences.test.mjs` hold that.
