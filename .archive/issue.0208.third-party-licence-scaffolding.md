---
issue: 208
title: Third-party licence scaffolding (NOTICE, THIRD_PARTY_LICENSES, cargo-deny)
state: done
opened: 2026-12-20
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/208
owner: github
arkitype: [03, 04]
prerequisites: []
---

# Third-party licence scaffolding

GitHub issue 208 is the request. This file is the reading used while building it.

## What

Add `NOTICE` third-party sections and `THIRD_PARTY_LICENSES/`, run `cargo-deny` in CI,
and show attribution on Settings → About. Orbiter stays BSL 1.1.

## Why it matters

Phase 1B is expected to reuse MIT Freefall primitives, including `freefall-gate` and
`freefall-lines` if issue 235 copies them. The notices have to exist before that copy
lands. Model weights and native libraries need a place too.

## Ruled out

- Relicensing Orbiter as MIT or Apache. It stays BSL 1.1, source-available.
- Copying DeskDive's NOTICE contents. The layout is an idea; DeskDive code is not copied.
- Attributing `sourabhsinha396/opendive`. Audio and STT are built fresh. Attribution is
  added only if code is copied later.
- Branding the product with names from the Wave W7 research set.
- Shipping STT or local model weights in this change. None are chosen yet.

## Done when

- `NOTICE` and `THIRD_PARTY_LICENSES/` are on `dev`.
- `cargo-deny` runs in CI and passes.
- About shows attribution.
- Model weights, native dependencies, and existing notices are covered.
