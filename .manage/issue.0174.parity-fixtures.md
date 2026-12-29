---
issue: 174
title: Wave P-3: parity conformance fixtures + signed-in checklist
state: in-progress
opened: 2026-12-13
closed:
github: https://github.com/Anant/tekt.orbiter/issues/174
owner: github
arkitype: [03]
prerequisites: []
---

# Parity conformance fixtures

The GitHub issue is the report. Spec: `docs/issues/158-p03-parity-fixtures.md`.

## What

Shape-only fixtures for every provider list Orbiter already reads, and a table-driven
offline test that runs each scanner against them. A renamed field fails a test named
for that provider and dimension.

## Why it matters

These endpoints are undocumented and move without notice. A silent zero looks like an
empty account. The fixture is the baseline a later failure is compared against, and it
never holds a real title, cookie, or key.

## Ruled out

- Real user data, session tokens, cookies, or keys in the repository.
- The signed-in checklist (`docs/verify/parity-checklist.md`) and ticking #90. Those
  need Rahul's own accounts.
- A P-2 capability manifest. That is a separate proposal; the fixtures follow the
  scanners that exist.
- Message bodies, gem instructions, and artifact lists. Principle 2.
- Changing the shared save path (#330).

## Done when

- `tests/fixtures/providers/` holds a synthetic fixture per scanner dimension.
- `tests/scanners.test.mjs` checks ids, official links, parent filing, bot tags, and
  the unfinished flag on a repeated cursor.
- Renaming a recorded field fails a test that names the provider and dimension.
- `pnpm test` runs that file.
