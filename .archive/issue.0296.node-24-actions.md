---
issue: 296
title: Migrate GitHub Actions workflows off deprecated Node 20 actions to Node 24
state: done
opened: 2026-12-21
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/296
owner: github
arkitype: [01]
prerequisites: []
---

# Migrate GitHub Actions workflows off deprecated Node 20 actions to Node 24

GitHub issue 296 is the request. This file is the reading used while building it.
N28 (retry macOS Apple Silicon once when no runner was assigned) lands in the
same change, because both edit `.github/workflows/`.

## What

Bump every workflow action that still declares `using: node20` to a release
that declares `using: node24`. In PR CI, retry the macOS Apple Silicon job once
when GitHub cancels it with no runner assigned (0 steps). Keep macOS Intel out
of `ci.yml` and `dev-release.yml`.

## Why it matters

Node 20 on Actions runners is deprecated. The only red job on `dev` has been
macOS Apple Silicon cancelled with `runner_id: 0` and an empty step list, which
then fails CI Gate.

## Ruled out

- Putting macOS Intel back into PR CI or the Dev prerelease. Tagged
  `release.yml` still builds `x86_64-apple-darwin`.
- Retrying a macOS job that actually ran and failed. Only a cancel with no
  runner is retried, and only once.
- Passing CI Gate when the retry is also cancelled. One retry is the relief;
  a second miss still fails loudly.
- Changing the app Node version. Workflows still install Node 22 for the build.

## Done when

Workflows use Node 24-compatible action majors. `ci.yml` retries macOS Apple
Silicon once after a no-runner cancel. Intel stays only in `release.yml`. The
PR targets `dev`.
