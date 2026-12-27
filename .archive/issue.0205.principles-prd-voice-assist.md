---
issue: 205
title: "[W7-0.1] Amend principles 1, 2, 5; add 8, 9; update PRD for voice, optional model calls and gated assist"
state: done
opened: 2026-12-20
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/205
owner: github
arkitype: [00]
prerequisites: []
---

# Principles and PRD for voice, optional model calls and gated assist

Phase 0 groundwork for W7. Changes `.knowledge/orbit.principles.md` (1, 2, 5 amended; 8, 9 added;
3, 4, 6, 7 unchanged in Phase 1) and `docs/PRD.md` (§1, §3, §5, §7, §8 R8–R10, §9/§10 adapters,
release checklist). No code changes.

Rahul's locked decisions, Dec 20: optional LLM intent routing in Phase 1A, opt-in only (signed-in
CLI, local model, or the user's own key in the OS keychain); audio/STT built fresh with no
`opendive` code reuse; screen capture deferred to Phase 1B.

## Ruled out

- Model calls on a default install, an Orbiter-owned key, a key outside the OS keychain, and any
  silent fallback from subscription to API key.
- Automatic submission of a provider composer; dictation and insertion are not submission.
- Persisting, logging or syncing audio, transcripts or screen frames.
- Message text in Phase 1; L1/L2 are deferred to v0.6 as opt-in, not ruled out (#206, `.knowledge/content.indexing.md`).
- Any screen-capture permission prompt in Phase 1A. Webcam capture stays a non-goal.

## Done when

Rahul signs off on the diff **before** merge, and the PR merges to `dev`.
