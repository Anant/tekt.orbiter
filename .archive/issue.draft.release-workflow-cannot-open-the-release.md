---
issue: draft
title: release workflow cannot open the release
state: done
opened: 2026-12-29
closed: 2026-12-29
github:
owner: file
arkitype: [01]
prerequisites: []
---

# The release workflow fails before any installer is built

## What

The `v0.3.0-alpha.7` tag was the first run of the "Open the release" job added in #189. That job
calls `gh release` with no checkout and no `GH_REPO`, so gh stopped with "not a git repository"
and every build was skipped. The step now sets `GH_REPO`.

The same job created the release with the notes "Building installers." `tauri-action@v0` writes
`releaseBody` only when it creates the release itself, so the download page would have kept that
placeholder. The notes now live on the step that creates the release.

Every other job that calls `gh` checks out the repository first.

## Ruled out

- Adding `actions/checkout` to the prepare job. It reads no files, so naming the repository is enough.
- Leaving `releaseBody` on tauri-action as well. A second copy would be edited and never published.

## Done when

- [x] The prepare step names the repository with `GH_REPO`.
- [x] The release is created with the download notes.
