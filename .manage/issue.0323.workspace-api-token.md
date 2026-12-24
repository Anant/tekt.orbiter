---
issue: 323
title: "[N4] Require a token on the workspace API"
state: in-progress
opened: 2026-12-22
closed:
github: https://github.com/Anant/tekt.orbiter/issues/323
owner: github
arkitype: [01, 03]
prerequisites: [issue.0007.workspace-api.md, issue.0329.message-text-index.md]
---

# Require a token on the workspace API

GitHub issue 323 is the request. This file is the reading used while building it.

## What was wrong

Ports 41489–41493 answered any local program, and any page served from `localhost`, with no
credential. Either could read or replace the whole index.

## What was built

- Every path but `/health` answers 401 without a valid bearer token. The check is ahead of the
  route table and the body, so nothing is read, written or announced, and a route added later is
  refused until someone exempts it.
- Two tokens are valid for `/workspace`:
  - **The window's.** Made at each launch, held in memory, and handed over by the
    `workspace_access` command, which replaces `workspace_port`.
  - **The pairing token**, for any other client. Forget pairing revokes it.
- Message text (`/message-text`, `/recall`) still takes only the pairing token, and its preflight
  still does not allow `Authorization` (#329).
- `pnpm dev` in a browser is a paired client. Open `http://127.0.0.1:1420/#token=<pairing token>`;
  the token is in Settings → Browser & MCP → Copy connection JSON. The page takes it out of the address
  and keeps it for that tab. Without one, the preview uses its own copy and its caption says why.

Orbiter Link and MCP use the companion service, which already needed the token. They do not change.

## Ruled out

- **Giving the window the pairing token.** That token also opens message text, MCP and the
  companion service. Forget pairing would also cut the window off in the middle of a session.
- **Handing a token to a page that asks**, in `/health`, a `/pair` route here, or the Vite server.
  Any page on `localhost` could ask too, which is the hole being closed.
- **Trusting a `tauri://` origin instead of a token.** A local program can send any `Origin`.
- **A token in the query string.** It ends up in logs and history. The preview's is a fragment,
  which is not sent to a server.
- **Requiring a token on `/health`.** A client has to find the port before it presents one. It
  answers `{ "workspace": true }` and nothing else.

## Not closed by this

A program running as the same user can read the pairing token from Orbiter's database file, or read
the index there directly. The token stops web pages, and programs that cannot
read that file.

## Done when

- A request without a valid token is refused, and a refused write changes nothing.
- The window, and a client holding the pairing token, read and save as before.
