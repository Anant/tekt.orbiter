---
issue: 273
title: "[QA] Apps chooser pushed below results and hidden until window resize"
state: done
opened: 2026-12-21
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/273
owner: github
arkitype: [04]
prerequisites: []
---

# Apps chooser hidden until the window is resized

GitHub issue #273. Reported by Rahul on `dev-latest` (0.3.0-dev.1). This file is our reading of it.

## What

In the main Orbiter window, Find and Projects put the Apps chips under the saved list. On the
default open size the chips sit below the fold and do not appear until the window is resized.

The list was meant to scroll and the chips to stay at the bottom of the panel
(`.arkitype/04-interface.md`, `find_and_projects.apps_filter`). The flex rule that does that
gave the results a `min-height` of 88px and left the panel body scrolling. On a 330×430 or
330×460 open window the search field, the two chip rows, that 88px list, and the wrapping Apps
chips are taller than the body, so the chips land below the visible panel. Making the window
taller is what brought them back.

The 330×430 floor stays. Compact Find tightens that chrome, keeps the chips on one scrolling
row, and lets the list take whatever height remains.

## Why it matters

The chips are how you change which tool the list is showing. If they are off screen, Find looks
like it has no app filter, and a resize is not a control anyone should have to discover.

## Ruled out

- Raising the open window's floor so the old 88px list and the wrapping chips both fit. The
  330×430 floor is what keeps the companion off the work on a short screen (#4, #98).
- Changing the robot stage to buy Find more room. Placement reads that height; a mismatch is
  what walked the robot.
- Moving the Apps chips back above the list. The saved rows are what the panel is for; that
  order was the #150 fix.
- Leaving the chips below a scrolling body and telling people to scroll. The chips stay at the
  bottom of the panel, on screen, without a resize.

## Done when

Find and Projects show the Apps chips in the default open layout, including the 330×430 floor,
without a manual resize. The list still scrolls. `pnpm build` and `pnpm test` pass.
