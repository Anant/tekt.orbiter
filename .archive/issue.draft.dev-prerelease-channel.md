---
issue: draft
title: Dev-channel prereleases and silent in-app self-updates
state: done
opened: 2026-12-21
closed: 2026-12-30
github:
owner: file
arkitype: [01, 04]
prerequisites: [issue.0045.automatic-package-updates.md, issue.0056.update-source.md]
---

# Dev-channel prereleases and silent in-app self-updates

Every merge to `dev` should produce installers testers can run, and those installs
should update themselves in place. The stable feed, GitHub Latest, and the
`updater/latest.json` address stay what tagged releases already publish.

## What

A push to `dev` (and `workflow_dispatch`) builds Windows NSIS, Linux AppImage and
deb, and macOS Apple Silicon, stamped `0.3.0-dev.<run_number>`. macOS Intel stays
on tagged releases. The installers
land on a rolling GitHub prerelease tagged `dev-latest` (`prerelease: true`,
`make_latest: false`). A separate signed feed lives at
`https://github.com/Anant/tekt.orbiter/releases/download/updater-dev/latest.json`.

The app still asks before it installs. **Install and restart** downloads and
installs through the Tauri updater (`downloadAndInstall` + `relaunch`) on
Windows NSIS, macOS `.app.tar.gz`, and Linux AppImage. Windows uses
`installMode: quiet`, which is silent for the current-user NSIS install Orbiter
already ships. Preferences can point the check at Stable or Dev.

## Why it matters

Testers on `dev` currently wait for the next tag, or they download a CI artifact
by hand. A rolling prerelease plus its own feed lets an installed dev build pick
up the next merge without touching the download page people already use.

## Ruled out

- Publishing a `dev` build onto `updater/latest.json`. Installed release builds
  would then see a version whose installers are not on Latest. That was already
  ruled out in #45; the new feed is a second address, not a rewrite of the first.
- Marking `dev-latest` or `updater-dev` as Latest. `/releases/latest` is the
  download page for tagged releases.
- MSI as the Windows updater payload. Tauri's in-place updater installs the NSIS
  `.exe`. MSI stays a tagged-release download.
- Opening a browser download when the native updater can install. The browser
  path is what this work replaces.
- Installing without asking. Principle 5 and the #56 decision still hold: the
  app offers **Install and restart** or **Not now**. Quiet means the NSIS
  installer shows no wizard after that click.
- Leaving `windows.installMode` at `passive`. Passive still draws a progress
  window. Quiet is silent, and it works because the NSIS install is current-user.

## Done when

A merge to `dev` publishes `dev-latest` and replaces `updater-dev/latest.json`
without moving Latest or `updater/latest.json`. An install on the Dev channel is
offered the next `0.3.0-dev.N` and **Install and restart** updates in place.
`pnpm test` and `cargo test` cover the channel, the feed split, and quiet
Windows install. The PR targets `dev`.
