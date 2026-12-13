# P-1 — Entity model v2: thread, project, bot, artifact — with parent, account and counts

- **GitHub Issue:** not filed yet. Proposed by [#158](https://github.com/Anant/tekt.orbiter/issues/158) (P-1); awaiting Rahul's triage
- **Labels (suggested):** `clarify`, `enhancement`
- **Track:** Track I/J (storage): `src-tauri/src/store.rs`, `src-tauri/src/service.rs`, `src/types.ts`, `src/providers.mjs`
- **Dependencies:** #6 (row store, landed), #31 (accounts). Blocks P-4, P-5, P-14
- **Related:** #90, #144, #142, #143, #95, #34
- **Planning:** [`docs/planning/158-phase1-parity-roadmap.md`](../planning/158-phase1-parity-roadmap.md), [`158-phase2-landscape-and-specs.md`](../planning/158-phase2-landscape-and-specs.md)

## Goal

Give the index one vocabulary for the five parity dimensions so every provider is stored the same way:
threads, projects, bots, artifacts (and message counts as attributes), each with a parent link and the
account it came from.

## Current State

- `items.type` is `'chat' | 'project'` (`src/types.ts`, `store.rs` schema). A bot is a project with
  `tags: ['bot']`; the Bots filter (#144) reads that tag.
- The only parent link is `project_id`. A chat started from a bot is filed under the bot by putting the bot's
  id in `project_id` (Grok, ChatGPT GPTs, Gemini gems, Copilot agents in #155).
- No `account` (#31), no artifact rows, no counts. Field names on rows from each provider are documented in
  `.knowledge/provider.web.endpoints.md`.

## Proposal (decide before building)

| Field | Values | Notes |
| --- | --- | --- |
| `type` | `chat` · `project` · `bot` · `artifact` | Keep the stored word `chat` (UI may say "thread"). `bot` replaces `project`+`tag:bot` |
| `parent_id` | any item id | Replaces `project_id`; a chat's parent is its project **or** bot; an artifact's parent is its chat or project |
| `bot_id` | bot item id | A chat inside a project *and* started from a bot keeps both (ChatGPT GPT in a project) |
| `account` | provider-scoped opaque id | From #31. Unblocks sweeps for Grok/Gemini/Copilot |
| `artifact_kind` | `document` · `code` · `image` · `app` · `file` · `other` | Artifacts only |
| `message_count`, `last_message_at` | integers, nullable | T1, only under D2 (P-5) |

Migration: `type='project' AND tag 'bot'` → `type='bot'`, tag kept for one release so #144 keeps working;
`project_id` copied to `parent_id`. `merge_chats` must keep fields it has not seen (principle 7).

## Rules out

- Storing a bot only as a tag (cannot carry its own parent/account).
- Any body, prompt, instruction or description column. `BANNED_KEYS` in `mcp.rs` stays as is.
- A provider-specific table per provider — one table, provider-specific mapping in the scanner.

## Acceptance Criteria

- [ ] Decision recorded in this file (fields, names, migration) and approved.
- [ ] Migration proven on a synthetic workspace with bots from every provider; re-import adds 0 duplicates.
- [ ] Find, Projects, Bots filter, MCP `index_list`/`index_search` return the same results before and after.
- [ ] Two writers (window + service) both preserve the new fields they did not send.

## Test Plan

`cargo test --manifest-path src-tauri/Cargo.toml` (store migration + merge), `pnpm test` (search/filter).
