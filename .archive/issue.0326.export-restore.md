---
issue: 326
title: "[N7] Export to Markdown, CSV and JSON, and restore"
state: done
opened: 2026-12-22
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/326
owner: github
arkitype: [02, 03, 04]
prerequisites: []
---

# Export to Markdown, CSV and JSON, and restore

GitHub issue 326 is the request. This file is the reading used while building it.
Spec: `docs/issues/158-p12-index-export.md`. Roadmap N7.

## What

JSON backup already exists. A person still cannot leave with a readable copy, and restore
does not put notes, tags, pins and accounts back without treating two accounts as one row.

- Export the L0 index to Markdown, CSV and versioned JSON. Message text stays out.
- Restore from Orbiter JSON. Merge by id, then by provider + URL + account. Keep rows the
  backup does not mention. Never move a row to another account, and never treat the same
  URL on two accounts as one row.
- Settings offers Export Markdown, Export CSV, Export JSON and Restore.
- Document the SQLite schema.

## Ruled out

- Netscape bookmarks HTML and MCP `index_export` in this change. The issue asks for
  Markdown, CSV, JSON, restore and a documented schema.
- Restoring message text, pairing tokens, or window position from another machine.
- Replacing the live workspace with the backup. Principle 7: keep what the backup has not
  mentioned.
- Matching two rows only because they share a URL.

## Done when

- Export then restore reproduces every row, note, tag, pin and account on a clean machine.
- The SQLite schema is documented.
- Restore does not clobber or duplicate rows across accounts.

## Where it stands (2026-12-26)

Merged to `dev` in #389. Review fixes went in with it: formula cells are inert in CSV, Markdown
escapes `<` and encodes `(` in links, restore matches the backup's own id before link and account,
and a backup taken after a failed save is written from the window. Not yet done by hand: export on
one machine and restore on a clean one. Open: `issue.draft.preview-restore-drops-tags.md`.
