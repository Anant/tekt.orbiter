---
issue: 393
title: Install instructions using Powershell / Bash for quick install / downlload of orbiter and orbiter link
state: done
opened: 2026-12-27
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/393
owner: github
arkitype: [01, 04]
prerequisites: [issue.0075.installable-build.md, issue.0094.simpler-install.md]
---

# One pasted line installs Orbiter and Orbiter Link

The request is on GitHub, with the plan in a comment. This file is what the build settled.

## What

- `scripts/install.ps1` and `scripts/install.sh` find the release themselves, check each download
  against the SHA-256 GitHub publishes, and unpack Orbiter Link as well as installing the app.
  Windows: `C:\Tekt\orbiter-<version>` and `C:\Tekt\orbiter-link-<version>`. macOS and Linux keep the
  app where it already went, and put the extension in `~/Tekt/orbiter-link-<version>`.
- `-Dev` / `--dev` takes `dev-latest`. The default is the release marked Latest.
- `-LinkOnly` / `--link-only` refreshes the extension alone, for testing, in a folder whose name does
  not change (`orbiter-link-dev`).
- `install.yml` runs the published install on clean Windows, macOS and Linux runners.
- README and INSTALL.md describe the dev build that exists: voice, Guide, Drive, docking, export.

## Found on the way

- `orbit.exe` is a windowed program. `& $exe mcp install` returned at once and `$LASTEXITCODE` was
  whatever came before, so the old check could fail a good install or pass a bad one. It waits now.
- `dev-latest` carries the previous build beside the current one, and the old script took the first
  match. Versions are compared with padded numbers: `dev.100` sorts before `dev.78` as text.

## Ruled out

- **A versioned folder for the tester's refresh.** Chrome and Edge derive an unpacked extension's id
  from its path, so every refresh would be a new extension, unpaired, beside the old one.
- **Deleting the previous version's app folder.** Someone may be going back to it. Windows registers
  one Orbiter, so an old folder is only disk space.
- **Installing when GitHub gives no checksum.** It stops and says so.
- **Skydive or Freefall in the name or tagline.** #243 keeps Skydive out of the branding. The README
  names them once, in a comparison, and credits Freefall for the MIT code Orbiter reuses.
- **Calling Orbiter open source, or saying it searches message text.** It is source-available under
  BSL 1.1, and it indexes titles, links and notes.

## Next, as its own issue

The app refreshes Orbiter Link itself. The dev feed names only `extensionVersion`, which stays at
0.3.5 across builds that differ, so the app cannot tell. It needs a build id and a signature for the
zip in the feed, one managed folder, and `chrome.runtime.reload()` from Orbiter Link once the files
are replaced. An unsigned zip must not be written into a folder a browser runs.

## Done when

`install.yml` is green for both channels, and the one-line commands in the README work from `main`.
