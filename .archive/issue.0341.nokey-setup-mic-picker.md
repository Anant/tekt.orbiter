---
issue: 341
title: "[N22] Setup that works with no keys, plus a microphone picker"
state: done
opened: 2026-12-22
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/341
owner: github
arkitype: [03, 04]
prerequisites: []
---

# Setup with no keys, and a microphone picker

GitHub issue 341 is the request. This file is the reading used while building it.

## What was wrong

- Setup counted as done only when its fourth step was passed. After one skip, or with another page
  open, closing Settings remounted it at step 1 of 4.
- That answer was kept only in the webview's `localStorage`, which goes with the webview's profile.
- The companion showed "Allow the microphone?" at first launch, before anyone used voice.
- `Info.plist` had no `NSMicrophoneUsageDescription`, which macOS needs before it will ask.

## What was built

- **Any way past setup answers it**: a skip, Continue, Finish, another page, or closing Settings. The
  answer is the `setupDismissed` row of `settings`, read through `settings_snapshot`. The
  `localStorage` copy stays, because it answers before the snapshot arrives. A profile that finished
  setup in an earlier version is copied to the row.
- **Microphone input** in Settings → AI & Voice. The pick is `voice.microphone`, an id and a name.
  Every capture opens it. If it is gone, the system default opens and the voice line says so.
- **The question waits for the first press** of the chord or the mic button. A press while the window is
  hidden brings the window up, because the question cannot be answered there otherwise.

## Ruled out

- **Dismissing setup only at Finish or the last skip.** That is the bug. Closing Settings with nothing
  touched counts too: whoever wants setup has an entry for it in the list.
- **A field in the workspace's settings.** The window sends only the settings it knows, and two
  windows write it. A row of its own is never written back by either.
- **The picker inside setup.** Setup must be finishable without a microphone, so it lists none.
- **Falling back when permission is refused or the device is busy.** Another microphone would be
  opened behind the person's back. Only a device that is not there falls back.
- **Forgetting a pick when the device is missing.** A headset comes back.
- **Asking a device for its formats while listing.** That opens it on ALSA and WASAPI.
- **Every ALSA name for a card.** One card has several (`hw`, `plughw`, `dsnoop`, `sysdefault`). The
  list keeps `plughw`, which converts formats.

## Done when

- Setup finishes with no key, no microphone and no account, and stays away afterwards.
- A microphone can be picked in Settings, and the next capture uses it.
- Nothing at launch or in setup asks for the microphone.

## Where it stands (2026-12-26)

Merged to `dev` in #382. The three lines above are covered by tests. None has been walked through
by hand on a fresh install.
