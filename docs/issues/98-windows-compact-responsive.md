# #98 — Make the Windows desktop robot and panel more compact and responsive

- **GitHub Issue:** https://github.com/Anant/tekt.orbiter/issues/98
- **Wave:** Wave 2 (Desktop UX Polish & Onboarding)
- **Track:** Track H — Window Sizing, Placement & Responsive Layout (serialize with #4)
- **Dependencies:** Shares placement/sizing code with #4; PR #108 already landed initial low-res fitting and faster head glance (`src/glance.mjs`).
- **Related:** #4, #113

## Goal

Verify and finish the Windows compact footprint, smooth/snappy head animation, and unobtrusive collapsible panel behavior so Orbiter feels light and responsive alongside other open Windows apps on standard and low-resolution displays (including 125%/150% Windows DPI scaling).

## Current State

- PR #108 (`f06d4b5`) landed initial improvements: `fittedOpenSize` in `src/placement.mjs` targets a 20% work-area footprint, `src/glance.mjs` sped up the head glance (`0.9` idle / `1.6` active vs. old `0.25`), and `src/App.tsx` applies `.compact` below `compact_below_width`.
- However, real Windows DPI scaling (125%–150% on 1366×768 and 1920×1080 laptops), collapsed stage footprint, and panel collapse/expand responsiveness have not been fully verified and signed off on Windows.
- Known GTK/Tauri traps (`CLAUDE.md`): `"resizable": true` must remain `true` in `src-tauri/tauri.conf.json`, and `setSize` must never request below `minWidth`/`minHeight`.

## Acceptance Criteria

- [ ] On Windows (including 100%, 125%, and 150% display scaling), the default collapsed robot + pill footprint is compact and does not obscure surrounding windows.
- [ ] Expanded panel opens deliberately (on click/shortcut, never unexpectedly), stays within the configured work-area footprint, and collapses cleanly back to the exact robot anchor.
- [ ] All controls (search input, scope buttons, provider chips, result rows, Settings) remain legible and clickable without horizontal overflow or clipped labels in compact mode.
- [ ] Head animation is smooth and responsive when animations are enabled, and stops completely when Windows "Show animations" / `prefers-reduced-motion: reduce` is active.
- [ ] Window drag, single-click toggle, and double-click to tray work cleanly on Windows without flicker or window-walk.
- [ ] Verified on a real Windows environment (or Windows child Devin) with screenshots showing collapsed and expanded states.

## Target Files

**Owned (Track H — serialize with #4):**
- `src/placement.mjs` — footprint ratio, DPI/work-area clamping, compact threshold tuning.
- `src/App.tsx` — compact sizing constants (`STAGE`, `MIN_WINDOW`, `FOOTPRINT`), expand/collapse responsiveness.
- `src/styles.css` — compact layout rules (coordinate carefully; single-line CSS file).
- `src/glance.mjs` — only if Windows animation cadence needs additional smoothing.
- `src-tauri/tauri.conf.json` — `minWidth` / `minHeight` only if lowered (MUST keep `"resizable": true`).
- `tests/placement.test.mjs`, `tests/glance.test.mjs` — regression tests for Windows 125%/150% logical work areas.

**Shared / Avoid Touching in Parallel:**
- `src/Robot.tsx` — visual redesign is Track D (#113).
- `browser-extension/*` — owned by Track B / Track C.

## Out of Scope / Guardrails

- Visual mascot redesign is #113; do not redesign the 3D mesh here.
- Never set `"resizable": false` in `tauri.conf.json` (breaks `setSize` silently).
- Never loop waiting for `outerSize()` to match `setSize()` (causes window walk).

## Test Plan

1. Run automated checks:
   ```sh
   pnpm build && pnpm test && cargo test --manifest-path src-tauri/Cargo.toml
   ```
2. Unit tests in `tests/placement.test.mjs`:
   - Test logical work areas corresponding to Windows 1366×768@100%, 1920×1080@150% (1280×680), and 1920×1080@125% (1536×824).
   - Verify fitted open size never exceeds footprint budget unless floored by `minWidth * minHeight`, and never drops below `minWidth`/`minHeight`.
3. Windows native verification:
   - Launch installed build on Windows; capture collapsed and expanded screenshots, verify tray double-click, drag, reduced-motion, and readability at compact width.
