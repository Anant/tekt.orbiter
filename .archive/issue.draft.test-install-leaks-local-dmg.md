---
issue: draft
title: test install leaks local dmg
state: done
opened: 2026-12-27
closed: 2026-12-27
github: 
arkitype: []
prerequisites: []
---

# The macOS build fails in the installer test since the one-line install

## What

Found by the alpha.7 release PR (#407), the first macOS run since #397. `ci.yml` runs
`scripts/test-install.sh` on a Mac with `ORBIT_LOCAL_DMG` set, for the file's last section.
#397 added a section that installs from a made-up release and expects the Orbiter Link folder,
and `install.sh` reads `ORBIT_LOCAL_DMG` or `ORBIT_LOCAL_TGZ` as "the caller brought its own
app, so do not fetch Orbiter Link". The folder was never made and `grep` failed with exit 2.

`from_release` now clears both variables for its own calls.

## Why it was not seen

macOS Apple Silicon is skipped on pull requests to `dev`, and `install.yml`'s Mac jobs call the
test without the variable. Reproduced on Linux with `ORBIT_LOCAL_DMG=/nonexistent.dmg`.

## Ruled out

- Changing `install.sh`. Skipping Link when the caller passes its own app file is deliberate:
  that caller is a test that has no published extension to fetch.
- Dropping `ORBIT_LOCAL_DMG` from the workflow step. The last section needs it to install the
  dmg the job just built.

## Done when

- [x] `ORBIT_LOCAL_DMG=/nonexistent.dmg sh scripts/test-install.sh` passes on Linux.
- [x] macOS Apple Silicon passes on the release PR (#407, retry job).
