---
issue: 88
title: Make Orbiter's local MCP connection copyable and usable beyond Claude Desktop
state: done
opened: 2026-12-07
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/88
owner: github
arkitype: [01, 03, 04]
prerequisites: [issue.0074.local-mcp.md, issue.0087.preferences-groups.md]
---

# A copyable loopback MCP URL

## Reading

The URL a person copies is `http://127.0.0.1:<port>/mcp`. It has no pairing token, so pasting it
into a URL field does not put the credential in a client log or a file. **Copy connection JSON**
is the action that includes the token, in `headers.Authorization`, because that button is the
explicit copy. The copy does not write that JSON to disk. The token already lives in Orbit's
database, which is how `orbiter mcp` and the copy action read it. Claude Desktop stays on stdio: Connect with
Claude still runs `orbiter mcp install`, which does not put the token in
`claude_desktop_config.json`.

The transport is Streamable HTTP. `POST /mcp` takes one JSON-RPC object. A request that carries
an id is answered with JSON. A notification is **202** with an empty body.
`GET /mcp` stays **405**. There is no event stream. The bind stays `127.0.0.1`. A web origin is
still refused with a correct token. A token in the query string is not a credential.

Auth on `POST /mcp` finishes before the database lock. Token rotation takes the token lock and
then the database; the other order deadlocks Forget pairing against an in-flight MCP call.
Forget pairing stays enabled whenever the companion is running, including when no browser is
paired, because a copied connection holds the same token. The URL is the port in use now. A
client that keeps posting to an old port sends the token to whatever answers there, so the
setup page says to copy again when the port changes.

A URL client that sends `Accept: application/json, text/event-stream` and the bearer token can
`initialize` and call `index_search`. That is the shape Cursor, the ChatGPT desktop app, and
Grok Build use. The test speaks it over a real loopback socket. Grok Bot's connectors run on
another computer, so the loopback URL cannot reach them, and the port is not opened to make it
so. INSTALL.md says that, and gives a snippet for each client that can connect.

## Ruled out

- Putting the pairing token in the copied URL, or accepting it from the query string.
- Binding `0.0.0.0`, a LAN address, or a tunnel so a cloud client can connect.
- An SSE stream on `GET /mcp`. A client that only speaks the old event stream is still not served.
- Writing the connection JSON, or the token, into Claude Desktop's config or any other file.
- Favouring one provider in the setup page. Claude, ChatGPT, Grok, Grok Bot, and Cursor each
  have a section. The snippets use `<pairing token>` rather than a real token.

## Done when

Preferences can copy the URL and the connection JSON, a non-Claude Streamable HTTP client can
search the index on loopback, Claude Desktop's stdio install is unchanged, and INSTALL.md
describes the transport. `cargo test` covers the socket client and the token staying out of the
URL. `tests/preferences.test.mjs` covers which button copies which string.
