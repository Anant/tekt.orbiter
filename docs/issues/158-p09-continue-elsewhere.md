# P-9 — Continue elsewhere without content: prime another provider with a brief and a link

- **GitHub Issue:** not filed yet. Proposed by [#158](https://github.com/Anant/tekt.orbiter/issues/158) (P-9); awaiting Rahul's triage
- **Labels (suggested):** `execute` (after #11)
- **Track:** Track L: `browser-extension/handoff.js`, `src/row-menu.mjs`
- **Dependencies:** #11
- **Related:** P-8, P-13
- **Planning:** [`docs/planning/158-phase1-parity-roadmap.md`](../planning/158-phase1-parity-roadmap.md), [`158-phase2-landscape-and-specs.md`](../planning/158-phase2-landscape-and-specs.md)

## Goal

A content-free version of move chat that fits today's principles: from a Find row (or the popup), choose
"Continue in…" → the target provider opens with its composer primed by a **template** that holds the
source title, link and the person's own note or typed brief. Nothing from the transcript is read.

## Why first

It delivers most of the workflow (pick up a thread elsewhere) with zero principle risk, and it builds the target
injectors P-8 needs.

## Acceptance Criteria

- [ ] Row menu and popup gain "Continue in…" for every enabled provider.
- [ ] Template: `Continuing "{title}" from {provider} ({url}). Context: {note or typed brief}` — editable (P-13).
- [ ] Primes only; never submits; a missing composer leaves the text on the clipboard and says so (principle 6).

## Test Plan

`pnpm test` (template rendering, row menu); signed-in check per target provider via #11's checklist.
