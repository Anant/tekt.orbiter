---
issue: 45
title: orbit needs an update automatic on packages
state: done
opened: 2026-11-30
closed: 2026-12-27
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
  `https://github.com/Anant/tekt.orbiter/releases/latest`, not a pinned tag.
- Every version tag, including an alpha, is a normal GitHub release (`prerelease: false`) marked
  Latest (`make_latest: true`). That is what makes `/releases/latest` and its direct downloads
  resolve. The version string can still be a semver prerelease (`0.3.0-alpha.N`). Those are
  different flags. Decided 2026-12-13. The alpha already published that day, `v0.3.0-alpha.6`,
  was marked Latest the same way.
- Latest is set once, after the installers and the extension are uploaded, and only when the
  tag is the same or newer than the release already marked Latest. The release is opened first
  with `make_latest: false`, because creating a non-prerelease otherwise becomes Latest
  immediately.
- The standing `updater` release keeps `make_latest: false`. It hosts `latest.json` and is not
  an installer, so it must never become the Latest download. The app still reads that feed.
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
- Publishing a version tag as a GitHub prerelease. `/releases/latest` hides those, so the
  download links would not resolve.
- Marking Latest from a platform job. Windows can finish before Linux uploads `install.sh` and
  `install.ps1`, and `/releases/latest/download/` then 404s if Linux fails. The previous
  release is what those commands should keep returning.
- An unconditional `--latest`. An older tag that finishes later would point the download page
  at the older build. The updater feed already refuses that for `latest.json`. The download
  page has to refuse it too.
- Marking the `updater` release as Latest, or omitting `make_latest: false` on its create and
  edit. A later publish would then replace the download page with the manifest release.
- Using GitHub Latest as the updater endpoint. That was already ruled out in #56, and it still is.
  Latest is only the page a person downloads from.
- An S3 or proxy update feed. The release people already download is the feed (#56).

## Done when

A dev build stamped from the latest tag is offered the next tag and is not offered the tag it
already follows. Check now times out at 15 seconds with the feed URL. A non-2xx names the status
and can be retried. A broken extension version is visible. `pnpm test` and `cargo test` cover the
order, and the four platform CI jobs are green.
