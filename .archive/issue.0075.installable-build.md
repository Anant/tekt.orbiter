---
issue: 75
title: One-download install with the local MCP service and Claude Desktop hookup
state: done
opened: 2026-12-05
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/75
owner: github
arkitype: [01, 04]
prerequisites: [issue.0074.local-mcp.md]
---

# One download

## What

A prerelease, not a merge to main, with:

- macOS DMG (Apple silicon and Intel), Windows NSIS EXE and MSI, Linux `tar.gz` (the existing
  deb and AppImage stay)
- `install.sh` and `install.ps1`, attached to the release with the tag filled in
- Orbit Link as the existing zip plus an `.xpi` that is the same archive
- Claude Desktop connected by the installer or by Preferences / `orbiter mcp install`
- [INSTALL.md](../INSTALL.md) for the unsigned-build bypass, the extension steps, and the
  sample prompt

Bundle id `md.tekt.orbit`, product name Orbit, Cargo package `orbit`, and the extension id
`orbit@anant.us` are unchanged so a v0.1.0 database is still the one this build opens.

## Ruled out

- Merging to main. The prerelease is a tag on the integration branch.
- Signing and notarizing. INSTALL.md says how to get past Gatekeeper and SmartScreen.
- The installer loading the extension or starting Chrome, Edge, or Firefox. It starts Orbit and
  prints the steps. The install page from the running app is the guided step.
- A Linux tarball for arm. The script fails with that sentence rather than fetching the wrong file.
- Deleting the deb, AppImage, or NSIS builds to make room for the new artifacts.

## Done when

CI uploads the installers, `scripts/test-install.sh` shows the curl path installing into a temp
prefix and writing a Claude config with a backup, and INSTALL.md matches the artifacts.
