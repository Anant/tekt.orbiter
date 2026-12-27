---
issue: 89
title: First-run setup for anyone
state: done
opened: 2026-12-07
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/89
owner: github
arkitype: [03, 04]
prerequisites: [issue.0075.installable-build.md, issue.0088.copyable-mcp-link.md]
---

# Settings Connect is a dismissible checklist

The GitHub issue is the request. This file records the reading used while building the part
that lives in Settings.

## What the panel shows

Setup → Connect is a four-step checklist: install Orbiter Link, pair, import, and an optional
assistant. It is not a modal. Dismiss hides that exact remaining set and leaves the rest of
Settings usable. A later step opening again (a browser unpaired, or Claude Desktop going stale
or unreadable) shows it again. Show checklist opens it when it is hidden.

The marks follow the companion and the index. Pairing is polled while the checklist is up and
no browser is paired. The import count follows the index. The assistant mark follows a read of
Claude Desktop's config: unchecked, missing, valid, stale, malformed, or repaired.

Check and repair is the only write. It is Claude Desktop's stdio entry (`command` plus
`args: ["mcp"]`). A timestamped backup is written and checked against the current bytes before
those bytes are replaced. A file that is not a JSON object, or whose `mcpServers` is not an
object, is left unchanged and no backup is written. A valid entry is left unchanged. ChatGPT,
Cursor, Grok, Grok Bot, and Claude Code get copy-only guidance. Nothing writes their files.

## Ruled out

- Writing the pairing token into the stdio config, including a URL or Authorization header that
  was pasted there earlier. Repair removes those keys from the Orbiter entry.
- Writing any other client's config. Copy puts the token on the clipboard and nowhere else.
- A blocking first-run gate, including one on the New chat screen. Dismiss is the way out.
- Store submission. Packaging and listing stay with the install-page and extension work.
- Guessing that an extension is installed before it has paired. Pairing is the only signal.

## Done when

The checklist moves as pairing and the index move, each assistant status has its own mark, a
Rust test sees the backup on disk while the config still has its old bytes, and a malformed
file is unchanged after repair. `pnpm test` and `cargo test` cover that. A signed-in walk of
the desktop window is for Rahul.
