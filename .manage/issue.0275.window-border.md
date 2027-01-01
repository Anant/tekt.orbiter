---
issue: 275
title: window border
state: open
opened: 2026-12-30
closed:
github: https://github.com/Anant/tekt.orbiter/issues/275
arkitype: []
prerequisites: []
---

# window border

## What
Remove the native rail outline and request no compositor border on Windows 11.

## Why it matters
The line remains visible even with decorations and shadows disabled.

## Ruled out
Disabling resizing breaks setSize. Adjusting GTK geometry cannot remove a painted line.

## Done when
Check the floating, compact and left and right docked rail against a contrasting desktop. Verify resizing and internal dividers.
