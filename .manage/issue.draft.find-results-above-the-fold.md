---
issue: draft
title: Find shows results at the default widget size
state: in-progress
opened: 2026-12-23
closed:
github:
owner: file
arkitype: [04]
prerequisites: []
---

# Find shows results at the default widget size

## What

At the default 620×540 window the open panel is 277px tall. Find and Projects stacked seven rows of
chrome on it — heading, search box, scope, sort, section label, Apps, footer — which came to 339px,
so no saved row was on screen until the widget was resized. At the 330×430 floor it was one cut-off
row.

The list view is now one search line, one control bar, the rows, and the footer: 123px of chrome.

- No heading. The pill already says Find or Projects. New chat, a project and Settings keep theirs.
- The count sits in the search box ("148 saved", "19 of 148"), and Collapse sits beside it.
- Scope, sort and Save chat share one bar.
- The Apps chips are in the footer, in place of LOCAL WORKSPACE and the saved count.
- The `>` hint is one line, and only there while a prompt is typed.
- A row is one line, 30px (28 compact): icon, title, then service, browser and note.
- The footer is slimmer in every view, so it does not jump between them.

| Window | Whole rows before | Whole rows now |
| --- | --- | --- |
| 620×540, the default | 0 | 5 |
| 620×520, on a 600px-high work area | 3 | 8 |
| 330×430, the floor | 0 | 5 |
| 512×760, resized by hand | 3 | 12 |

At 125% UI scale the default window shows three whole rows.

A window resized by hand picks its layout from that size. The layout came from the monitor alone, so
330×430 on a normal screen kept the 185px robot and showed one row (Devin Review on #357). Any open
window shorter than 540px now gets the 100px robot, straight after the resize and on every reopen.

## Why it matters

Finding saved work is what the panel is for. Having to resize it on every open makes the default
size useless.

## Ruled out

- A taller default window. The footprint keeps the companion off the work under it (#4, #98), and a
  taller window would only have hidden the same chrome.
- A smaller robot stage. Placement reads that height, and a mismatch is what walked the robot.
- Moving the Apps chips above the list, into the control bar. Rows come first (#150), the chips stay
  on screen without a resize (#273), and one bar cannot hold ten chips at 330px. The footer does both.
- The 16px and 24px gaps of #117 in this panel. The chips no longer touch the box or the first row;
  they have 8px on each side. Orbiter Link's popup keeps the #117 spacing.
- "Saved chat" on every row. The icon says chat, project or bot, and the tooltip says it in words.
- Deciding icon-only labels by the `compact` class. A short screen is compact with a 620-wide window,
  so the window's width decides.

- Shrinking the closed window to match a small open one. It keeps the size the monitor gives it, so
  closing puts the robot back where it was opened from.

## Done when

`tests/find-layout.test.mjs` holds five whole rows at the default size and at the floor, four while
the `>` hint is showing, and nothing cut off or outside the panel, in headless Chrome.

Left to check: a native window on Windows, macOS and Linux. The README screenshots of Find still
show the old layout.
