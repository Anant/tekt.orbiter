# #143 — ChatGPT: detect ChatGPT bots / GPTs in parallel with Grok Bots

- **GitHub Issue:** https://github.com/Anant/tekt.orbiter/issues/143
- **Wave:** Wave 1 (Active Parallel Track)
- **Track:** Track B — Extension Provider Scanners (serialize with #142 inside `browser-extension/providers.js`)
- **Dependencies:** Pairs with #144 (Bots filter) and #95 (conversations started through custom bots).
- **Related:** #90, #95, #142, #144

## Goal

Upgrade ChatGPT discovery and import in Orbiter Link so custom GPTs / ChatGPT bots are reliably detected, cataloged with `tags: ['bot']` (matching Grok Bots), and linked to conversations started inside them — even when a custom GPT is not returned by the default projects sidebar page.

## Current State

- `browser-extension/providers.js` (`chatgptProjects`, lines 708–805) currently reads `/backend-api/gizmos/snorlax/sidebar` and falls back to `/backend-api/gizmos/bootstrap`.
- `isCustomGizmo(id)` already identifies non-`g-p-` gizmos (`g-*`) in the sidebar response and saves them as `type: 'project'` with `tags: ['bot']` and `url: https://chatgpt.com/g/${id}`.
- However, custom GPTs the user created, pinned, or recently used that are NOT in the `snorlax/sidebar` response are missed; `chatgptChats` logs them as loose bots (`"N chats started in a custom bot the project list did not name"`) and leaves those chats unfiled.

## Acceptance Criteria

- [ ] Discover and catalog ChatGPT custom bots / GPTs from all relevant signed-in endpoints (e.g. `snorlax/sidebar`, `gizmos/bootstrap`, and/or user-owned/recent GPT discovery endpoints if observed on `chatgpt.com` without reading message bodies or system prompts).
- [ ] Every discovered ChatGPT custom bot is saved as `type: 'project'`, `provider: 'chatgpt'`, `id: 'chatgpt-<gizmo_id>'`, `url: 'https://chatgpt.com/g/<gizmo_id>'`, `tags: ['bot']`.
- [ ] Conversations in `chatgptChats` carrying a matching `gizmo_id` (or `conversation_origin.gizmo_id`) are filed under `projectId: 'chatgpt-<gizmo_id>'`.
- [ ] Conversations whose `gizmo_id` was not returned by any bot list are still saved as chats, and the import note loudly reports the count of unfiled custom-bot chats (Principle 6: degrade loudly, never silent zero).
- [ ] Strictly obeys Principle 2: reads titles, ids, links, and timestamps only — never prompt instructions, knowledge files, or message content.
- [ ] Trace/import report records every endpoint attempted, HTTP status, and first-row field names only (never values).
- [ ] Update `.knowledge/provider.web.endpoints.md` (or record in PR notes if strictly doc-separate) with any newly observed ChatGPT bot endpoints and their status (`observed` vs `documented`).

## Target Files

**Owned (Track B):**
- `browser-extension/providers.js` — `chatgptProject`, `chatgptProjects`, `chatgptChats`, `isCustomGizmo`, and scanner registration in `scannersFor`.
- `browser-extension/background.js` — only if a dedicated `chatgpt-bots` scanner entry is added to the import runner sequence (must run before `chatgpt-chats`).
- `tests/scanners.test.mjs` — fixture-driven unit tests for ChatGPT custom bot discovery, cursor pagination, deduplication against `g-p-` projects, and chat-to-bot filing.

**Shared / Avoid Touching in Parallel:**
- `src/App.tsx`, `src/providers.mjs` — owned by Track A (#144).
- `browser-extension/popup.html`, `browser-extension/popup.js`, `browser-extension/popup.css` — owned by Track C (#97).

## Out of Scope / Guardrails

- Never fetch `/backend-api/conversation/{id}` (transcripts) or store GPT system instructions.
- Do not sweep/delete ChatGPT chats on a single offset walk (see `.arkitype/03-software.md` `mirror-not-archive`).
- Keep `browser-extension/manifest.json` host permissions unchanged (`https://chatgpt.com/*` is already declared).

## Test Plan

1. Run automated checks:
   ```sh
   pnpm build && pnpm test
   ```
2. Unit tests in `tests/scanners.test.mjs`:
   - `g-p-*` gizmos remain regular projects (no `bot` tag, `/project` suffix URL).
   - Non-`g-p-*` `g-*` gizmos are saved with `tags: ['bot']` and `https://chatgpt.com/g/<id>`.
   - Multi-page cursor walk collects bots across pages and stops on repeated/empty cursor.
   - `chatgptChats` files chats under discovered bots and annotates unfiled custom-bot chats when a gizmo is missing.
   - Re-running import is idempotent (no duplicate items).
3. Live signed-in check (owner or signed-in browser):
   - Run **Import existing chats and projects** twice; inspect **Copy import report** to verify endpoints, field-name-only trace, and zero duplicates on second run.
