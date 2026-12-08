# Rename queue

Orbiter queues a rename. Orbiter Link, in the person's own signed-in browser, applies it and reports
what happened. Orbiter does not open a browser, does not click a provider page, and does not hold
cookies. This is the contract for [issue #76](https://github.com/Anant/tekt.orbiter/issues/76).

The channel is the companion that is already paired: `http://127.0.0.1:<port>` where `<port>` is
the first free port of **41479, 41480, 41481, 41482, 41483**. The process binds `127.0.0.1` only.

## Auth

```http
Authorization: Bearer <pairing token>
```

The token is the one `GET /pair` returns during the 60-second window the person opens from
Preferences. The same token authorises `POST /chats`.

- A browser-extension `Origin` (`chrome-extension://…` or `moz-extension://…`) is accepted.
- No `Origin` is accepted. That is Firefox's extension, and it is also a local program.
- Any other `Origin`, including a web page, is **403** even when the bearer token is correct.
- A missing or wrong token is **401**.
- `Host` must be `127.0.0.1` or `localhost` (with or without the port). Anything else is **403**.

`GET /`, `GET /health`, and `GET /pair` are unchanged and are not part of this queue.

## Record

```json
{
  "id": "rn-0123abcd0123abcd",
  "itemId": "the saved chat id",
  "url": "https://chatgpt.com/c/…",
  "provider": "chatgpt",
  "title": "the new title",
  "status": "queued",
  "reason": "",
  "created": 0,
  "updated": 0
}
```

`created` and `updated` are unix milliseconds. `provider` is `chatgpt`, `claude`, or `grok`.
`url` is the official https link already stored for that `itemId`. `title` is the new title,
1–120 characters.

Nothing in the record is chat content, a cookie, or a key. A request that includes a field named
`messages`, `content`, `body`, `cookies`, `cookie`, `token`, `password`, `apiKey`, `api_key`,
`authorization`, or `secret` is refused. That check is on the MCP tools. The HTTP body for claim
and result is only `id`, `status`, and `reason`.

## Status

`queued` → `running` → one of `waiting_for_user`, `applied`, `skipped`, `failed`, `stopped`.

`waiting_for_user` can later become `applied`, `skipped`, `failed`, or `stopped`.
`applied`, `skipped`, `failed`, and `stopped` are final. Repeating the same final status returns
the same row. A different final status is **409**.

`failed`, `skipped`, `waiting_for_user`, and `stopped` require a `reason` (at most 240 characters).
`applied` may omit it.

## HTTP

### `GET /renames`

Optional `?status=queued` (or any status above). Unknown status is **400**, and the body names
the statuses Orbiter knows.

```json
{ "renames": [ /* records */ ] }
```

### `POST /renames/claim`

```json
{ "id": "rn-…" }
```

Only a `queued` row becomes `running`. Anything else is **409** and names the current status.
Two callers cannot both claim it: the update is conditional.

```json
{ "rename": { /* record, status running */ } }
```

### `POST /renames/result`

```json
{ "id": "rn-…", "status": "applied", "reason": "" }
```

The row must already be `running` or `waiting_for_user`. A `queued` row is **409** telling the
caller to claim it first.

When `status` is `applied`, Orbiter sets the saved title to `title` and moves `updated` forward,
so a window that still has the old title does not write it back. The window is told with the
existing `chats-added` event.

```json
{ "rename": { /* record */ } }
```

## MCP

The same queue is how an assistant files work. stdio: run `orbiter mcp` (or `orbit mcp`).
HTTP: `POST /mcp` with one JSON-RPC object, same bearer token. That POST is Streamable HTTP.
A request that carries an id is answered with JSON. A notification is **202** with an empty
body. There is no SSE stream.
`GET /mcp` is **405** and says so. Preferences copies the loopback URL and, separately, the
connection JSON. The steps for each client are in [INSTALL.md](../INSTALL.md).

| Tool | What it does |
| --- | --- |
| `index_list` | `{ provider?, type?: "chat"\|"project", limit? }` → `{ items }` |
| `index_search` | `{ query, provider?, limit? }` → `{ items }` |
| `propose_renames` | `{ renames: [{ itemId, url, provider, title \| newTitle }] }` → `{ queued }` |
| `queue_renames` | The same operation as `propose_renames`. |
| `rename_status` | `{ id?, status? }` → `{ renames }` |
| `item_tag` | `{ itemId, tag \| tags, action?: "add"\|"remove"\|"set" }` → `{ item }` |

`limit` defaults to 50 and cannot exceed 200. An empty `propose_renames` list is an error, and
one bad entry queues none of the batch.

Each public item is only `id`, `type`, `title`, `provider`, `url`, `note`, `pinned`,
`updated`, `projectId`, `tags`. Notes are the person's own notes. Tags live in `item_tags`, not
in the note.

A rename is rejected, and nothing is queued, when:

- the item id is not in the index
- `url` or `provider` does not match the saved row
- the link is not `https` on `claude.ai`, `chatgpt.com`, or `grok.com`
- the provider is `codex` or `claude-code` (those are local tools, not a page to rename)
- the title is already the saved title
- that item already has a rename in `queued`, `running`, or `waiting_for_user`
- the same item appears twice in one batch

## What #76 implements

A consumer in Orbiter Link, not in Orbiter:

1. Poll `GET /renames?status=queued` while the person is present.
2. Show the planned titles. **Approve all** or approve one at a time. Do not claim a row the
   person has not accepted.
3. `POST /renames/claim` for an accepted row, then show a visible running state and a **Stop**
   control. Stop reports `stopped` with a reason.
4. On `chatgpt.com` and `claude.ai` only, use the site's own rename control for that `url`.
   `grok` may be queued; applying it is not part of #76 unless you add it on purpose.
5. Rate limit and back off. On a captcha, login, or 2FA, stop and
   `POST /renames/result` with `waiting_for_user` and a reason. Do not solve it.
6. Report each row: `applied`, `skipped`, or `failed`, with a reason when it is not `applied`.
7. Do not send chat content, cookies, or keys in any of these bodies.

The stub in `browser-extension/renames.js` only does step 1's count, from the popup, and the
text says nothing has been renamed. It does not call claim or result. Replace that with the
consumer above; do not keep the stub as the thing that applies renames.

## Ruled out

- Orbiter launching or attaching to a browser to perform the rename.
- A bundled browser, a remote browser, or a saved cookie.
- Returning or storing message content.
- Binding this port on anything but `127.0.0.1`.
- Letting a web page call the queue, even with a stolen token, because the `Origin` check stays.
