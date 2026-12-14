---
issue: draft
title: Keep three robot drawings, and park the cast mesh at four sizes
state: open
opened: 2026-12-14
closed:
github:
owner: file
arkitype: [04]
prerequisites: []
---

# Three robot drawings

## What

The desktop button keeps drawing the early procedural mascot. Two other drawings
stay in the tree for a later choice, and are not mounted:

- `original` — the can with eight equal lenses, box arms, and tread blocks.
- `early` — the procedural mascot in `src/Robot.tsx` and `src/mascot.mjs`. This
  is the one the button draws.
- `cast` — the gunmetal mesh reconstructed from the turnaround renders, as four
  GLBs (`orbit-s.glb`, `orbit-m.glb`, `orbit-l.glb`, `orbit-xl.glb`). Same
  shape, denser mesh and larger textures as the size goes up.

## Ruled out

- Mounting the cast, or adding a setting that selects a drawing. The button's
  prop stays `{ active?: boolean }` and still lazy-loads `src/Robot.tsx`.
- Deleting the original can or the early mascot when the cast arrived.
- Committing the 50 MB, 300k-face source. The four densities are the files a
  later stage size can pick up. They are not imported, so they are not in the
  robot chunk and not in the built app.
- Starting the genome (#17). These are three fixed drawings, not a configuration
  the app can mutate.

## Done when

A later change can import one cast size, or mount `original`, without those
files having to be found again. Until that change, opening the companion still
shows the early mascot.
