# #113 — Redesign the Orbiter desktop robot

- **GitHub Issue:** https://github.com/Anant/tekt.orbiter/issues/113
- **Wave:** Wave 2 (Desktop UX Polish & Onboarding)
- **Track:** Track D — 3D Robot Component (fully file-isolated!)
- **Dependencies:** None; independent of window sizing (#4, #98) and search UI (#144). Feeds into #17 (declarative robot genome) later.
- **Related:** #98, #17

## Goal

Replace the current blocky procedural Three.js robot in `src/Robot.tsx` with a cleaner, friendlier, higher-craft Orbiter desktop mascot while preserving the thin `{ active }` prop boundary, lazy chunk loading, WebGL fallback, and `prefers-reduced-motion` compliance.

## Current State

- `src/Robot.tsx` (91 lines) builds a procedural Three.js cylinder/box robot with 8 panoramic camera lenses, heavy tires with 24 tread boxes each, and blocky box arms/fingers.
- Loaded lazily from `src/App.tsx` via `React.lazy(() => import('./Robot'))` so Three.js is never fetched when `settings.robot === false`.
- Animation math lives in `src/glance.mjs` (`advanceGlance`, `glanceAngle`), tested in `tests/glance.test.mjs`.
- `.arkitype/04-interface.md` notes the prop surface is deliberately thin (`{ active?: boolean }`) so the robot can be swapped without touching any other file.

## Acceptance Criteria

- [ ] Redesigned robot silhouette, proportions, materials, and lighting look cleaner, friendlier, and unmistakable at small desktop footprints (both normal and compact stage heights).
- [ ] Keeps the exact component contract: `export default function Robot({ active = false }: { active?: boolean })` and remains a lazy-loaded chunk.
- [ ] Respects `prefers-reduced-motion: reduce` (static friendly pose, zero idle loop jitter) and pauses rendering when `document.hidden` is true.
- [ ] WebGL initialization failure still renders a visible fallback mark (`robot-fallback`), never a blank box.
- [ ] Properly disposes all geometries, materials, and WebGL renderer on unmount (no GPU memory leak on toggling Settings → About → 3D robot).
- [ ] Does not degrade startup time or bundle size significantly (no multi-MB unoptimized texture/mesh bloat).
- [ ] Visual approval from the owner via live preview + screenshots/short GIF before merging.

## Target Files

**Owned (Track D):**
- `src/Robot.tsx` — redesigned Three.js geometry/materials/lighting (or lightweight GLB loader if chosen).
- `src/glance.mjs` — only if idle/active motion curves need tuning alongside the new head geometry.
- `tests/glance.test.mjs` — update/extend motion tests if `src/glance.mjs` changes.

**Shared / Avoid Touching:**
- `src/App.tsx`, `src/placement.mjs`, `src/styles.css` — keep changes out of window layout/placement (owned by #4/#98).

## Out of Scope / Guardrails

- Animation speed complaints and window/panel footprint are tracked in #98 and #4 — do not change window sizing or `placement.mjs` here.
- Full declarative JSON genome customization is deferred to #17 (keep internal structure clean so #17 can parameterize it later).

## Test Plan

1. Run automated checks:
   ```sh
   pnpm build && pnpm test
   ```
2. Verify code splitting: confirm `dist/assets/` still emits the Three.js robot in a separate lazy chunk.
3. Visual verification:
   - Capture screenshots and a short recording of the redesigned robot in collapsed/idle, expanded/active, compact mode, and `prefers-reduced-motion: reduce`.
   - Toggle Settings → About → 3D robot off/on repeatedly; verify clean mount/unmount and zero WebGL console warnings.
