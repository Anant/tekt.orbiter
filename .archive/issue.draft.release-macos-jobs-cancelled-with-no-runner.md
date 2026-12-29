---
issue: draft
title: release macOS jobs cancelled with no runner
state: done
opened: 2026-12-29
closed: 2026-12-29
github:
owner: file
arkitype: [01]
prerequisites: []
---

# Tagged Mac builds are cancelled before a runner is assigned

## What

The `v0.3.0-alpha.7` release opened, and Linux and Windows uploaded installers.
Both Mac jobs then sat queued for about 15 minutes and were cancelled with
`runner_id` 0 and no steps. GitHub annotated them "The job was not acquired by
Runner of type hosted even after multiple attempts". Update manifest, Mark
Latest, and the extension job were skipped, so the release had no dmg and no
`latest.json`.

`release.yml` has no `timeout-minutes` and no workflow concurrency that would
cancel those jobs. CI already retries a no-runner Mac cancel once. The tagged
release now does the same for Apple Silicon and Intel, and a platform gate
lets the later jobs run only when every installer is present.

## Ruled out

- Raising `timeout-minutes`. The jobs never started, so a longer build timeout
  would not help.
- Leaving the Mac jobs in the matrix with no retry. A no-runner cancel then
  fails the whole publish job and skips the manifest.

## Done when

- [x] A no-runner cancel of either Mac job is retried once.
- [x] A real Mac build failure is not retried.
- [x] The manifest, Latest mark, and extension wait for every platform.
