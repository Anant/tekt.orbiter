# #95 — Catalog conversations started through custom bots and agents

- **GitHub Issue:** https://github.com/Anant/tekt.orbiter/issues/95
- **Wave:** Wave 1 / Wave 3 (Umbrella across #142, #143, #144, plus verification & gap reporting)
- **Track:** Track B — Extension Provider Scanners (after #142 and #143 land)
- **Dependencies:** #142 (Claude Project Coordinators), #143 (ChatGPT custom GPTs/bots), #144 (Bots filter). Builds on #126 (Grok Bots) and #127 (Gemini Gems).
- **Related:** #83, #90, #142, #143, #144

## Goal

Ensure conversations started inside custom bots/agents across all supported providers (Grok Bots, ChatGPT custom GPTs, Claude Project Coordinators, Gemini Gems, and Copilot where exposed) are discoverable, linked to their parent bot/agent with provider + bot context, and reopen the original conversation thread — or loudly report when a provider does not expose that surface.

## Current State

- **Grok Bots (#126):** `grokBots` reads `wss://grok.com/ws/bot/` (`bot.roster`) and `grokChats` requests `kind=CONVERSATION_KIND_BOT` and files chats under matching `agentId` bots.
- **ChatGPT custom GPTs (#115 / #143):** `chatgptProjects` saves non-`g-p-` gizmos from `snorlax/sidebar` as `tags: ['bot']`; `chatgptChats` files matching `gizmo_id` chats and annotates unfiled custom-bot chats.
- **Gemini Gems (#127):** `geminiGems` reads `CNgdBe` kinds 2 & 1 with `tags: ['bot']`; `geminiChats` attempts best-effort filing via `geminiGemRef` (unverified on a live account).
- **Claude Project Coordinators (#142):** Not yet detected or separated from legacy Projects.
- **Copilot (#128):** Consumer chat list only; no custom-agent surface observed yet.

## Acceptance Criteria

- [ ] **Provider-by-provider coverage matrix** verified and documented in `.knowledge/provider.web.endpoints.md`:
  - Grok: bot roster + `CONVERSATION_KIND_BOT` conversations linked and reopenable.
  - ChatGPT: custom GPTs + conversations with `gizmo_id` linked and reopenable (#143).
  - Claude: Project Coordinators + their conversations linked and reopenable (#142).
  - Gemini: Gems + conversations filed when row carries gem id, or explicit report note when unexposed.
  - Copilot: explicitly reports if custom agents are not exposed on consumer `/c/api/conversations`.
- [ ] Every bot-started conversation stores only title, id, canonical HTTPS URL, timestamps, `provider`, and `projectId` (pointing to the bot row) — zero transcript/message content (Principle 2).
- [ ] In the desktop Find list and bot detail view, a conversation filed under a bot shows its provider and can be opened directly to the original thread.
- [ ] Unlinked custom-bot conversations (where the provider omitted the bot from its sidebar/roster) are still saved as chats and counted in the import report (Principle 6).
- [ ] Account/org boundaries are preserved (no cross-org or cross-account false linking).

## Target Files

**Owned (Track B):**
- `browser-extension/providers.js` — cross-provider bot-chat linking, unfiled-bot annotations, and report coverage lines.
- `tests/scanners.test.mjs` — cross-provider test matrix comparing a normal conversation vs. a custom-bot conversation for each provider.
- `.knowledge/provider.web.endpoints.md` — record verified live status and any provider gaps.

**Read-only / Consumed:**
- `src/providers.mjs` & `src/App.tsx` (Track A #144) — `isBot(item)` and Bots filter consume `tags: ['bot']` and `projectId`.

## Out of Scope / Guardrails

- Discovery and reopening only — never import message bodies, system prompts, or agent instructions (Principle 2).
- No API keys or headless browser scraping (Principle 1).

## Test Plan

1. Run automated checks:
   ```sh
   pnpm build && pnpm test
   ```
2. Unit tests in `tests/scanners.test.mjs`:
   - For each provider (Claude, ChatGPT, Grok, Gemini, Copilot), test one normal chat and one bot-started chat; assert expected `projectId`, `url`, `tags`, and import report notes.
3. Live verification (owner):
   - Compare a normal conversation and a custom-bot conversation in each signed-in provider; run import twice; verify both appear, bot chats link under their bot, and clicking opens the original thread.
