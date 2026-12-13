# P-11 — Auto-import while a signed-in provider tab is open

- **GitHub Issue:** not filed yet. Proposed by [#158](https://github.com/Anant/tekt.orbiter/issues/158) (P-11); awaiting Rahul's triage
- **Labels (suggested):** `execute`
- **Track:** Track B: `browser-extension/background.js`
- **Dependencies:** P-2 (so partial runs report clearly)
- **Related:** #96, #9, ContextWizard passive capture
- **Planning:** [`docs/planning/158-phase1-parity-roadmap.md`](../planning/158-phase1-parity-roadmap.md), [`158-phase2-landscape-and-specs.md`](../planning/158-phase2-landscape-and-specs.md)

## Goal

The index stays current without pressing Import: when a provider tab is open and signed in, Orbiter Link runs
an incremental scan of that provider's **lists** (newest first, stop at the first page with nothing new).

## Constraints

- Lists only — same scanners, same principles. Not DOM capture of messages.
- Debounced (e.g. at most once per provider per 15 min), paused on 429 with backoff, off by default for one
  release with a Settings switch, then on.
- Incremental runs never sweep (deletes still need the two-read rule from #9).

## Acceptance Criteria

- [ ] New chat created in a provider shows in Find within one debounce window while its tab is open.
- [ ] Rate-limit test: a 429 stops the run and schedules the next one later; report says so.
- [ ] No extra request when the scanner's first page contains only known ids.

## Test Plan

`pnpm test` with a fake clock and fixture pages.
