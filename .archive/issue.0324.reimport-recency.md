---
issue: 324
title: "[N5] Refresh recency on re-import, and pick up provider renames"
state: done
opened: 2026-12-22
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/324
owner: github
arkitype: [03]
prerequisites: [issue.0008.upstream-renames.md, issue.0096.import-completeness.md]
---

# Refresh recency on re-import

GitHub issue 324 is the request. This file is the reading used while building it.

## What was wrong

A re-imported chat with the same title and project was dropped twice: `merge_chats` never passed it
on, and `write_import_item` ignored its newer time. Active chats sank below ones that were renamed.

## What was built

- A newer `updated` is written even when nothing else changed. An older one never is. The row is
  still counted as `skipped`, so the import report reads as before.
- `merge_chats` leaves a title with `titleEditedByUser` alone. The store already did, but the merge
  counted it as renamed and sent the window the provider's title.
- A scanner sends no `updated` when the list gives no time. It sent the time of the import.
- The window says "Filed" only for a chat that gained a project.

## Ruled out

- **The time of the import as activity.** Every gem, and every row without a time, would go to the
  top on each run.
- **Taking a title from a read older than the row.** It cannot be told from a stale copy. So a chat
  opened from Orbiter and then renamed at the provider keeps its old name until the provider's time
  passes that opening.
- **A separate count for moved chats.** It is not something to act on, and Orbiter Link would have to
  change to show it.
