---
issue: 94
title: Installing needs to be simpler
state: done
opened: 2026-12-08
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/94
owner: github
arkitype: [03, 04]
prerequisites: [issue.0089.first-run-checklist.md]
---

# The first screen says whether anything is saved

The GitHub issue is the request. This file records the reading used while building the part
that #89 left on the New chat screen and on the install page.

## What #177 already did

PR #177 (Refs #89) made Settings → Connect a dismissible checklist: install Orbiter Link, pair,
import, and an optional assistant, with marks from pairing and the index, and Claude Desktop
check-and-repair. That is how a person connects Orbiter to a browser and to Claude Desktop.
It does not change the New chat screen, `INSTALL.md`, `README.md`, or `install_page.rs`.

`INSTALL.md` and the README quickstart on `dev` already had three steps and the unsigned-build
warning. They still described the old New chat screen, which asked "Where shall we begin?" and
"Already have a conversation?" without saying whether the index was empty.

## What this adds

New chat, once the index has been read:

- Zero saved entries: "0 saved conversations yet", then **Start a new chat** (the provider
  cards) or **Import existing chats with Orbiter Link** (Settings → Connect, the pairing section).
- One or more saved entries: the count, and Open Find.

The count is `data.items.length`, chats and projects together. A saved project with no chats is
not an empty first run. The cue stays blank until the workspace has loaded, so a slow read is
not reported as zero. The old "Already have a conversation?" callout stays when something is
already saved. It is hidden on the empty screen, because that question is what the two paths
replace.

`GET /` says, in order, what to download, how to unzip and load it, what to click to pair, and
what to click to import. `chrome://` and `about:` stay as text. The page still has no token.

The quickstart in `INSTALL.md` and `README.md` is the same three steps, with the SmartScreen and
Open Anyway callout on that path, and pictures of the empty and saved New chat screens. The
one-line installer stays below Download. It is not the happy path.

## Ruled out

- A blocking gate on New chat. Dismiss still lives on the Connect checklist (#89).
- Writing any assistant config from this screen. Import opens Connect. Check and repair stays there.
- Store submission. The install page still says the extension is not in a store.
- Terminal commands on the three-step path.
- Guessing the count before `load_data` returns.

## Done when

`pnpm test` covers the empty cue, the counted cue, a refused non-number, and the three-step
quickstart. `cargo test install_page` sees download, load, pair, and import on the page, and
still sees no token. A signed-in walk of the desktop window is for Rahul.
