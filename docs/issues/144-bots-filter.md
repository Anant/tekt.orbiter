# #144 — Add a "Bots" filter next to Chats and Projects

- **GitHub Issue:** https://github.com/Anant/tekt.orbiter/issues/144
- **Wave:** Wave 1 (Active Parallel Track)
- **Track:** Track A — Desktop Search & Filter UI
- **Dependencies:** Works immediately with existing `tags: ['bot']` rows (Grok Bots from #126, ChatGPT sidebar custom bots from #115, Gemini Gems from #127); enriched by #142 and #143.
- **Related:** #95, #31, #142, #143

## Goal

Add a first-class **"Bots"** scope filter alongside **All**, **Chats**, and **Projects** in the Orbiter desktop Find/Projects scope switch so users can isolate custom bots and agents (Grok Bots, Claude Project Coordinators, ChatGPT custom GPTs/bots, Gemini Gems) in one click or keyboard shortcut.

## Current State

- `src/providers.mjs` already exposes `isBot(item)` (`item.tags?.includes('bot')`) and `searchItems(items, query, provider, type, sort)`, where `type` currently only checks `type === 'all' || item.type === type` (`'chat' | 'project'`).
- Bots are stored as `type: 'project'` with `tags: ['bot']` (`.arkitype/02-database.md`, `src/App.tsx:714`).
- `src/App.tsx:697` renders `.scope-switch` with three buttons: `All`, `Chats`, `Projects`.
- Selecting `Projects` currently mixes regular projects and bot-tagged rows together.

## Acceptance Criteria

- [ ] Scope bar in Find/Projects shows four options: **All**, **Chats**, **Projects**, and **Bots** (with `aria-pressed` state and tooltip shortcut if assigned).
- [ ] `searchItems(..., type = 'bot')` returns only items where `isBot(item)` is true (covering Grok Bots, Claude Project Coordinators, ChatGPT custom bots/GPTs, Gemini Gems, and any future `tags: ['bot']` entries).
- [ ] Decide and document whether the **Projects** scope excludes bot-tagged items (`item.type === 'project' && !isBot(item)`) or keeps them — recommended: **Projects** excludes bots so Projects and Bots are mutually exclusive partitions of `type === 'project'`, while **All** shows everything.
- [ ] Section heading (`BOTS`), search input placeholder (`Search bots…`), and empty state copy reflect the active `bot` scope.
- [ ] Provider filter chips (`All tools`, Claude, ChatGPT, Grok, Gemini, Copilot) and sort toggle (`Recent`, `Alphabetical`) compose cleanly with the `Bots` scope.
- [ ] Existing pinned-first ordering and row context menu (`Open bot`, copy name/link, pin) continue to work on bot rows.
- [ ] Clicking a bot row opens its detail view (showing related chats filed under `projectId === bot.id`) or opens the bot link per existing project-row behavior.

## Target Files

**Owned (Track A):**
- `src/providers.mjs` — extend `searchItems` scope matching for `'bot'` (and non-bot `'project'`).
- `src/App.tsx` — extend `scope` state type (`'all' | 'chat' | 'project' | 'bot'`), `.scope-switch` UI, placeholder, section label, and empty-state copy.
- `tests/search.test.mjs` — unit tests for `searchItems` with `type = 'bot'`, `'project'`, `'chat'`, `'all'`, combined with provider filter, query, pinned, and sort.

**Shared / Avoid Touching in Parallel:**
- `src/styles.css` — avoid editing unless necessary; `.scope-switch` already flex-wraps/distributes buttons (note: `src/styles.css` is single-line and a known merge-conflict hotspot).
- `browser-extension/*` — owned by Track B (#142/#143) and Track C (#97).

## Out of Scope / Guardrails

- Do not change the SQLite/JSON `Item.type` enum (`'chat' | 'project'`); keep bots represented via `tags: ['bot']` so existing workspaces and `src-tauri/src/store.rs` remain compatible.
- Do not modify browser-extension scanners in this PR (handled in #142 and #143).

## Test Plan

1. Run automated checks:
   ```sh
   pnpm build && pnpm test
   ```
2. Unit tests in `tests/search.test.mjs`:
   - `type = 'bot'` returns Grok bots, ChatGPT bots, Claude coordinators, and Gemini gems (`tags: ['bot']`), and excludes regular projects and chats.
   - `type = 'project'` returns regular projects and excludes `tags: ['bot']`.
   - `type = 'all'` returns chats, projects, and bots.
   - Provider filter + `type = 'bot'` isolates one provider's bots.
3. Manual UI check (browser preview or Tauri dev):
   - Toggle All / Chats / Projects / Bots; verify counts, placeholder text, keyboard focus, and Escape step-back behavior.
