# #90 — Cross-provider parity: Claude, ChatGPT, Grok, Grok Bot

- **GitHub Issue:** https://github.com/Anant/tekt.orbiter/issues/90
- **Wave:** Wave 3 (Desktop Deep Linking & Provider Parity)
- **Track:** Track B / Integration Umbrella (spans extension scanners, rename actuator #76, deep linking #135, and MCP #88)
- **Dependencies:** #142 (Claude Project Coordinators), #143 (ChatGPT bots/GPTs), #144 (Bots filter), #95 (custom bots), #76 (rename actuator), #135 (desktop deep linking). Builds on shipped #115, #121, #126, #127, #128, #140.
- **Related:** #83, #76, #88, #95, #135, #142, #143, #144, #19, #20, #5

## Goal

Achieve and verify true feature parity across **Claude, ChatGPT, Grok, and Grok Bot** (with Gemini and Copilot tracked beside them) across all six Orbiter capabilities: full-history import, indexing (provider/account/kind/projects/bots), search (Find + popup), queued rename/organize, open in provider (web or desktop), and local MCP thinking path — with any provider-imposed gap explicitly documented rather than silently omitted.

## Current State

| Capability | Claude | ChatGPT | Grok | Grok Bot |
| --- | --- | --- | --- | --- |
| Import (all pages) | Chats & legacy Projects work; Project Coordinators in #142 | Chats, Projects & sidebar bots work; broader GPT discovery in #143 | Chats & Projects landed (#121) | Roster + bot chats landed (#126); needs live socket verification |
| Indexing (provider/kind/projects/bots) | Provider/type/projectId work; account field pending (#31) | Provider/type/projectId/bot tag work; account field pending (#31) | Provider/type/projectId work | `tags: ['bot']` + `grok-bot` mark landed (#126) |
| Search (Find & popup) | Works; Bots filter in #144 | Works; Bots filter in #144 | Works; Bots filter in #144 | Works; Bots filter in #144 |
| Organize / rename (#76) | Queue contract exists; browser actuator not wired | Queue contract exists; browser actuator not wired | Gap undocumented | Gap undocumented |
| Open in provider | Web works; desktop deep link in #135 | Web works; desktop deep link in #135 | Web works | Web (`/bot/<id>`) works |
| Thinking path (MCP) | Claude Desktop + copyable loopback MCP URL (#88) | Copyable loopback MCP URL (#88) | Copyable loopback MCP URL (#88) | Via local MCP server |

## Acceptance Criteria

- [ ] Complete the Provider × Feature checklist in #90 for Claude, ChatGPT, Grok, and Grok Bot — every cell is either verified working or has a documented gap with reason.
- [ ] Full import runs idempotently twice per provider: second run adds 0 duplicates, counts match provider lists (or import report names what could not be read).
- [ ] Find and extension popup search surface every provider's chats, projects, and bots with correct provider marks and filters.
- [ ] Queued rename/organize (#76) applies approved renames for supported providers or reports explicitly why a provider does not support automated rename.
- [ ] Local MCP (`src-tauri/src/mcp.rs`) can list, search, and propose renames across all four providers without any API key (Principle 1).
- [ ] All providers obey Principles 1, 2, and 6 (titles/ids/links/timestamps only; no message content, cookies, or keys leave the browser).

## Target Files

**Umbrella — work lands in child issues rather than one monolithic PR:**
- Scanners & bot parity: `browser-extension/providers.js`, `tests/scanners.test.mjs` (#142, #143, #95, #83)
- Bots filter: `src/providers.mjs`, `src/App.tsx`, `tests/search.test.mjs` (#144)
- Rename actuator: `browser-extension/renames.js`, `src-tauri/src/renames.rs`, `tests/renames.test.mjs` (#76)
- Deep linking: `src-tauri/src/deeplink.rs`, `src-tauri/src/main.rs` (#135)
- Parity matrix & endpoint truth: `.knowledge/provider.web.endpoints.md`

## Out of Scope / Guardrails

- Perplexity (#19) and Claude Code / Codex local sessions (#5) remain out of scope for this four-provider parity bar.
- Do not add a provider-specific special case that violates Principle 2 (no transcript reads).

## Test Plan

1. Run full test suite:
   ```sh
   pnpm build && pnpm test && cargo test --manifest-path src-tauri/Cargo.toml
   ```
2. Run the 5-step per-provider acceptance protocol from #90 against live signed-in sessions (Claude, ChatGPT, Grok, Grok Bot):
   - Pair Orbiter Link -> Import twice -> verify 0 new items on second run.
   - Search known chat/project/bot in desktop Find and extension popup.
   - Query local MCP to list/search/propose rename without API key.
   - Approve rename -> verify Orbiter Link applies or reports gap.
   - Open entry -> verify signed-in thread opens in provider.
