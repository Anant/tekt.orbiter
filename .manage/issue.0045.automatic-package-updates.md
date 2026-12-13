---
issue: 45
title: orbit needs an update automatic on packages
state: in-progress
opened: 2026-11-30
closed:
github: https://github.com/Anant/tekt.orbiter/issues/45
owner: github
arkitype: [01, 04]
prerequisites: [issue.0056.update-source.md]
---

# Automatic updates

The report asks for package updates, including from an S3 bucket or proxy that also stores the
index. The update source is already decided in #56: the Tauri updater, a signed `latest.json` on
the standing `updater` release. This file is the reading of what #45 still required, and the
decisions Rahul made on 13 Dec 2026.

## Decisions

Make a failure easy to debug.

- The app `check()` waits 15 seconds and says so, naming the feed, with Check now as the next step.
- An `extensionVersion` that is not a version is shown as `unknown/invalid (raw value)`. It is not hidden.
- A non-2xx feed is shown with the HTTP status and the feed URL, and a Retry.
- A dev build is `{latest tag}.dev` (`0.3.0-alpha.6.dev` while the latest tag is `v0.3.0-alpha.6`).
  That is newer than the tag it follows and older than the next tag, so a dev build is offered an
  update every time a newer tag is published. It does not replace the standing feed.
- Download pages (the app install page, README, INSTALL.md, release notes) point at
  `https://github.com/Anant/tekt.orbiter/releases/latest`, not a pinned tag. The updater feed stays
  on the `updater` release, because GitHub Latest hides prereleases.
- No `storeManaged` flag. A store listing is not something this build can see, so an extension
  update offer is not suppressed.
- Version order, including prereleases and the dev follow, is tested with the `semver` crate the
  updater plugin uses.

## Ruled out

- Leaving the dev checkout on `0.3.0-alpha.3`. A build of today's tree would be offered alpha.6,
  which is an older tree with a higher version.
- Publishing a `.dev` version onto the updater feed. Installed release builds would then see a
  version that has no installer.
- A new flag for store-managed Orbiter Link. There is no store listing to detect (#100, #101, #114).
- Using GitHub Latest as the updater endpoint. That was already ruled out in #56, and it still is.
  Latest is only the page a person downloads from.
- An S3 or proxy update feed. The release people already download is the feed (#56).

## Done when

A dev build stamped from the latest tag is offered the next tag and is not offered the tag it
already follows. Check now times out at 15 seconds with the feed URL. A non-2xx names the status
and can be retried. A broken extension version is visible. `pnpm test` and `cargo test` cover the
order, and the four platform CI jobs are green.
