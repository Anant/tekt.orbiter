# Provider web endpoints — what is known

Orbiter's history import calls the endpoints each provider's own sidebar calls, through the session
already in the user's browser. These are **internal and undocumented**. They change without notice.
This note records what has actually been observed, so a future failure can be compared against a
baseline instead of re-guessed.

Status vocabulary: `observed` — seen to work against a live account on this machine.
`documented` — described in public open-source clients. `guess` — pattern-matched, never confirmed.

## Claude (`claude.ai`)

```yaml
organizations:
  path: /api/organizations
  status: observed
  note: >
    Returns several organizations for a normal account — a Console/API one beside the claude.ai
    one. Only some serve a chat list; the others answer 403. Taking the first row with a uuid is
    the trap that made the first import fail with "signed-out". Orbiter tries every organization,
    chat-capable (capabilities includes "chat") first, and keeps whatever answers.
  corroboration: https://github.com/st1vms/unofficial-claude-api/issues/23
chats:
  path: /api/organizations/{org_uuid}/chat_conversations?limit=100&offset={n}
  status: observed
  shape: a bare JSON array per page
  observed_run: offset 0,100,200,300,400 -> 100,100,100,100,37 = 437 conversations
  observed_run_2: 2026-10-28, offset 0..400 -> 100,100,100,100,47 = 447 conversations
  caveat: >
    The rows are not all the same shape. Some pages arrive with the keys in insertion order
    (uuid, name, summary, ...) and others alphabetically, carrying extra ones
    (current_leaf_message_uuid, platform, project). The import report prints only a row's first
    14 keys, so on an alphabetical page "uuid" sorts last and falls off the end, and the row
    reads as though it has no id. It has one. Do not take a short key list for a missing field.
  link: https://claude.ai/chat/{uuid}
projects:
  path: /api/organizations/{org_uuid}/projects?limit=100&offset=0
  status: observed
  shape: array(34) on 2026-10-19, array(43) on 2026-10-28
  settled: >
    The rows do carry archived_at, next to an archiver field — read off the trace of the
    2026-10-28 run. 13 rows were skipped on both runs (34 -> 21, then 43 -> 30), so the nine
    projects added in between were all unarchived. The archive guess was right; issue 13 closed.
  link: https://claude.ai/project/{uuid}
project_link_on_a_chat:
  fields_tried: [project_uuid, project_id, project.uuid, project.id]
  status: observed
  note: >
    Chat rows carry project_uuid; an alphabetical page carries project as well. 411 of 448 Claude
    chats were filed under a project on 2026-10-28, and no link pointed at a project that had not
    also been imported.
```

## ChatGPT (`chatgpt.com`)

```yaml
session:
  path: /api/auth/session
  status: observed
  yields: accessToken, sent as Authorization: Bearer
chats:
  path: /backend-api/conversations?offset={n}&limit=100&order=updated
  status: observed
  shape: { items, total, limit, offset }
  note: limit is capped at 100. 429 is a real risk on a large account; pace the walk.
  observed_run: 7 pages -> 618 conversations
  observed_run_2: 2026-10-28, offset 0..600 -> 623 conversations
  link: https://chatgpt.com/c/{id}
projects:
  path: /backend-api/gizmos/snorlax/sidebar
  fallback: /backend-api/gizmos/bootstrap
  status: observed (returns data), shape partly guess
  shape: { items, cursor }
  note: >
    CURSOR-PAGED, not offset-paged. Calling it once is why an early import found exactly 5
    projects and stopped.
  observed_run: >
    2026-10-28: ?cursor={opaque} walked 7 pages to the end and stored 34 projects, against 5 when
    only the first page was read. The parameter name is confirmed by the walk itself — every page
    came back with a different cursor and the last came back without one.
  accepts_only: >
    ids beginning "g-p-" are projects. A gizmo in the same response whose id does not
    (observed shape `g-` plus the rest, as in `g-abc`) is a custom bot. It is saved as a
    project with the tag `bot` and the link `https://chatgpt.com/g/{id}` — the same `/g/`
    path a project uses, without `/project`. No second request is made. A chat is filed
    under that bot only when the sidebar named it. A gizmo id the sidebar did not name is
    counted in the import note and left unfiled.
