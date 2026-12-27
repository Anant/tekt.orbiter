# Low-resolution and Windows placement

Locks the footprint and placement fixes from #108, #131 and #148 against #4 and #98.
`tests/placement-matrix.test.mjs` runs the geometry. The list under "Live checks for Rahul"
needs a Windows machine; this environment cannot show the window.

#138 steps Escape back through the search, then the pill. That sequence is on the live list
because only a real window can show it.

## What the matrix already checks

Screens 1280×720, 1366×768, 1440×900 and 1920×1080, at 100%, 125%, 150% and 175%, with the
taskbar on the bottom, the left and the top. A second monitor sits to the left or above the
primary, so its origin is negative, including mixed scales (100% beside 150%, 125% beside 175%).

For each of those:

- The open size from `fittedOpenSize` is never under 330×430, and it is never under
  `minWidth` / `minHeight` in `src-tauri/tauri.conf.json` (300×180). When the work area can
  hold that floor, the size fits in the work area. When it cannot (a 1280×720 panel at 175%
  is only about 731×411 logical pixels), the floor stands and the window pins to the near
  edge rather than asking for a size Tauri will refuse.
- An open panel stays inside the work area whenever that size fits, including in the corners
  and when the anchor is past the taskbar.
- A closed robot may cross a side by its transparent margin. A grabbable slice of the stage
  stays inside the work area. In the middle of the work area the whole closed window is inside.
- Opening and closing, where the open size fits, puts the robot back where it was.
- `placePill` (the move shortcut) keeps the whole window inside the work area at fractional
  scales, with the cursor in a corner or in the taskbar, and on a monitor whose origin is
  negative. A corner remembered in physical pixels comes back on that monitor.
- `src-tauri/tauri.conf.json` keeps `"resizable": true`. The only `outerSize` wait is the
  capped 15-frame sleep on the shrink path in `src/App.tsx`. An uncapped compare is what
  walked the robot up the screen.

## Live checks for Rahul

Run an installed build. After each drag, leave the robot alone for a couple of seconds: it
used to climb the screen on its own.

The common laptop is 1920×1080 at 125% with the taskbar on the bottom. Expect a closed window
about 318×180, only as wide as the pill, and an open window about 330×460. A thicker taskbar
shortens the open panel toward 330×430 and stops there. Search, scope, provider chips, rows
and Settings stay readable.

- [ ] 1920×1080 at 100%, 125%, 150% and 175%. At 125%, closed about 318×180 and open about 330×460. The robot is in the same place after open, close, and a relaunch.
- [ ] 1280×720, 1366×768 and 1440×900 at 100% and at 150%. The open panel stays a small companion and labels still fit. At 1280×720 and 175% the logical screen is about 731×411, shorter than the 430px open floor: the open window stays 330×430 and sits against the top of the work area.
- [ ] Taskbar on the bottom, then on the left, then on the top. Windows 11 ships the bar on the bottom, so the left and top positions need Windows 10 or a bar that can be moved. Corners and the move shortcut keep the pill clear of the bar.
- [ ] A second display arranged to the left of the primary, so its coordinates are negative. Where the hardware allows it, give the two screens different scaling (100% and 125%, or 100% and 150%). Ctrl+Alt+Shift+M with the pointer on the left screen parks the pill there. Quit and relaunch: the robot comes back on the left screen.
- [ ] Drag to each corner, and drop the robot so it hangs over the taskbar. It stays where it was let go. Closing the panel returns it to that place.
- [ ] Collapsed, the pill shows on hover or keyboard focus. One click opens it, another closes it. Double-click hides to the tray. Double-click the tray icon opens the robot, the pill and the panel on Find.
- [ ] Escape clears the search text, then hides the search, then hides the pill. One press, one step.
- [ ] With animation effects on, the head glance is prompt. Turn animation effects off (Settings, Accessibility, Visual effects): the head holds still.
- [ ] Open and close still change the window size. `"resizable": false` makes `setSize` do nothing, and the window stays at its starting size.
