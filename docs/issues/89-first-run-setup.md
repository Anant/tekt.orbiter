# #89 — First-run setup for anyone: guided Orbiter Link install, pairing & signed extension prep

- **GitHub Issue:** https://github.com/Anant/tekt.orbiter/issues/89
- **Wave:** Wave 2 (Desktop UX Polish & Onboarding)
- **Track:** Track G — Install Docs, Install Page & First-Run Onboarding (pairs with #94; feeds into #100/#101)
- **Dependencies:** Builds on #75 (one-download installers), #88 (copyable MCP link), #99 (Orbiter / Orbiter Link rename), and #97 (surface clarity).
- **Related:** #75, #88, #94, #97, #100, #101, #51

## Goal

Deliver a zero-terminal, guided first-run experience inside the Orbiter desktop app that walks a non-technical user from fresh install to: (1) Orbiter Link installed & paired, (2) initial chat import completed, and (3) local AI assistant MCP connection checked/repaired — plus prepare store-ready extension build artifacts (without submitting to stores, which belongs to #100/#101).

## Current State

- One-download installers (DMG, EXE, MSI, tar.gz, `install.sh`, `install.ps1`) and local MCP (`src-tauri/src/mcp.rs`, `src-tauri/src/claude_desktop.rs`) shipped in v0.3.0-alpha.3 (#75, #74).
- `src/Preferences.tsx` has Connect controls (`Install Orbiter Link`, `Pair a browser`, `Connect with Claude`, `Copy connection JSON`, `Copy MCP URL`), and `src-tauri/src/install_page.rs` serves `GET /`.
- Preferences → Connect lists install, pair, import, and an optional assistant step from pairing and the index (`setupSteps` in `src/preference-groups.mjs`). The New chat screen is unchanged.
- `scripts/package-extension.mjs` builds the Firefox zip/xpi and the Chrome and Edge store zips. Listing copy is `docs/store/orbiter-link.md`. Nothing is submitted.
- Connect with Claude still writes the config and a backup. There is no separate check/repair command beyond that.

## Acceptance Criteria

- [ ] **Guided first-run flow in desktop app:**
  - Detect first-run / incomplete setup (no paired browser or 0 imported items) and offer a dismissible, non-blocking guided checklist (no terminal required):
    1. Install Orbiter Link (opens local guided install page or store listing when available).
    2. Pair browser (starts pairing window directly from the step and updates live when paired).
    3. Import existing chats (prompts user to click Import in Orbiter Link and shows live count once items arrive).
    4. Connect an AI assistant (optional step: one-click Claude Desktop config with backup, or copyable MCP URL/JSON for other local clients).
- [ ] **One-click assistant connection check & repair:**
  - Verify existing Claude Desktop MCP config (and provide clear copy/verify instructions for ChatGPT/Cursor/other MCP clients), writing a timestamped backup before any config modification.
- [ ] **Store-ready extension packaging (prepare only — NO store submission):**
  - Add/verify a repeatable packaging check (manifest permissions audit, icon sizes, privacy disclosure matching Principle 2, clean zip/xpi artifacts) ready for #100 (Chrome Web Store), #101 (Edge Add-ons), and Firefox AMO (#114).

## Target Files

**Owned (Track G):**
- `src/Preferences.tsx` & `src/preference-groups.mjs` — guided Connect checklist / assistant check-and-repair state helpers (coordinate with Track C #97 so status labels stay unified).
- `src-tauri/src/claude_desktop.rs` — config check/verify/repair command with safe backup.
- `src-tauri/src/install_page.rs` — browser-aware guided install steps.
- `scripts/` (new or existing release/packaging helper) & `docs/` — store-ready extension packaging checklist (prepare only).
- `tests/preferences.test.mjs` — unit tests for first-run checklist progression and assistant status states.

**Shared / Coordinate Before Touching:**
- `src/App.tsx` — minimal hook to surface the dismissible first-run banner/step when unpaired.
- `browser-extension/manifest.json` — audit only; do not break existing permissions or Firefox `orbit@anant.us` id.

## Out of Scope / Guardrails

- Do NOT submit to Chrome Web Store, Edge Add-ons, or Firefox AMO in this issue (explicitly owner-gated in #100, #101, #114).
- Never write the pairing token into Claude Desktop's stdio config (already enforced by `.arkitype/03-software.md`).

## Test Plan

1. Run automated checks:
   ```sh
   pnpm build && pnpm test && cargo test --manifest-path src-tauri/Cargo.toml
   ```
2. Rust unit tests in `src-tauri/src/claude_desktop.rs`:
   - Verify check/repair detects missing, valid, and stale MCP entries and creates a backup before editing.
3. Manual first-run walkthrough:
   - Start with a clean app-data directory; walk through steps 1–4 without touching a terminal; verify live status transitions at each step and verify dismiss/re-open works.
