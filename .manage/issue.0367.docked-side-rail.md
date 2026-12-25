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

GitHub issue #367. This file is our reading of it. The issue has two halves: the browser panel with the
shared shell (#369), and the desktop window docked to a screen edge. Both are built.

## What was built: the browser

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

## What was built: the desktop

- `src-tauri/src/dock.rs` places the window: 400 logical pixels wide, the full height of the work area,
  flush with its left or right edge. It runs before the window is shown and again when the work area,
  the resolution or the scale changes.
- `dockSide` is saved with the other settings; right is the default. The header has a button for the
  other side, Settings → Window & Robot has the same choice, and dragging the header to the other half
  of a screen changes it too.
- The header, tabs, colours, footer and robot are the shared ones. One 1px line faces the work.
- Settings is centred, and steps off the rail only if it would cover it. The rail never moves for it.
- With the floating robot on, none of this runs and `src/placement.mjs` works as before.

## Decisions

- **Rust places the rail, not the webview.** It has to be right before the window is shown, and flush in
  the screen's own pixels. Windows is told physical pixels, position then size then position again,
  because moving onto a screen with another scale makes Windows resize the window. macOS and GTK are
  told points, size first.
- **Which screen.** Called from hidden, it comes up on the screen in use. Raised from behind other
  windows, it stays on its own. The move shortcut brings it to the screen in use, on the same side.
- **A drag ends in a snap.** Once the mouse button is up, the rail goes to the nearer edge of the screen
  it was dropped on. That is the screen under the pointer as it lets go, read by watching the button from
  the press on the header. The window can still be mostly on the screen it came from. A resize, a tile or
  a move that did not start on the header goes by the window instead. A size or place the window manager insists on is asked against once, not twice.
- **The work area is read every two seconds while the rail is up.** No event says a taskbar moved.
- **On Wayland the side controls are off.** The compositor places windows. The rail stands where it is
  put, with a line all round, and Settings says why. Its size is still ours, so a resize is undone there
  as elsewhere: asked once, and a compositor that insists is left alone.
- **The place kept for the floating robot is left alone** while docked. Turning it on goes through the
  same restoration as launch, and nothing is saved until that has finished.
- **On macOS, Settings and the rail are compared in points.** Each window is reported in pixels of its own
  screen's scale, so on unlike screens the same pixels are different places.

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

- **Reserving the space, so other windows stop at the rail.** That is an AppBar, and the collapsed edge
  sliver goes with it. Both are #368. Until then the rail covers what is under it.
- **A width the person can drag.** The rail is the browser panel's design width. The window stays
  `resizable` because a fixed one ignores `setSize`, and a pulled edge goes back.
- **A docked window that can also be left anywhere.** That was the plain window of #366. A free place and
  a kept side would argue over every drag. The floating robot is the one that goes where it is put.
- **Asking again until the window reports the place asked for.** GTK never quite does.
- **Moving a visible rail to the pointer's screen on every summon.** It would jump while being read.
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

## Checked by hand: the desktop

The debug build on Linux, Xvfb and openbox: both edges at 1920x1080 and 1366x768 and at 2x; a bar at the
bottom, made taller, and moved to the top; the toggle, Settings and a drag changing side; the side kept
after a restart; a window manager's resize undone; two screens of different sizes with the second one
lower, by summon, shortcut and drag; Settings beside the rail at 1366; the floating robot on, moved, off.

After review, the same way: a quick drag let go just over the join between the screens, both ways; the
floating robot turned back on with the rail on the other screen, and after three restarts; and under
sway, headless, the rail resized four ways, moved and tiled by the compositor.

Not checked: Windows, macOS, or two screens with different scales. The arithmetic for those is unit-tested,
and `dock.rs` and `settings_window.rs` were type-checked for Windows and macOS. On X11 under openbox GTK
leaves a panel on the second screen out of its work area, so the rail covers that one.

## Checked by hand: the browser

Chromium and Firefox 162 on Linux, against a stand-in for the companion service: the icon (Chromium)
and the shortcut (both) open and close the panel, "Open in side panel" from the popup, Firefox with its
background page asleep, following tabs, and Orbiter quitting and coming back.

Not checked: Edge, Brave, Vivaldi, Opera, Arc, macOS, Windows, a real Orbiter, or a real provider page.

## Done when

The desktop half is on `dev`, someone has seen it on Windows and macOS, and the issue's list is ticked.
