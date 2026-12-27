---
issue: 286
title: "[UI Bug] Empty dark horizontal bar sometimes stays stuck below the collapsed pill"
state: done
opened: 2026-12-21
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/286
owner: github
arkitype: [04]
prerequisites: []
---

# No panel bar under a closed pill

The GitHub issue is the report. This is the same leftover panel as #277.

## What

Collapsed, the companion is the robot and the pill. An empty rounded dark bar can remain under the pill: the panel chrome still laid out at a sliver of height, or the shell still using the collapsed viewport after the window has grown. Closing a view has to unmount the panel and return the window to the collapsed bounds. An open view has to paint the shell at the open height, never at the collapsed one.

## Ruled out

- Leaving an empty panel mounted at zero content with its background, border, and shadow.
- Treating the Pair sliver and this bar as separate layout bugs. Both are the panel drawn in a collapsed-height shell.

## Done when

A collapsed companion shows no bar under the pill. Pair opens Pairing in a full panel. The regression test covers both.
