---
issue: 323
title: "[N4] Require a token on the workspace API"
state: done
opened: 2026-12-22
closed: 2026-12-27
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

- Every path but `/health` and `/proof` answers 401 without a valid bearer token. The check is ahead of the
  route table and the body, so nothing is read, written or announced, and a route added later is
  refused until someone exempts it.
- The token is checked again under the database lock that each read or write uses. Forget pairing
  replaces it under that same lock, so a write it overtakes is refused, for the workspace and for
  message text.
- Three credentials are valid for `/workspace`:
  - **The window's.** Made at each launch, held in memory, and handed over by the
    `workspace_access` command, which replaces `workspace_port`.
  - **The preview's key**, an HMAC of the pairing token over the port and a public id made at each
    launch. It ends with the launch, and with Forget pairing.
  - **The pairing token**, for any other client. Forget pairing revokes it.
- The preview never sends the pairing token. Any program can answer `/health`, so it first asks
  `GET /proof?nonce=` for an HMAC of a new nonce, and sends nothing to a program that cannot give it.
  It goes on to the next port, because Orbiter may be behind the one that took the first.
- Message text (`/message-text`, `/recall`) still takes only the pairing token, and its preflight
  still does not allow `Authorization` (#329).
- `pnpm dev` in a browser is a paired client. Open `http://127.0.0.1:1420/#token=<pairing token>`;
  the token is in Settings → Browser & MCP → Copy connection JSON. The page takes it out of the address
  and keeps it for that tab. Without one, or when nothing there can prove it holds that
  token, the preview uses its own copy and its caption says why.

Orbiter Link and MCP use the companion service, which already needed the token. They do not change.

## Ruled out

- **Giving the window the pairing token.** That token also opens message text, MCP and the
  companion service. Forget pairing would also cut the window off in the middle of a session.
- **Handing a token to a page that asks**, in `/health`, a `/pair` route here, or the Vite server.
  Any page on `localhost` could ask too, which is the hole being closed.
- **Trusting a `tauri://` origin instead of a token.** A local program can send any `Origin`.
- **A token in the query string.** It ends up in logs and history. The preview's is a fragment,
  which is not sent to a server.
- **A proof that does not name the port.** A program on 41489 could pass the nonce to Orbiter on
  41490 and return its answer. The port is the one Orbiter bound, not the one in `Host`.
- **Sending the pairing token once the proof is good.** The preview asks every two seconds, and
  another program can take the port when Orbiter quits.
- **Requiring a token on `/health`.** A client has to find the port before it presents one. It
  answers `{ "workspace": true }` and nothing else.

## Not closed by this

A program running as the same user can read the pairing token from Orbiter's database file, or read
the index there directly. The token stops web pages, and programs that cannot
read that file.

A program that takes the port while a preview is open, after Orbiter quits, is sent the preview's next
save before the preview knows. It holds what is in that tab, and a key that no longer works.

## Done when

- A request without a valid token is refused, and a refused write changes nothing.
- A program that imitates Orbiter's port is never sent the pairing token.
- A write that Forget pairing overtakes is refused.
- The window, and a client holding the pairing token, read and save as before.
