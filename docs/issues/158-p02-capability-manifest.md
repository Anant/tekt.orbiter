# P-2 — Provider capability manifest and a generated parity report

- **GitHub Issue:** not filed yet. Proposed by [#158](https://github.com/Anant/tekt.orbiter/issues/158) (P-2); awaiting Rahul's triage
- **Labels (suggested):** `execute`, `enhancement`
- **Track:** Track B: `browser-extension/providers.js`, `browser-extension/background.js`, `browser-extension/popup.js` (report text only)
- **Dependencies:** none; reads better after P-1
- **Related:** #90, #96, #151, principle 6
- **Planning:** [`docs/planning/158-phase1-parity-roadmap.md`](../planning/158-phase1-parity-roadmap.md), [`158-phase2-landscape-and-specs.md`](../planning/158-phase2-landscape-and-specs.md)

## Goal

Each scanner declares, per parity dimension, what it does — so the import report, Settings and #90's matrix
come from code, and a gap is visible instead of a silent zero.

## Current State

The provider × feature matrix exists only as prose (#90 spec, `.knowledge/provider.web.endpoints.md`). The
import report lists scanner sections but cannot say "artifacts: unsupported on Copilot because Pages are M365".

## Proposal

```js
// browser-extension/providers.js, beside each SCANNERS entry
capabilities: {
  threads:  { status: 'read',        source: '/rest/app-chat/conversations', verified: '2026-12-09' },
  projects: { status: 'read',        source: '/rest/workspaces' },
  bots:     { status: 'unverified',  source: 'wss://grok.com/ws/bot/' },
  messages: { status: 'principle',   rule: 2, note: 'T1 counts pending D2 (P-5)' },
  artifacts:{ status: 'unsupported', reason: 'no body-free list known' },
}
```

Statuses: `read` · `unverified` · `unsupported:<reason>` · `principle:<n>` · `off` (provider disabled).
The import report prints one line per provider per dimension; a run that read 0 rows for a `read` dimension
says so explicitly. A small script prints the #90 matrix as Markdown from the manifest.

## Rules out

- Hand-maintained matrices as the source of truth (they drift; #151 is an example).
- Printing values — field names and counts only (principle 2).

## Acceptance Criteria

- [ ] Every scanner (Claude, ChatGPT, Grok, Grok Bot, Gemini, Copilot) declares all five dimensions.
- [ ] Copy import report includes the per-dimension lines; tests assert presence for each provider.
- [ ] `node scripts/parity-matrix.mjs` emits the table used in #90 and `ROADMAP.md`.

## Test Plan

`pnpm test` — new cases in `tests/scanners.test.mjs` asserting each scanner's manifest is complete.
