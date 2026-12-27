---
issue: 150
title: widget is near useless when you see it like this
state: done
opened: 2026-12-12
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/150
owner: github
arkitype: [04]
prerequisites: []
---

# The widget, when you can see it

The GitHub issue is the report, with the three screenshots. This file is the reading used while building it.

## What

The open panel is resizable and has no window chrome, so nothing shows where to grab it. Find and Projects spend the visible area on the provider chips, and the saved rows sit below the fold. Nothing says to pair Orbiter Link until Settings is already open, and Settings opens on the provider toggles, in a frame that is too short to use.

- Edges and corners draw a grip. The bottom-right corner is the one that reads as a resize. Dragging a grip calls `startResizeDragging`.
- While no browser is paired, and only after the service has answered, the robot carries a red **Pair** bubble. It is not drawn on the pill: that covered Projects. It opens Settings on Pairing.
- The provider chips are an Apps section under the saved list. The list scrolls. The chips stay at the bottom of the panel.
- Settings is a tabbed accordion in setup order: Setup (Pairing, Connection), Work (Providers, Sync), More (Appearance, Behavior, Advanced). One section is open. Pairing is the one Settings opens on.
- Opening Settings borrows a slightly larger frame and restores the previous size when it closes. `footprint()` is not given a new layout. A size that still matches the last `setSize` within the GTK border is the one restored. A collapsed window is not remembered as the open panel.

## Ruled out

- Changing `footprint()` or `layoutOf` because Settings is open. The borrowed width can cross the compact threshold. The layout stays the footprint's, or compact and tiny would flip for the duration.
- Trusting `outerSize()` when it still agrees with the last request within the border. That border is what walked the robot. A real drag, past that slack, on one axis, is kept on that axis only.
- Remembering the borrowed frame as the closed window. Collapsing still returns to the closed position `home` already held.
- Leaving the provider chips above the list and only shrinking them. The rows are what the panel is for.
- A Pair bubble before `service_info` answers. It would flash on every launch for someone already paired.
- Starting a provider import from Settings. Re-sync still re-reads the index on this computer. Import stays in Orbiter Link.
- Putting the inert Sync control or Show Grok back.

## Done when

The grip is visible on the native window and starts a resize drag. Unpaired, the bubble says Pair and opens Pairing. The saved list is above Apps. Settings opens on Pairing, in the order above, and the window returns to the size it had. `npx tsc --noEmit`, `pnpm build`, and `pnpm test` pass, including the frame, grip, and badge tests.
