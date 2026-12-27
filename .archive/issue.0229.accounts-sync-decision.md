---
issue: 229
title: "[W7-2.1] Decision record for principles 3 and 4 (accounts and sync)"
state: done
opened: 2026-12-20
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/229
owner: github
arkitype: [00, 01, 02]
prerequisites: []
---

# Decision record for principles 3 and 4 (accounts and sync)

GitHub issue 229 is the request. This file is the reading used while writing the
record. The record itself is `.knowledge/accounts.sync.md`.

Phase 2 groundwork. #230 (OAuth sign-in) and #231 (index sync) depend on this
record. #232 depends on #230.

## What

Write the principles 3 and 4 decision record:

- An Orbiter account is optional and never required for local-only use.
- Local-only stays a complete product.
- Sync, when built, targets user-owned storage (#231). Future L1/L2 copies are
  encrypted on the client. No mandatory vendor cloud lock-in.
- OAuth sign-in (#230, #232) is identity-only and separate from local-only
  operation.

## Why it matters

#230 cannot choose scopes, and #231 cannot choose a sync target, until "account"
and "sync" are written against principles 3 and 4 rather than left as "no
account, no cloud" with no later path.

## Ruled out

- An account gate on local-only use.
- Local-only as a trial.
- Mandatory Anant-hosted sign-in or sync.
- Data scopes bundled into identity OAuth.
- Widening the loopback companion to make sync work.
- Closing #230, #231, #232 or #14 from this change.

## Done when

- `.knowledge/accounts.sync.md` is on `dev`, cross-linked from principles 3 and 4.
- The record states what an account is for, and that local-only stays complete.
- Existing tests still pass; this change is documentation only.
