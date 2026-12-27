---
issue: 207
title: "[W7-0.3] Arkitype extract of Freefall at 67d3757 (protocol, safety, consent)"
state: done
opened: 2026-12-20
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/207
owner: github
arkitype: []
prerequisites: []
---

# Freefall extract at 67d3757

The GitHub issue is the request. This file is the reading used while doing it. The deliverable is
the five-file spec in `docs/arkitype/freefall/`; it changes no Orbiter layer in `.arkitype/` and adds
no code.

## What

Extract, as spec, from `walidboulanouar/freefall` (MIT) at `67d375713405aab12cea4bc5eadab121d822af71`:
the protocol v1 vocabulary, the client-core safety, consent, disclosure and privacy rules, the
backend seams and fakes, and the gate's hard deny rules. Every rule cites the upstream file and line.
Record provenance, the reuse decision, the Freefall defaults Orbiter does not inherit, the upstream
safety tests carried over, and what stays behind.

## Decided

- Gate deny rules: reuse the MIT crates `freefall-gate` and `freefall-lines` with attribution;
  vendoring is #235 (W7-1.12b).
- Found while extracting: both crates depend on `freefall-pycompat`, a Rust crate in the same
  workspace (Python's character classes and a pattern translator for `fancy-regex`). It comes too.
  No Python runtime and no Python-regex library are involved. `01-infrastructure.md` has the detail.

## Ruled out

- Re-expressing the deny patterns natively, or in the `regex` crate alone (no look-around or
  possessive groups). Either forks the rules away from the parity fixture that proves them.
- Dropping `freefall-pycompat` to honour the issue's wording literally. Without it `\s`/`\w` stop
  matching what the Python gate matched, and text Python denies could pass.
- Freefall's full-display default capture, `--yes`/`Approve`/`--fake` consent and confirm bypasses,
  `confirmations: false`, Enter-to-accept, a separate brain process, port 8765, ambient API keys.
  `03-software.md` D1–D5 say what each rules out.
- Vendoring `freefall-client-core` or `freefall-protocol`: they are built around the WebSocket
  session that is left behind. Their rules and vocabulary come as spec.

## Done when

`docs/arkitype/freefall/00`–`04` are merged to `dev`; every rule in `03` carries an `FF:` citation;
the reuse decision, provenance, policy differences and carried-over tests are in place.
