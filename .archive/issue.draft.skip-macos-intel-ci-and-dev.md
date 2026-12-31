---
issue: draft
title: Skip macOS Intel in PR CI and Dev prereleases
state: done
opened: 2026-12-21
closed: 2026-12-30
github:
owner: file
arkitype: [01]
prerequisites: []
---

# Skip macOS Intel in PR CI and Dev prereleases

Rahul asked to stop building macOS Intel on pull-request CI and on the rolling
`dev` prerelease, while tagged releases still ship `Orbiter_*_x64.dmg`.

## What

PR CI (`.github/workflows/ci.yml`) and the Dev prerelease
(`.github/workflows/dev-release.yml`) currently matrix `macos-15-intel` /
`x86_64-apple-darwin`. Those jobs are slow and have already failed on runner
timeouts. Tagged releases still need the Intel installer.

The Dev updater feed currently refuses a manifest that is missing
`darwin-x86_64`. Dropping the Intel job without changing that check would fail
the next merge to `dev` after the other platforms had already built.

## Why it matters

PR CI and Dev testers wait on an Intel Mac job that tagged releases still cover.
A Dev feed that cannot publish because Intel is absent would leave testers on
the previous stamp with no error they can act on except a red workflow.

## Ruled out

- Dropping macOS Intel from `.github/workflows/release.yml`. Real releases still
  build and ship the Intel DMG, the Intel updater archive, and `darwin-x86_64`
  in `updater/latest.json`.
- Making `darwin-x86_64` optional on the default assemble and verify path. A
  tagged release that lost the Intel signature must still fail loudly.
- Changing `install.sh` so an Intel Mac pretends a Dev DMG exists. The curl
  installer still names `_x64.dmg`; a Dev Intel download is out of scope here.

## Done when

PR CI and `dev-release.yml` build Linux x64, Windows x64, and macOS Apple
Silicon only. The Dev feed publishes without `darwin-x86_64`. Tagged releases
still require all four updater platforms. The PR targets `dev`.
