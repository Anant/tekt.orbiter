---
issue: 56
title: Decision record: update source and signing for the app and extension
state: done
opened: 2026-12-06
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/56
owner: github
arkitype: [01, 04]
prerequisites: []
---

# Update source and signing

## Decision

The app updates through the Tauri updater. The manifest is `latest.json` on each versioned
GitHub release and on a standing release named `updater`. The app reads the `updater` release.
GitHub Latest is the download page, not the endpoint.

A version tag, including an alpha, is a normal release marked Latest (`prerelease: false`,
`make_latest: true`), so `/releases/latest` resolves. The `updater` release keeps
`make_latest: false` and stays off that page. Decided 2026-12-13, with #45. An older reading
said Latest could not be the download page because it hides prereleases. That is what this
rules out putting back: alphas are not published as GitHub prereleases.

The public key lives in `tauri.conf.json`. The private key and its password are the Actions
secrets `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. The app asks before
it installs. A check runs at launch and every 6 hours. A bad signature is shown. A missed network
check is not.

Orbit Link stays a zip and an xpi that the person loads. The manifest names its version, and the
app says when that version is newer than the one it was built with.

## Ruled out

- An update feed on S3 or a personal proxy. The release that people already download is the feed.
- Publishing a version tag as a GitHub prerelease, which hides it from `/releases/latest`.
- Letting the `updater` release become Latest. It is the feed address, not the installer page.
- Stripping the prerelease from the app version. An installed `0.3.0` would then be newer than
  `0.3.0-alpha.4`, and the updater would stay silent. MSI still gets a numeric
  `bundle.windows.wix.version`, because WiX rejects `alpha`.
- Installing the extension from the app. The browser has to load it.

## Done when

A published prerelease carries the installers, Orbit Link, and a `latest.json` whose signatures
verify against the public key in the app. An install of that build offers a later prerelease.
