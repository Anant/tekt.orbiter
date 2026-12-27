---
issue: 117
title: Find popup spacing under the search box and filter chips
state: done
opened: 2026-12-09
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/117
owner: github
arkitype: [04]
prerequisites: []
---

# Breathing room under Find's search box and chips

## What

Reported on v0.3.0-alpha.4, Windows. In the Find / Projects panel the search field, the
All / Chats / Projects chips, the provider chips, and the first result sit on top of each
other. Measured on the compact window (330px, the width that layout uses below 480): 0px
under the search box, 16px under the provider chips. Orbiter Link's popup has the same
stack: 10px under the field, 12px under the chips.

The scope row landed with `margin: 0 0 8px`, so it sits against the search box. The compact
rule then shrank the provider row from `15px 0 23px` to `12px 0 16px`.

## Why it matters

The chips are how you change what the list is showing. When they touch the field above and
the list below, the three regions read as one block, and the first result is easy to hit
while reaching for a chip.

## Ruled out

- A new pixel such as 14, 18, 20, or keeping 23. The panel already steps 4 / 8 / 12 / 16.
  The room under the chips is the next step, 24 (`--space-5`). The old 23px was the one-off.
- Leaving the compact override in place. It bought the short window another row of results.
  The list scrolls. The crush was the bug.
- Loosening result rows. One line per entry stays. The new room is above the section label,
  not inside the list.
- One stylesheet shared with the popup. Orbiter Link keeps its own sheet and repeats the
  same custom properties, because the popup does not load `src/styles.css`.

## Done when

- 16px under the search box (`--space-4`) and 24px under the filter chips (`--space-5`),
  on the desktop panel and in the popup, including when a chip row wraps.
- Those two gaps are the custom properties, not raw pixels.