project_link_on_a_chat:
  fields_tried: [gizmo_id, conversation_origin.gizmo_id, conversation_origin.id]
  status: observed
  rule: a value starting "g-p-" is a project. Any other gizmo id files the chat only when that bot was in the sidebar list above.
  note: >
    Conversation rows carry gizmo_id. 406 of 623 ChatGPT chats were filed under a project on
    2026-10-28.
```

## Grok

Confirmed below means seen on a signed-in grok.com session on 2026-12-09 (keys and types only)
or read from the public `cdn.grok.com` bundle the same day. Inferred means the bundle names it
and the session did not return that case.

```yaml
auth:
  status: confirmed
  note: >
    Same-origin cookies. No Authorization header. The page also sends x-xai-request-id,
    baggage, and sentry-trace. Which of those are required was not tested. The scanner
    sends none of them, and retries a failed read once with x-xai-request-id set to a
    random UUID.
chats:
  path: /rest/app-chat/conversations?pageSize=60
  also: pageToken from the previous nextPageToken; workspaceId to list one project; excludeProjects=true for chats in no project
  paging: confirmed — a next page with pageToken worked
  status: confirmed
  shape: "{ conversations, nextPageToken, textSearchMatches }"
  accepts: conversationId, title, modifyTime, createTime, workspaceId, workspaces
  ignores: systemPromptName, kind, creationSource, starred, temporary, hasUnreadCheckin, mediaTypes, taskResult, latestAssetMetadata, and any message body
  link: https://grok.com/c/<conversationId>
  sweep: not swept
  note: >
    Do not call load-responses, response-node, or conversations_v2 for the import. Those carry
    message bodies. A chat is filed under a workspace only when that workspace was imported.
    Chats are not deleted against this list. A row does not record which account it came from,
    so a sweep of one signed-in session would remove another account's chats, including one
    that appears only inside a workspace. A repeated page token marks the read unfinished.
    A missing token is the end.
projects:
  path: /rest/workspaces?pageSize=50&orderBy=ORDER_BY_LAST_USE_TIME&kind=WORKSPACE_KIND_ALL
  shared: /rest/workspaces/shared?pageSize=50&orderBy=ORDER_BY_LAST_USE_TIME
  paging: >
    nextPageToken when present. A full page with no token is read again at pageSize 200.
    A repeated token stops the walk and marks the list unfinished. A short page with no
    token is the end.
  status: confirmed (own list and an empty shared list). The token and the larger page are inferred from the bundle plus the instruction to handle a token and otherwise raise pageSize.
  shape: "{ workspaces }"
  row: >
    workspaceId (UUID), name, createTime, lastUseTime, accessLevel, kind, viewCount,
    conversationsCreatedCount, cloneCount (those three are numeric strings), isPublic,
    conversationStarters (array; not stored — it can hold prompt text), shareDecisionTime
  detail: "GET /rest/workspaces/{workspaceId} adds isReadonly. Not called."
  link: https://grok.com/project/<workspaceId>
  sweep: not swept
  note: >
    Every row in the session was kind WORKSPACE_KIND_UNIFIED. A shareDecision of
    SHARE_DECISION_REJECTED is skipped; that value is from the sidebar bundle, and the
    session's shared list was empty. The detail route is not called. Owned and shared
    lists are read independently. If either fails or stops early, the project ids from
    that read are not treated as the whole set. Projects are not deleted against this
    list: a row does not record which account it came from, and a sweep would remove
    another account's projects. Chats are not deleted for the same reason.
