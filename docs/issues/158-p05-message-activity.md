# P-5 — Message activity: counts and timestamps, never text

- **GitHub Issue:** not filed yet. Proposed by [#158](https://github.com/Anant/tekt.orbiter/issues/158) (P-5); awaiting Rahul's triage
- **Labels (suggested):** `clarify` (decision D2)
- **Track:** Track B (scanners) + Orbiter Link content script; storage per P-1
- **Dependencies:** P-1, D2 ruling
- **Related:** #158, #62, principles 2 and 5
- **Planning:** [`docs/planning/158-phase1-parity-roadmap.md`](../planning/158-phase1-parity-roadmap.md), [`158-phase2-landscape-and-specs.md`](../planning/158-phase2-landscape-and-specs.md)

## Goal

Give "messages sent" parity as **numbers**: messages per thread, last message time, and prompts the person
sent per provider per day — without reading or storing message text.

## Decision needed (D2)

Are counts derived without retaining text acceptable under principle 2? Proposed: **yes, from list-row fields
or a send-event counter; never from a fetched transcript**.

## Sources

1. **List rows** where the provider includes counts or last-message timestamps (Claude rows sometimes carry
   `current_leaf_message_uuid`/`updated_at`; verify per provider which numeric fields exist). Field names only
   in the report.
2. **Send counter (opt-in)**: an Orbiter Link content script on official hosts increments a counter when the
   provider's own send action fires (form submit / send button). It records `{provider, thread id from URL,
   timestamp}` — no composer text is read. Off by default; a Settings switch says exactly what is counted.

## Rules out

- Fetching a transcript to count it.
- Reading composer contents, even transiently, for this feature.
- Counting in the desktop app by any means other than the paired extension.

## Acceptance Criteria

- [ ] D2 recorded and approved.
- [ ] `message_count`/`last_message_at` populated where list rows provide them; P-2 manifest marks the rest.
- [ ] Send counter: unit test proves the handler never touches `value`/`textContent` of the composer.
- [ ] Find shows a per-provider "sent this week" count; MCP can return the aggregates (#134).

## Test Plan

`pnpm test` with DOM fixtures for each provider's send control; manual check with the switch off (no events).
