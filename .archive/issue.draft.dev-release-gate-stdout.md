---
issue: draft
title: Dev prerelease gate skips publication when gh writes to stdout
state: done
opened: 2026-12-21
closed: 2026-12-30
github:
owner: file
arkitype: [01]
prerequisites: []
---

# Dev prerelease gate skips publication when gh writes to stdout

A merge to `dev` stamps a newer `0.3.0-dev.N` and then asks
`scripts/dev-release-gate.mjs` whether that stamp may replace the live feed.
The gate decided `publish`, logged that decision, and the workflow still
skipped the entire build matrix.

## What

`readDevFeedVersion` calls `gh release view updater-dev` and
`gh release download updater-dev --pattern latest.json`. The gate's `ghCli`
ran those commands with `stdio: 'inherit'`, so their stdout landed in
`action=$(node scripts/dev-release-gate.mjs ...)`. The captured value was the
`gh` chatter plus a trailing `publish`, which is not equal to `publish`, so
the prepare job set `proceed=false` and reported that the stamp was not newer.

The same inherit leaked into `previous=$(...)` in the manifest job, which
would have poisoned asset pruning even after a successful publish.

## Why it matters

Every merge after the first live Dev feed silently skipped `dev-latest`.
The workflow stayed green, so testers kept the previous stamp with no failed
job to look at. Principle 6: a silent skip is a bug.

## Ruled out

- Treating any non-`publish` stdout as skip. Garbage from `gh` must fail the
  prepare job, not look like an older stamp.
- Leaving `gh` stdout inherited and teaching the workflow to take the last
  line. The gate's contract is one word on stdout; diagnostics stay on stderr.
- Capturing `gh --json` output onto stderr. That JSON is what
  `readDevFeedVersion` parses.

## Done when

`node scripts/dev-release-gate.mjs` writes only `publish` or `skip` to stdout
even when `gh` prints a release view and a download name. The Dev prerelease
workflow publishes when that word is `publish`, skips when it is `skip`, and
fails if it is anything else. `pnpm test` covers the noisy-`gh` case. The PR
targets `dev`.
