---
issue: 367
title: "[UI/Parity] P1: Shared ~400px docked side rail across Orbiter desktop and Orbiter Link browser sidePanel"
state: in-progress
opened: 2026-12-23
closed:
github: https://github.com/Anant/tekt.orbiter/issues/367
owner: github
arkitype: [03, 04]
prerequisites: [366]
---

# One docked rail, in the browser and on the desktop

GitHub issue #367. This file is our reading of it. The issue has two halves. The browser half and the
shared shell are built. The desktop half (dock left or right of the work area, the dock-side toggle,
collapse) waits for #366, which owns `src-tauri/` and the desktop shell.

## What was built

- `browser-extension/rail.css` and `rail.js`: colours, header, tabs, view, footer, the four tab names
  and the flat robot. `src/ui/rail.css` and `src/ui/rail.ts` hand the same files to the desktop. Every
  rule hangs off `.rail`, so importing them changes nothing until something asks.
- `panel.html`, one page for Chrome and Edge `side_panel` and Firefox `sidebar_action`. It runs
  `popup.js`; `panel.js` adds the tabs and follows the browser as tabs change.
- `background/surface.js` decides what the toolbar icon opens. The panel is the default. Settings can
  choose the popup, and the popup has "Open in side panel".
- One shortcut, `_execute_action` (Alt+Shift+O). It does whatever the icon does.
- `package-extension.mjs` writes three manifests: the zip keeps every key, the `.xpi` drops
  `side_panel` and `sidePanel`, the store zips drop `sidebar_action`.

## Decisions

- **The shared files live in `browser-extension/`, not `src/ui/`.** A checkout loads that folder
  unbuilt, and a page there cannot reach `../src`. `providers/marks.js` is shared the same way.
- **The popup stays in the manifest and is removed at run time.** A browser with no panel, or one that
  refuses it, still has an icon that opens something. `options_ui` opens the rail in a tab for a
  browser that accepts the panel and then shows nothing.
- **New chat puts `>` in the search field.** The field already means `search > prompt`, so the tab
  needs no second text box. Deleting the `>` goes back to Find.
- **The popup's text is addressed to a window.** Session storage is shared by every open panel, so
  the key carries the window id, and only the panel docked there takes it. When something else is
  already typed in that panel, it shows the popup's text and asks; neither text is dropped.
- **The waiting saves have one sender at a time.** Panels in several windows share the queue, so
  sending holds a Web Lock and then removes only what it sent (`browser-extension/queue.js`).

## Ruled out

- **A panel on provider sites only**, as `issue.draft.extension-surface-sidebar-newtab.md` had it. The
  approved design is the same rail everywhere. That draft's other limit stands: no notes on pages.
- **The `tabs` permission.** It would let the panel see every page's address. Without it the panel can
  offer to save a chat only on sites the person has allowed, and it says so.
- **A dock-side toggle in the browser.** The browser owns the side and the width.
- **Escape closing the panel.** It closes a popup. A docked panel is closed by what docked it.
- **A second Firefox command, `_execute_sidebar_action`.** It would ignore the popup choice, and Chrome
  would list it as a shortcut that does nothing.
- **One shared key for the popup's text, and clearing the queue after a send.** Both were built
  first. The first let another window take the text, and the second lost a chat saved mid-send.

## Checked by hand

Chromium and Firefox 162 on Linux, against a stand-in for the companion service: the icon (Chromium)
and the shortcut (both) open and close the panel, "Open in side panel" from the popup, Firefox with its
background page asleep, following tabs, and Orbiter quitting and coming back.

Not checked: Edge, Brave, Vivaldi, Opera, Arc, macOS, Windows, a real Orbiter, or a real provider page.

## Done when

The desktop draws the same rail, docks left or right and keeps the choice, and the issue's list is
ticked on `dev`.
