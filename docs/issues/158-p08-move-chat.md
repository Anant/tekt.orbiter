# P-8 — Move chat: continue a conversation in another provider (transient handoff)

- **GitHub Issue:** not filed yet. Proposed by [#158](https://github.com/Anant/tekt.orbiter/issues/158) (P-8); awaiting Rahul's triage
- **Labels (suggested):** `clarify` (decision D3, under #62)
- **Track:** new Track L: `browser-extension/handoff.js` (new), provider composer helpers from #11
- **Dependencies:** #11 (prime composer), #62 (content decision), P-9 first
- **Related:** MoveChat, ConvoPort, continuo; principles 1, 2, 5
- **Planning:** [`docs/planning/158-phase1-parity-roadmap.md`](../planning/158-phase1-parity-roadmap.md), [`158-phase2-landscape-and-specs.md`](../planning/158-phase2-landscape-and-specs.md)

## Goal

From a chat in provider A, open provider B with the conversation carried over — "switch models mid-chat" —
inside the person's own browser and subscriptions.

## Decision needed (D3)

Principle 2 says Orbiter never *reads* a body. Move chat must read the current transcript in the source tab.
Proposed scoped exception, recorded as its own ADR under #62:

1. Read only on an explicit click, only the current tab's conversation, only in Orbiter Link.
2. Hand it straight to the target tab's composer (file attach preferred; paste fallback).
3. **Never** written to the index, the companion service, the MCP server, sync, logs, or the import report.
   Lives in memory until the target tab confirms, then is dropped.
4. Primes, never submits (principle 5). No auto-send toggle.
5. No model API calls (principle 1). Long chats: (a) attach as a `.md` file, (b) the person sends a
   "summarise this conversation for handoff" prompt **in provider A themselves** (primed by Orbiter), then
   moves the summary, or (c) truncate to the last N turns with a visible note.

## How prior art does it (Phase 2)

MoveChat (MIT): full verbatim `movechat-history.md` + images/files attached via `DataTransfer` on the hidden
`<input type=file>`, `paste`/`drop` fallbacks, 30-attempt composer polling. Continuo (MIT): full transcript if
it fits the target model's context, else brief + recent turns. ConvoPort (MIT): preview before inject,
selector-drift CI.

## Rules out

- Auto-send; API-key summaries; storing the transcript "for convenience"; DOM scraping of other tabs.

## Acceptance Criteria (if D3 is approved)

- [ ] ADR merged; principle 2 gains a scoped consequence naming this exception.
- [ ] Source readers for Claude, ChatGPT, Grok, Gemini; target injectors for the same; each degrades loudly.
- [ ] Preview step shows what will be attached, with its size.
- [ ] Test proves no storage write (`chrome.storage`, service POST) happens during a handoff.

## Test Plan

DOM fixtures per provider; manual signed-in run per pair.
