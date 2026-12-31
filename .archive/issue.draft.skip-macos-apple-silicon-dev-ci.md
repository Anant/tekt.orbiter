---
issue: draft
title: Skip macOS Apple Silicon in dev PR CI
state: done
opened: 2026-12-23
closed: 2026-12-30
github:
owner: file
arkitype: [01]
prerequisites: []
---

# Skip macOS Apple Silicon in dev PR CI

## What

PR CI (`.github/workflows/ci.yml`) currently builds macOS Apple Silicon on every
code change, including pull requests that target `dev` and pushes to `dev`.
Hosted Mac runners are scarce; a no-runner cancel has already been the only red
job on `dev`. Linux x64 and Windows x64 still cover the day-to-day compile,
test, and unsigned-installer path.

`build-macos` and `build-macos-retry` run only when the change is aimed at
`main`: a pull request whose base is `main`, a push to `main`, or
`workflow_dispatch` on `main`. A `dev` PR or `dev` push skips both jobs.
`CI Gate` then requires cargo-deny plus the Linux/Windows matrix, and accepts
`build-macos` as `skipped`. On `main`, the gate keeps the existing strict rule:
macOS Apple Silicon must succeed, or the one retry must succeed after a
0-step no-runner cancel.

## Why it matters

`dev` is the integration branch. Waiting on a Mac runner, or failing the gate
because GitHub cancelled that runner, blocks merges that Linux and Windows
already proved. `main` is the release line, so a merge there still has to
build the Apple Silicon installer.

## Ruled out

- Skipping macOS Apple Silicon on `main` PRs or `main` pushes. Those still
  require the Mac job, including the existing retry-after-no-runner-cancel
  path.
- Changing `.github/workflows/release.yml` or `.github/workflows/dev-release.yml`.
  Tagged releases stay strict. The rolling Dev prerelease already treats a
  missing Mac runner as optional; that is a different workflow.
- Putting macOS Intel back into PR CI. Tagged `release.yml` still builds
  `x86_64-apple-darwin`.
- Passing `CI Gate` on `main` when `build-macos` is `skipped`. A skip on the
  release line is a bug, not a fast path.
- Dropping the docs-only / non-code fast path. A Markdown-only change still
  passes `CI Gate` without Rust/Tauri builds.

## Done when

A code change on a `dev` PR or `dev` push runs cargo-deny, Linux x64, and
Windows x64, skips macOS Apple Silicon, and `CI Gate` succeeds. A code change
on a `main` PR or `main` push still requires macOS Apple Silicon (or the
existing one retry). The PR targets `dev`.
