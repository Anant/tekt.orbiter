# P-3 — Parity conformance fixtures and a signed-in verify protocol

- **GitHub Issue:** not filed yet. Proposed by [#158](https://github.com/Anant/tekt.orbiter/issues/158) (P-3); awaiting Rahul's triage
- **Labels (suggested):** `execute`
- **Track:** Track B: `tests/scanners.test.mjs`, `tests/fixtures/providers/*` (new)
- **Dependencies:** P-2
- **Related:** #90, #142, #143, #151, #155
- **Planning:** [`docs/planning/158-phase1-parity-roadmap.md`](../planning/158-phase1-parity-roadmap.md), [`158-phase2-landscape-and-specs.md`](../planning/158-phase2-landscape-and-specs.md)

## Goal

Keep parity from regressing silently when an undocumented endpoint changes: one recorded, value-free fixture
per provider × dimension, plus a written checklist for the signed-in checks that only Rahul can run.

## Current State

Scanner tests exist but are per-bug. Several scanners (Gemini, Copilot, Grok bots) are `documented` but never
`observed`; #151 shows the cost.

## Proposal

- Fixtures are **shape-only**: real field names and types from a trace, values replaced with synthetic ones
  (`"title": "Fixture chat 1"`). No user data enters the repository (principle 2).
- A table-driven test runs every scanner against its fixtures and checks ids, links (`OFFICIAL_HOSTS`),
  parent filing, bot tagging, and the "unfinished" flag on repeated cursors.
- `docs/verify/parity-checklist.md` (new): the per-provider signed-in steps from #90 (import twice → 0
  duplicates; Find; MCP; open; rename gap), with a column for date and result.

## Acceptance Criteria

- [ ] Fixtures for every `read`/`unverified` cell in the P-2 manifest.
- [ ] A changed field name in a fixture fails a named test that says which provider and dimension moved.
- [ ] The checklist exists and #90 links to it.

## Test Plan

`pnpm test`.
