---
issue: draft
title: A keychain unlock prompt freezes Orbiter until it is answered
state: open
opened: 2026-12-26
closed:
github:
owner: file
arkitype: [03]
prerequisites: []
---

# A keychain unlock prompt freezes Orbiter until it is answered

## What

`model_key_set`, the read, and `model_key_delete` are synchronous Tauri commands. On Linux with a
locked Secret Service collection, saving or deleting a key waits for the unlock prompt on the
desktop thread. Orbiter takes no clicks and no shortcuts while the prompt is open. Raised in review
of #385 and left as it was there: the command shape predates that change.

Two smaller things from the same review, both answered and not changed:

- With no default collection, a first save fails. It now says so and asks the user to unlock or
  create the login keyring.
- A key saved before the upgrade lives in the kernel keyring and is not read from there. It is
  asked for again.

## Why it matters

Since #340 every Linux key goes through Secret Service, so a locked keyring at first save is the
ordinary case after a login without auto-unlock, not a rare one.

## Ruled out

- Creating a vault for the user. Orbiter does not make a collection on their behalf.
- Reading the kernel keyring as a fallback. It never survived a reboot, which was the bug.

## Done when

Saving, reading and deleting a key run off the desktop thread, the window stays responsive while
the unlock prompt is open, and Stop and the shortcuts still work during it.
