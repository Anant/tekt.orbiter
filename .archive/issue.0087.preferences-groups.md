---
issue: 87
title: Organize Orbiter Preferences into Connect Link, MCP, and Save
state: done
opened: 2026-12-07
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/87
owner: github
arkitype: [04]
prerequisites: []
---

# Preferences in three groups

The GitHub issue is the request. This file records the reading used while building it.

## What the panel shows

- **Connect Link:** Install Orbit Link, Pair a browser, Forget pairing.
- **MCP:** Connect with Claude, Copy connection JSON, Copy MCP URL.
- **Save:** Backup, Sync, Restore.

The app list and the 3D robot stay above the groups. They are not part of the three. Pair a
browser stays under Connect Link: Forget pairing is the control that undoes it, and hiding the
way to pair would leave the extension unable to connect.

The separate Show Grok switch was replaced by the app list (Claude, ChatGPT, and Grok, each
with the same on/off control and icon). Putting Show Grok back as a special case is ruled out.
Grok Bot is a row without a switch: no open link has been observed, so it cannot be turned on.

## Ruled out

- Enabling sync, or changing what backup and restore do. Sync is visible, labelled Coming soon,
  and has no handler. `disabled` is what keeps it from being activated.
- Renaming every existing "Orbit" string. New headings say what the issue asked. The install
  control keeps the existing "Install Orbit Link" label so it does not collide with the rename
  in #103.

## Done when

The three headings are on the Preferences panel, each control runs the action it names, and
Sync cannot be turned on. `tests/preferences.test.mjs` holds the group list and the enabled rule.