bots:
  status: confirmed from the public bundle, 2026-12-09. Not yet seen on a live signed-in socket.
  socket: wss://grok.com/ws/bot/
  hello: "{ protocol_version: \"1.0.0\", kind: bot_client }"
  request: "{ jsonrpc: \"2.0\", id: \"1\", method: bot.roster, params: {} }"
  hello_ack: a frame that carries connection_id. A frame with method ping is answered with pong.
  shape: "{ agents, rememberedAtMs }"
  row: >
    agentId, name, status, viewerIsOwner, lastTurnAt (number, optional), avatarColor,
    avatarShape, hiddenFromSidebar, hasCustomImage. No prompt and no message preview.
    listAgents is a second command on the same socket and its rows carry lastMessagePreview,
    so the import does not call it.
  link: https://grok.com/bot/<agentId>
  kept: agentId, name, lastTurnAt. Saved as a project with the tag bot.
  skipped: hiddenFromSidebar true, and isGroup true when that key is present
  ruled_out: >
    A workspace kind does not select bots. The bundle's WORKSPACE_KIND values are
    UNSPECIFIED, IMAGINE, IMAGINE_ALL, UNIFIED, and ALL. A signed-in list with ALL was
    entirely UNIFIED, and /project/ versus /bot/ is workspaceId versus agentId, not a
    field on the workspace row. Guessing /bot/ for a workspace would open the wrong page.
    listTeamAgents is the team directory, not the sidebar. POST /rest/system-prompt/list
    carries prompt text and is not requested.
  chats: >
    A conversation row can carry botAgentId and kind CONVERSATION_KIND_BOT. The history
    view drops kind CONVERSATION_KIND_BOT from the main list, so the import always asks
    for kind=CONVERSATION_KIND_BOT, including when the roster imported no bots.
    A chat is filed under the bot only when that agent was in the roster. A botAgentId
    the roster did not name, including a hidden bot, is counted and left unfiled.
    The chat itself is still saved.
x.com/i/grok:
  status: not used
  note: >
    Older Grok surface. No list endpoint was observed on x.com, so the importer does not request
    that host. A chat that exists only there is still absent.
```

## Gemini (`gemini.google.com`)

Documented from public clients. Not confirmed on a signed-in session from this checkout.
Corroboration: [gemini-usage internals (April 2026)](https://github.com/EricAndrechek/gemini-usage/blob/main/_docs/GEMINI_API_INTERNALS.md),
[Gemini-Web2API protocol](https://github.com/Mag1cFall/Gemini-Web2API/blob/main/docs/protocol.md),
[HanaokaYuzu/Gemini-API](https://github.com/HanaokaYuzu/Gemini-API) (`MaZiqc` / `CNgdBe`),
and the chat-list pagination in [dotCipher/ai-vault](https://github.com/dotCipher/ai-vault/blob/3dde18d2/src/providers/gemini/index.ts).

```yaml
status: documented
auth:
  page: GET https://gemini.google.com/app
  note: >
    HTML, not JSON. The batchexecute token is "SNlM0e" (sent as form field at).
    The build label is "cfb2h" (query bl). The session id is "FdrFJe" (query f.sid).
    Cookies only. No Authorization header. f.sid and at are redacted in the import report.
    The default /app session is the one that is read. /u/N/ is another Google account and is
    not requested: a row does not record the account, so those lists are not swept either.
rpc: POST https://gemini.google.com/_/BardChatUi/data/batchexecute
query:
  rpcids: MaZiqc or CNgdBe
  source-path: /app
  bl: build label, omitted when the page did not carry one
  f.sid: session id, omitted when the page did not carry one
  hl: en
  _reqid: increments by 100000
  rt: c
headers:
  Content-Type: application/x-www-form-urlencoded;charset=UTF-8
  X-Same-Domain: "1"
  x-goog-ext-73010989-jspb: "[0]"
form: f.req=[[["RPC","PAYLOAD_JSON_STRING",null,"generic"]]]&at=TOKEN&
response: >
  )]}' then length-prefixed JSON frames. The wrb.fr tuple's third value is a JSON string,
  the inner list. Index 2 of that list is the rows. Index 1, when it is a string, is the
  next cursor. A bare array of rows is also accepted.
