---
issue: 119
title: Overhaul Settings so they are clear, useful, and not a list of toggles
state: done
opened: 2026-12-09
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/119
owner: github
arkitype: [03, 04]
prerequisites: [issue.0087.preferences-groups.md, issue.0088.copyable-mcp-link.md]
---

# Settings by what you are doing

The GitHub issue is the request. This file records the reading used while building it.

## What the panel shows

Five groups, each leading with a sentence of current state:

- **Apps.** Claude, ChatGPT, and Grok, each on or off, one of them the default. Grok Bot is
  not a row. Bots import with Grok, so a separate switch would disagree with the Grok switch.
  The "stays off" note was removed once that import existed.
- **Connect.** Who is paired, and when that browser was last seen. Orbiter Link (steps, pair,
  forget) and the MCP link (URL, connection JSON, Claude Desktop) sit under that sentence.
- **Import and index.** How many chats and projects are indexed, when Orbiter Link last posted a
  list, and Re-sync now. Backup and restore stay, because they work.
- **Updates.** The running version, the channel that version names, Check now, and install when
  a build is ready.
- **About.** What Orbiter does, the shortcut, and the 3D robot.

Last seen moves when that browser calls an extension route. A Chromium extension is named by its
origin. Firefox sends none, so a headless call on those routes moves only rows stored as
`browser:…`. `POST /mcp` does not move it: a copied connection holds the same token and is not
the browser. Last sync moves when a sweep is accepted, which is a finished provider list,
including one that changes nothing. Saving one chat uses the same route and does not move it.
A window save does not clear that stamp. Re-sync re-reads the rows, so a list the provider no
longer has drops out of Projects as well as out of the count. A missed update check is said in
Updates and does not open the toast, which has no dismiss and sits on the footer.

## Ruled out

- Keeping Sync labelled Coming soon. Issue 87 left it visible and inert. A control that cannot
  run is removed.
- A channel switch. There is one updater feed. A control that does not change it would be the
  same kind of dead switch.
- Starting a provider import from the desktop. Those lists are read in the signed-in browser.
  Re-sync now re-reads the index on this computer and says when the last import landed. It does
  not pretend to scan Claude, ChatGPT, or Grok.
- Treating every use of the pairing token as the browser having been seen. MCP clients hold the
  same token.
- Putting Show Grok back. The app list is the control.
- Renaming internal `orbit` identifiers. User-visible text says Orbiter or Orbiter Link.

## Done when

The five headings are on the panel, the live sentences are the ones the tests hold, Sync and
Show Grok are absent, and Re-sync now and Check now do the actions they name.
