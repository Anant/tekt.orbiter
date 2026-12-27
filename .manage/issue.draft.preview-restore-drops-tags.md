---
issue: draft
title: Restore in the browser preview loses tags on entries that already exist
state: open
opened: 2026-12-26
closed:
github:
owner: file
arkitype: [02, 03]
prerequisites: []
---

# Restore in the browser preview loses tags on entries that already exist

## What

When the browser preview is bound to Orbiter's workspace, `restoreItems` adds a backup's tags to
existing entries in memory only. The workspace save skips tag updates for entries that already
exist (`store.rs`), so the restored tags are gone after a reload. The desktop restore
(`restore_index`) is not affected: it writes through SQLite. Raised in review of #389 and not fixed
there.

## Why it matters

#326 is done when restore reproduces every tag. In the preview it reports them as filled and then
loses them, with no error.

## Ruled out

Nothing yet. Read the trap in `CLAUDE.md` first: the window and the service write the same storage,
and a writer must keep what it has not seen. The save may be skipping tags for that reason.

## Done when

A restore from the bound preview leaves the backup's tags on existing entries after a reload, and a
test covers it.