chats:
  rpc: MaZiqc
  first_payload: "[20, null, [0, null, 1]]"
  next_payload: "[20, cursor, [0, null, 1]]"
  pinned_payload: "[20, null, [1, null, 1]], then the same with a cursor"
  fallback_payload: "[200]"
  fallback_when: the first regular response is not a list. Not used when the list is empty, and not used for the pinned category.
  row: "[id, title, …, [epoch_seconds, nanos] at index 5]"
  id_shape: >
    The list id is c_ plus hex. The stored row id keeps it, with the underscore written as a
    hyphen, because a row id cannot contain _. The browser path drops the c_ prefix.
  link: https://gemini.google.com/app/{id without the c_ prefix}
  paging: >
    A new cursor is another page. The same cursor again stops the walk and marks the list
    unfinished. No cursor and a short page is the end. No cursor and a full page (20, or 200
    on the fallback) is treated as a cap and left unfinished.
  frames: >
    )]}' and then length-prefixed JSON frames: wrb.fr carries the list; di, af.httprm and e do not.
    What the length counts is disputed. A signed-in session (#170, 2026-12-23) reported UTF-8
    bytes. gemini_webapi reads it as UTF-16 units that include the newlines around the payload.
    The two differ on any title that is not ASCII, so a length is only a hint: a frame whose
    bytes are not whole JSON is found by matching the brackets of its wrb.fr tuple instead.
  signed_out: >
    /app is a 200 without SNlM0e and without the account id S06Grb. That is a sign-in failure, and
    the tab is tried next. S06Grb without SNlM0e is a key that moved, and says so.
  not_called: hNvQHb reads one chat and carries the message body. GzXR5e deletes a chat.
gems:
  rpc: CNgdBe
  payload: "[kind, [\"en\"], 0]"
  kinds_read: "2 custom, then 1 other gems on the account"
  kinds_not_read: "3 and 6 are Google's preset catalog, not gems the person made"
  row: "[id, [name, description, …], [instruction]]"
  ignored: description, instruction, and any other string that is not the id or the name
  skip: meta[16][0] >= 2 (read-only, migrated, or retired in the public client). A list whose index 4 state is >= 4 is retired as a whole.
  link: https://gemini.google.com/gem/{id}
  tag: bot
  paging: >
    Public clients request each kind once. A string cursor at index 1 is not followed: no
    client documented the next payload. The list is left unfinished and the report says so.
filing: >
  A chat is filed under a gem only when a nested string on the chat row equals a gem id this
  import already stored. The chat id and the title are not that string. No public note names
  the index, so this is a guess until a live row shows it.
sweep: not swept
projects: >
  No project list RPC was found. Tasks that the sidebar mixes into MaZiqc are not requested
  separately. The pagination payload above is the regular-conversation form.
verify:
  - GET /app while signed in, and that SNlM0e, cfb2h, and FdrFJe are still those keys
  - POST MaZiqc with [20, null, [0, null, 1]] for regular chats and [20, null, [1, null, 1]] for pinned, then each cursor form, and whether a full page without a cursor means the list ended
  - A list id c_<hex> opens at https://gemini.google.com/app/<hex>, without the c_ prefix
  - Whether [200] is still a working list, and whether it pages
  - POST CNgdBe kinds 2 and 1, and whether kind 1 is the person's gems or a catalog
  - The gem row's name index, the retired state, and https://gemini.google.com/gem/{id}
  - Which index on a chat row is the gem id, if any
  - Whether cookies from the extension are enough, or the in-page retry is what answers
  - Whether X-Same-Domain and x-goog-ext-73010989-jspb are required
  - hl=en and gem language ["en"] on an account whose UI language is not English
```

## Copilot (`copilot.microsoft.com`, `copilot.com`, `m365.cloud.microsoft`)

Documented from public clients. The redirect and the signed-out answers below were reported from a
signed-in session (#170, 2026-12-23); the list shapes are still not confirmed from this checkout.
The retired consumer list is still tried first by the worker. As of the AfterChat exporter's 1.25.0 note (2026-11-03)
the consumer history that replaced it is `POST /resources/app-shell-action` on `copilot.com`.
Microsoft 365 Copilot is a different sign-in on `m365.cloud.microsoft` and uses the same history
action against `POST /chat`. Both are read. Pages and notebooks are still not requested.
Corroboration: [Copilot-Tools-Gateway consumer history](https://github.com/yurilopes/Copilot-Tools-Gateway/blob/a185ae8b/src/copilot_tools_gateway/providers/consumer/history.py),
its [M365 history](https://github.com/yurilopes/Copilot-Tools-Gateway/blob/a185ae8b/src/copilot_tools_gateway/providers/m365/history.py),
and the AfterChat exporter's Copilot and M365 adapters
([source](https://greasyfork.org/en/scripts/589622-afterchat-llm-chat-exporter/code)).

```yaml
status: documented
hosts:
  copilot.com: the consumer site, and the first tab a retry opens
  m365.cloud.microsoft: the work sign-in
  copilot.microsoft.com: >
    Answers 301 to https://copilot.com/. A tab already open there is read. None is opened, because
    it would land on copilot.com.
signed_out: >
  A request is redirected to /login or login.microsoftonline.com, and a redirected POST comes back
  as 411 Length Required. All of those mean sign in. 411 means it on the Copilot hosts only.
agents:
  status: guess on copilot.com and m365.cloud.microsoft. No signed-in answer has been recorded.
  path: GET /c/api/agents?api-version=2, then GET /c/api/customgpts?api-version=2, on each host
  order: >
    copilot.com, then copilot.microsoft.com only when copilot.com has no list. Microsoft 365 is a
    separate sign-in and is always asked.
  link: https://{host}/agents/{id}
  stored_id: copilot-bot for the consumer hosts, copilot-m365-bot for the work host
  refused: >
    A 401 or 403 on one path does not stop the walk: the other path and the retired host are still
    asked, and the refusal is reported only when none of them answers. A 429 stops it.
  retry: >
    Each sign-in the worker could not read is retried in a tab on its own site. The one it did read
    is kept and gets no tab.
  missing: >
    A 404, or a page instead of JSON, is a host with no such list. It is not a sign-in failure.
chats:
  path: GET /c/api/conversations?api-version=2
  fallback: GET /c/api/conversations
  fallback_when: the versioned response is not a list. An HTTP error is not retried as the other URL.
  auth: >
    Same-origin cookies. No Authorization header is sent. Some clients also send a bearer
    captured from the page. That token is not scraped here.
  shape: "{ results, next } — items, conversations, value, or a bare array are also accepted"
  row: id or conversationId or currentConversationId, title, updatedAt or continuedAt or createdAt
  ignores: messages and any other field
  link: https://copilot.microsoft.com/chats/{id}
  paging: >
    next is a path or URL on copilot.microsoft.com whose path is exactly /c/api/conversations.
    /conversations/{id}/history is a transcript and is not followed. A missing next is the end.
    The same next again, or a next that leaves that path, stops the walk and leaves the list
    unfinished. The cursor query value is redacted in the report.
  stored_id: >
    The row id cannot contain _. '-' is written -0 and '_' is written -1, so chat-one and
    chat_one stay different rows. The URL keeps the original id.
  not_called: POST /c/api/start creates a conversation. /c/api/conversations/{id}/history carries the message body.
shell:
  status: documented, not observed on a signed-in session
  consumer: POST https://copilot.com/resources/app-shell-action
  m365: POST https://m365.cloud.microsoft/chat
  body: >
    { action: GetConversationPageHistoryList, syncState, conversationHistoryFilter: null,
    state.conversationPageHistoryList: { chats, syncState } }.
    enableLastMessage is not sent: it asks for the transcript. The chats echoed back are
    conversationId, chatName, and the two timestamps only.
  shape: store.conversationPageHistoryList.chats, syncState
  row: conversationId or id, chatName or title, updateTimeUtc or createTimeUtc
  ignores: messages, lastMessage, tone, and any other field
  link: https://copilot.com/chat/conversation/{id} or https://m365.cloud.microsoft/chat/conversation/{id}
  paging: >
    syncState is posted back to the same URL. It is not fetched as a URL, and it is not put in
    the query string, so the import report cannot carry it. An empty syncState is the end.
    The same syncState again stops the walk and leaves the list unfinished. A page that adds
    no new chat is the end of a cumulative list. A syncState longer than 4000 characters is
    not a cursor and is not sent back.
  stored_id: >
    copilot.com uses the consumer prefix, so a chat the retired list also named stays one row.
    Microsoft 365 uses the prefix copilot-m365, so the same id on the work host is a different row.
  not_called: >
    GET /chat/conversation/{id} is the transcript stream. x-streaming is not sent.
    Notebooks and Pages are not requested.
pages:
  status: not requested
  note: >
    Copilot Pages and notebooks are SharePoint Embedded storage. The Microsoft 365 chat list
    is a different call and is read. Nothing is guessed in place of Pages or notebooks.
sweep: not swept
verify:
  - GET /c/api/conversations?api-version=2 with the signed-in cookies, and whether that list is still there or the host now answers the shell history instead
  - POST GetConversationPageHistoryList on copilot.com and on m365.cloud.microsoft, signed in, and whether the worker fetch is enough or the in-page retry is what answers
  - Whether a 403 from the worker on m365.cloud.microsoft still needs the in-page retry when the retired list already returned chats
  - The chats/syncState field names, the id field, and the timestamp field
  - That a finished list returns an empty syncState, and that the echoed body has no message field
  - https://copilot.com/chat/conversation/{id} and https://m365.cloud.microsoft/chat/conversation/{id} open the conversations the lists named
  - New chat opens https://copilot.com/. Saved chats on copilot.microsoft.com still open where they were stored.
  - Whether /c/api/agents or /c/api/customgpts answers on copilot.com or m365.cloud.microsoft, and whether https://{host}/agents/{id} opens the agent
  - That no consumer list of Pages or notebooks appeared on these hosts
```

## How this was learned

Not by reading a spec — there isn't one. The sequence that worked:

1. Run the import from the extension, which records a trace of every request, its status, and the
   **field names** of the first row it held (never values — see principle 2).
2. Read that trace back out of the extension's own `storage.local`, and the result out of Orbiter's
   SQLite, instead of trusting the summary on screen.
3. Compare. "ChatGPT projects: one call, response held `items|cursor`, 5 rows stored" is the whole
   diagnosis of a cursor-paging bug, and it needs no access to anyone's account.

This is why the trace exists and why **Copy import report** is in the popup. Keep both.

## What issue 136's import log did not call

observed: 2026-12-10, from the report pasted on #136. The running report also lacked the footer
line Orbiter Link has appended since the provider-parity change, so that browser was not running
the extension that contains the Grok project, Grok bot, Gemini, and Copilot scanners.

```yaml
grok_chats:
  called: /rest/app-chat/conversations?pageSize=60
  twice: the same url again, with no pageToken
  rows: 11
  response_keys: conversations|textSearchMatches
  nextPageToken: absent
  note: >
    A missing token on a short page is the end. There was no second page to request.
    Pagination follows nextPageToken when the response carries one. A full page with no
    token is still the end for chats; projects retry a full page at a larger page size.
grok_projects_and_bots:
  called: nothing
  expected_when_the_scanners_run: >
    GET /rest/workspaces and /rest/workspaces/shared, then wss://grok.com/ws/bot/,
    then each workspace's chats (workspaceId) and kind=CONVERSATION_KIND_BOT.
    Those scanners run before Grok chats. Chats that exist only inside a project or a
    bot are not on the unscoped first page.
gemini_and_copilot:
  called: nothing
  note: >
    A full import writes a section for every scanner. One that does not run says why
    (the app is off, or permission to read that list was not granted) instead of
    leaving the provider out of the report.
```

## Gaps recorded 2026-12-09

These were checked against the code and this file. Nothing below was filled in by guessing.

```yaml
account:
  status: stored when the scanner can read a stable key
  note: >
    A row records `accountId` when the import read one: Claude organization uuid, ChatGPT
    `account.id` (or `user.id`), Grok `userId`, Gemini Gaia id `S06Grb`, Copilot `/c/api/user`
    id. Emails are not stored. A missing key means a sweep deletes nothing for that row.
desktop_apps:
  status: not probed
  note: >
    Open uses the official https URL. Orbiter does not look up an installed Claude, ChatGPT,
    Grok, Gemini, or Grok Bot binary, or a custom URL scheme. None has been recorded. The operating
    system may still hand that https URL to an app that registered for it.
claude_bots:
  status: no bot field observed on a chat row
  note: the fields used are uuid, name, summary, updated_at, created_at, and project_uuid
rename:
  status: queued, not applied
  note: >
    The queue accepts claude, chatgpt, and grok. Orbiter Link counts queued rows and does not
    apply them (#76). No Grok Bot rename surface has been observed.
perplexity:
  status: not built
  note: >
    Next provider after the four. Launch hosts in .manage/issue.0019 are still a guess, and
    no list endpoint has been observed.
copilot:
  status: documented, not observed
  note: >
    Consumer chats, the copilot.com shell history, and Microsoft 365 chat titles are in the
    Copilot section above. Pages, notebooks, and the transcript stream are not requested. #125, #170.
code_sessions:
  status: not built
  note: >
    #5. Claude Code and Codex stay out of the launcher. No stable session id, no enumeration,
    and no decision on what open means. Recorded, not implemented.
```

## Deliberately not done

Reading the browser's cookie store to call these endpoints directly from a script, in order to
settle the `guess` entries above. It would work, and it is the obvious shortcut. It was declined:
it is credential exfiltration by shape, whatever the intent, and the same answers arrive safely
from the trace of a real run. Leave the guesses marked as guesses instead.

## Project lists have no `updated_at`, and ChatGPT's project ids outlive their names

observed: 2026-11-01, on the owner's live account

A rename is invisible to a timestamp. The Claude project row carries
`uuid|name|description|is_private|creator|is_starred|is_starter_project|is_harmony_project|type|
subtype|settings|archiver|archived_at|created_at` — **no `updated_at`** — so there is no way to ask
"what changed since?"; the whole list has to be compared by name. ChatGPT's gizmo rows do carry
`updated_at`, but the id is stable across a rename either way, which is what makes the comparison
work: match on id, take the name.

Measured before the fix: 10 of 30 Claude projects and 18 of 34 ChatGPT projects held a name the
provider no longer used, some of them for months. Renaming projects is evidently a normal thing to
do, not an edge case.

## `/api/organizations/{uuid}/projects_v2` exists, and pre-filters archives

observed: 2026-11-01

Alongside the paged `projects` endpoint, `projects_v2` returns the non-archived projects only — 28
where `projects?limit=100&offset=0` returned 41 rows of which 13 carried `archived_at`. Orbiter does
not use it: the paged endpoint already gives the archive flag, and filtering here is a decision
Orbiter would rather make than inherit. Recorded because a future `include_archived` argument on the
old endpoint, or its removal, would show up here first.

## A Console-only Claude organization answers 403, and that is correct

observed: 2026-11-01. Revised 2026-12-10 from the import in #136.

`/api/organizations` returns every organization the session belongs to, and only some can serve
chat lists. The distinguishing field is `capabilities`: the claude.ai one holds
`["claude_max", "chat"]`, the API/Console one `["api", "customer_terms:standard"]`. The second
answers 403 to `/projects` and `/chat_conversations` — it has no claude.ai content at all, so
nothing is being missed. `eachOrganisation` tries chat-capable organizations first.

A refusal stays on that organization. It does not mark a sibling list that already ended
incomplete. Issue 136's chat organization returned pages of 100, 100, 100, 100, 100, and 37.
That last page is the end of the list. The "list stopped early" and "read stopped before the
list ended" lines were the Console 403 being applied to the whole read. #137's missing chats
were not a short page on the organization that answered: they are not in those 537 rows. They
are in the organization that returned 403, if that organization is one claude.ai can open.

Before giving up, the import retries that organization with the header `x-organization-uuid`,
then sets the `lastActiveOrg` cookie to its uuid and retries once more. Each try starts at
offset 0 on its own pages. A try that dies after a full page is not treated as the end of the
list: `pages` would otherwise see no new ids and stop. A partial try is kept only with the
sweep blocked. claude.ai authorizes the chat list for the active organization. A team
organization the account can open otherwise 403s while the personal one reads cleanly. The
cookie written from the page is one host-only `lastActiveOrg`, then put back. A domain-scoped
copy is not added. The list itself is an extension fetch: a fetch from a page on claude.ai is
refused even for an organization the extension can read.

The summary names the organization. It does not say to sign in when another organization on the
same session was read. The name is the account label, not a conversation title. An organization
without `chat` that still refuses is reported as having no claude.ai chats, and that does not
block a sweep of the organization that was fully read. An organization with `chat` that still
refuses is a gap: the report names it, and a sweep does not delete chats that may live only
there. That gap is not described as the list stopping early.

A sweep must not trust a *transient* 403 from the chat-capable organization that was being
read. That is what the service's ceiling is for — see `.manage/issue.0009.upstream-deletes.md`.

## A fetch to claude.ai's API from a page on claude.ai is refused; from the extension it is not

observed: 2026-11-01

Running `fetch('/api/organizations', { credentials: 'include' })` in a content page on claude.ai
returns **403**. The same request from the extension's own page, which holds the granted host
permission, returns 200. Worth knowing before debugging an import from the devtools console on the
provider's own site and concluding the session is broken.

ChatGPT is the opposite shape: `backend-api` answers **401** to a cookie alone and needs the bearer
from `/api/auth/session`, which is why `chatgptChats` reads that first.
