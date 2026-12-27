---
issue: 74
title: Expose an MCP server so assistants can organize, catalog, and query the index
state: done
opened: 2026-12-05
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/74
owner: github
arkitype: [01, 03]
prerequisites: [issue.0006.per-item-storage.md]
---

# Local MCP over the index

## What landed on the integration branch

Orbit speaks MCP in two ways, both local:

- **stdio**, `orbit mcp` / `orbiter mcp`, for Claude Desktop. The process exits before Tauri
  starts, so it does not open a second window.
- **`POST /mcp`** on the companion already bound to `127.0.0.1`, one JSON-RPC body, no SSE
  stream. Auth is the Orbit Link pairing token. A web-page origin is refused even with the token.

Tools in this slice: `index_list`, `index_search`, `propose_renames`, `queue_renames` (the same
operation), `rename_status`, `item_tag`. Results are an allowlist: id, type, title, provider, url,
folder, note, pinned, updated, projectId, tags. Argument names that would carry a transcript, a
cookie, or a key are refused.

`orbiter mcp install` and Preferences → Claude Desktop write the `Orbiter` entry into
`claude_desktop_config.json` after copying the previous file. The token is not put in that file.

## Ruled out

- `catalog_start`, `catalog_status`, and `catalog_stop` from the GitHub issue text. This slice
  queues renames instead, which is what the installable build needs for #76. Catalog runs are a
  later tool on the same server, not a second server.
- Streamable HTTP SSE. `GET /mcp` answers 405 and names stdio. A client that only speaks SSE is
  not served.
- Putting the pairing token in the Claude Desktop config. The stdio process reads the local
  database. Writing the token into a file the person may sync was the obvious way and it was
  rejected.
- Any tool that returns message content, cookies, or keys.

## Done when

An MCP client on this machine can list and search the index, tag an item, and queue a rename,
and a test shows the result has none of the banned fields. That is covered by `cargo test`.
The central multi-user half of the older draft stays out of this issue.
