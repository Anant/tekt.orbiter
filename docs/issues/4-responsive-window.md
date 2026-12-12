# #4 — Responsive window & compact footprint on low-resolution screens

- **GitHub Issue:** https://github.com/Anant/tekt.orbiter/issues/4
- **Wave:** Wave 2 (Desktop UX Polish & Onboarding)
- **Track:** Track H — Window Sizing, Placement & Responsive Layout (serialize with #98)
- **Dependencies:** Most core mechanics landed in earlier PRs (#22, #108, #131, #138); remaining work is cross-platform verification and final edge-case polish alongside #98.
- **Related:** #98, #12, #130, #132

## Goal

Finish and verify every acceptance criterion of #4 across Linux, macOS, and Windows so Orbiter stays small and unobtrusive on low-resolution screens (e.g. 1280×720, 1366×768): hover-only pill when collapsed, single-click toggle, double-click to tray, tray double-click to reopen, and a draggable panel that always opens into available screen real estate without walking across the screen.

## Current State

- **Already shipped:**
  - `src/placement.mjs`: `fittedOpenSize` caps open footprint at 20% of monitor work area; `place` anchors on the robot and opens the panel below or above (or diagonally away from side edges), shortening the scrollable panel when needed.
  - `src/App.tsx`: pill hidden until hover/focus in native collapsed mode, single-click toggles pill/panel (220 ms delay when tray exists), double-click hides to tray, Escape steps back (#138), move-pill shortcut (#131).
  - `src-tauri/src/main.rs`: Windows tray double-click opens robot, pill, and panel on Find.
  - Known GTK/Tauri trap resolved (`.archive/issue.draft.the-robot-walks-up-the-screen.md`): `"resizable": true` stays enabled and no `outerSize` equality loop exists.
- **Remaining to verify / close out:**
  - Confirm single-click on collapsed robot forces pill open cleanly vs. expanding panel as expected by #4's AC (`"click on the bot once to force open the pill, and another time to close the pill, and then double click puts in the tray"`).
  - Confirm low-res Linux (X11 + Wayland), macOS, and Windows behavior after recent UI additions (Sort bar #139, Scope bar #110, upcoming Bots filter #144) so the compact panel still fits comfortably without awkward scrolling or clipped chips.

## Acceptance Criteria

- [ ] Works cleanly on small/low-resolution screens (1280×720 / 1366×768 / 1280×680 work area) with zero clipped buttons or broken horizontal layout.
- [ ] When collapsed, the action pill appears only on mouse hover (or keyboard focus), never permanently occupying extra space unless clicked open.
- [ ] Robot click cadence works predictably without mis-triggering drags:
  - Single click toggles open/closed state (and respects drag threshold >= 5 px).
  - Double click hides to the system tray (only when a tray is supported, so the window is never stranded).
- [ ] Double-clicking the tray icon (on platforms that emit tray click events, e.g. Windows; menu Show/Hide on macOS/Linux AppIndicator) opens the robot, pill, and panel.
- [ ] Opening New chat / Find / Projects positions the draggable panel in available screen real estate (above when near bottom edge, shifted inward near left/right edges) and restores cleanly on collapse without window walk.
- [ ] No regression on GTK/Linux (`outerSize` vs `setSize`), macOS Dock overlap, or Windows taskbar overlap.

## Target Files

**Owned (Track H — serialize with #98):**
- `src/placement.mjs` — open-size fitting, above/below/edge anchoring, collapsed bounds.
- `src/App.tsx` — collapsed pill hover/click/double-click state machine and window `setSize`/`setPosition` calls.
- `src/styles.css` — compact responsive styles (coordinate carefully; single-line file).
- `src-tauri/src/main.rs` & `src-tauri/src/screen.rs` — tray double-click and monitor work-area detection (only if platform gaps remain).
- `tests/placement.test.mjs` — placement and low-resolution footprint tests.

**Shared / Avoid Touching in Parallel:**
- `src/Robot.tsx` — owned by Track D (#113).
- `browser-extension/*` — owned by Track B / Track C.

## Out of Scope / Guardrails

- Never set `"resizable": false` in `src-tauri/tauri.conf.json`.
- Never request a window size smaller than `minWidth`/`minHeight`.
- Do not add an `outerSize()` polling loop after `setSize()`.

## Test Plan

1. Run automated checks:
   ```sh
   pnpm build && pnpm test && cargo test --manifest-path src-tauri/Cargo.toml
   ```
2. Unit tests in `tests/placement.test.mjs`:
   - Bottom-edge, top-edge, left-corner, right-corner, and low-res (1280×680) placement cases.
   - Verify closing returns to exact pre-open anchor when not dragged.
3. Manual cross-platform check (Linux + Windows/macOS):
   - Test hover pill, single-click toggle, double-click to tray, tray restore, and dragging to all four screen corners on a low-resolution display.
