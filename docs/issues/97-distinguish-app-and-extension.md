# #97 — Make the Orbiter desktop app and browser extension easier to tell apart

- **GitHub Issue:** https://github.com/Anant/tekt.orbiter/issues/97
- **Wave:** Wave 1 (Active Parallel Track)
- **Track:** Track C — Extension Popup & Setup Surface Clarity
- **Dependencies:** Builds on #99 (Orbiter vs. Orbiter Link naming, PR #103) and Settings overhaul (#123). Pairs with #94 and #89.
- **Related:** #94, #89, #99, #100

## Goal

Make the distinction between **Orbiter** (the desktop companion app where you search, organize, and launch chats) and **Orbiter Link** (the browser extension that pairs your browser and imports/saves chats into the desktop app) unmistakable at a glance — through distinct visual cues, explicit labels, and a plain step-by-step connection status in both surfaces.

## Current State

- Both `src/App.tsx` and `browser-extension/popup.html` use the same `◉` glyph and similar "Orbiter" headers (`◉ Orbiter` vs `◉ Orbiter LINK`).
- `browser-extension/popup.html` shows a single status line (`Looking for Orbiter…`) and mixes Find, Save, and Import controls without explaining that the extension feeds the desktop app.
- `src/Preferences.tsx` (Connect group) shows pairing controls and MCP links, but a first-time user may not immediately see the four-stage status (app running -> extension installed -> browser paired -> chats imported).

## Acceptance Criteria

- [ ] **Distinct identity & icons:** Orbiter (desktop app) and Orbiter Link (browser extension) have clearly distinguishable header badges/subtitles and visually distinct icons (`browser-extension/icons/*` vs. `src-tauri/icons/*`).
- [ ] **Explicit role copy:**
  - Extension popup clearly states its role: e.g. *"Orbiter Link — browser connector (pairs your browser & imports chats into the Orbiter desktop app)"*.
  - Desktop Connect / setup section clearly states its role: *"Orbiter Desktop — your local chat index & launcher"*.
- [ ] **Plain 4-step status readout** visible during setup/connection so a first-time Windows user always knows where they are without asking:
  1. Desktop app open (`Running on port <N>` / `Not detected — open Orbiter desktop app`)
  2. Extension installed (in desktop Connect view, or implicit in popup)
  3. Browser paired (`Paired` / `Click Pair in Orbiter desktop, then Pair here`)
  4. Import status (`Not imported yet` / `Importing…` / `Imported N chats, M projects`)
- [ ] Extension popup preserves fast open time (PR #122) and all existing controls (Find, Save this chat, Import, Copy import report).
- [ ] Accessibility preserved (`role="status"`, clear button labels, readable contrast).

## Target Files

**Owned (Track C):**
- `browser-extension/popup.html` — distinct header badge, role subtitle, and clear setup/status block.
- `browser-extension/popup.js` — plain status state machine (app open -> permission -> paired -> import state).
- `browser-extension/popup.css` — styling for the distinct Orbiter Link header/badge and status steps.
- `browser-extension/icons/*` — distinct extension icon assets if updated (keep 16/32/48/128 PNGs valid for MV3).
- `src/Preferences.tsx` & `src/preference-groups.mjs` — plain step-by-step Connect status copy distinguishing desktop app vs. browser extension.
- `tests/preferences.test.mjs`, `tests/popup-open.test.mjs` — unit tests for status copy and popup state rendering.

**Shared / Avoid Touching in Parallel:**
- `src/App.tsx`, `src/providers.mjs` — owned by Track A (#144).
- `browser-extension/providers.js` — owned by Track B (#142/#143).

## Out of Scope / Guardrails

- Do not rename internal identifiers (`orbit`, `md.tekt.orbit`, `orbit@anant.us`, `orbit.sqlite`, `"orbit": true` health marker — see `ROADMAP.md` Names section).
- Do not change companion service HTTP routes or pairing token security (Principle 4).

## Test Plan

1. Run automated checks:
   ```sh
   pnpm build && pnpm test
   ```
2. Unit tests:
   - `tests/preferences.test.mjs`: verify Connect status text for unpaired, pairing-window-open, paired-no-import, and paired-with-import states.
   - `tests/popup-open.test.mjs`: verify popup renders distinct Orbiter Link header and plain status for desktop-offline, needs-permission, needs-pairing, and ready states.
3. Manual check:
   - Load unpacked `browser-extension/` in Chrome/Edge alongside the desktop app; verify side-by-side that a first-time user can tell which window is Orbiter Desktop and which is Orbiter Link.
