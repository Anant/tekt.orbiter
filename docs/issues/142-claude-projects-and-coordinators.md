# #142 — Claude: detect both legacy Projects and Project Coordinators

- **GitHub Issue:** https://github.com/Anant/tekt.orbiter/issues/142
- **Wave:** Wave 1 (Active Parallel Track)
- **Track:** Track B — Extension Provider Scanners (serialize with #143 inside `browser-extension/providers.js`)
- **Dependencies:** Pairs with #144 (Bots filter) and #95 (custom bots/agents).
- **Related:** #90, #95, #143, #144

## Goal

Upgrade Claude discovery and import in Orbiter Link so both **legacy Claude Projects** and **Claude Project Coordinators** (Claude's bot/coordinator-style project surface) are detected, distinguished cleanly (`tags: ['bot']` for Project Coordinators), and linked to their conversations.

## Current State

- `browser-extension/providers.js` (`claudeProjects`, lines 626–650) calls `GET https://claude.ai/api/organizations/{org.uuid}/projects` across every accessible organization (`eachOrganisation`).
- Every non-archived row is mapped uniformly to `type: 'project'`, `id: 'claude-project-<uuid>'`, `url: 'https://claude.ai/project/<uuid>'` with no `tags` and no detection of Project Coordinator metadata or separate coordinator endpoints.
- `claudeChats` (lines 599–624) links chats using `projectReference(row)` (`project_uuid`, `project_id`, `project.uuid`, `project.id`) to `claude-project-<uuid>`.

## Acceptance Criteria

- [ ] Legacy Claude Projects continue to import as `type: 'project'`, `provider: 'claude'`, without the `bot` tag, skipping `archived_at` / `is_archived` rows.
- [ ] Claude Project Coordinators are detected (whether differentiated by field/kind on `/projects` rows or served by a dedicated org endpoint) and stored as `type: 'project'`, `provider: 'claude'`, with `tags: ['bot']` so they surface under the **Bots** filter (#144).
- [ ] Canonical URL for each Project Coordinator opens the exact coordinator/project page on `claude.ai` (validated against `OFFICIAL_HOSTS`).
- [ ] Conversations started inside either a legacy Project or a Project Coordinator are filed under the matching `projectId`.
- [ ] Refused organizations (e.g. Console/API orgs returning 403) remain isolated per #140 without aborting valid organizations.
- [ ] If a coordinator endpoint returns 404/403 or an unexpected shape, the scanner degrades loudly in the import report (field names only, never message/prompt content — Principles 2 & 6).
- [ ] Re-importing an already-indexed project that became (or is detected as) a Project Coordinator updates its `tags` cleanly without duplicating the row.

## Target Files

**Owned (Track B):**
- `browser-extension/providers.js` — `claudeProjects`, `claudeChats`, `projectReference`, and any coordinator classifier/scanner helper.
- `browser-extension/background.js` — only if a separate `claude-coordinators` scanner step is added before `claude-chats`.
- `tests/scanners.test.mjs` — fixture-driven unit tests covering legacy projects, Project Coordinators, archived rows, mixed orgs, and chat filing.
- `src-tauri/src/store.rs` / `src-tauri/src/service.rs` — verify (read-only unless needed) that `merge_chats` refreshes `tags` on duplicate project ids; if not, note as a small follow-up or coordinate before editing Rust.

**Shared / Avoid Touching in Parallel:**
- `src/App.tsx`, `src/providers.mjs` — owned by Track A (#144).
- `browser-extension/popup.*` — owned by Track C (#97).

## Out of Scope / Guardrails

- Never request project custom instructions, knowledge documents, or conversation message bodies (Principle 2).
- Never drop legacy Projects when a Project Coordinator endpoint is unavailable.

## Test Plan

1. Run automated checks:
   ```sh
   pnpm build && pnpm test
   ```
2. Unit tests in `tests/scanners.test.mjs`:
   - Legacy project row -> `type: 'project'`, no `bot` tag.
   - Project Coordinator row -> `type: 'project'`, `tags: ['bot']`, valid `claude.ai` URL.
   - Archived legacy project and archived coordinator -> both skipped.
   - Chat referencing a coordinator UUID -> `projectId` links to the coordinator row.
   - Mixed orgs (one 403 Console org + one chat org) -> succeeds and logs org note.
3. Live signed-in check (owner):
   - Import on a Claude account with both legacy Projects and Project Coordinators; confirm both appear, coordinators carry the bot badge and show in the Bots filter (#144), and **Copy import report** shows only field names.
