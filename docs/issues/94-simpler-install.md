# #94 — Installing needs to be simpler

- **GitHub Issue:** https://github.com/Anant/tekt.orbiter/issues/94
- **Wave:** Wave 2 (Desktop UX Polish & Onboarding)
- **Track:** Track G — Install Docs, Install Page & First-Run Onboarding (coordinate with #89)
- **Dependencies:** Complements #97 (app vs. extension clarity) and #89 (guided first-run setup). Store links will later update these docs in #100/#101.
- **Related:** #89, #97, #100, #101, #102

## Goal

Make downloading, installing, connecting Orbiter to tools, and answering the first-run *"Where shall we begin?"* screen obvious to a non-technical user — with clear step-by-step screenshots, plain install instructions (no developer jargon), and an unambiguous empty-workspace vs. existing-conversations state on first open.

## Current State

- `INSTALL.md` and `README.md` open with a three-step install (desktop app, Orbiter Link, import or new chat) and point at `docs/screenshots/first-run.png`, `orbiter-link-popup.png`, and `import.png`.
- The New chat empty state in `src/App.tsx` is unchanged: it still asks "Where shall we begin?" and the index count lives in Preferences.
- `src-tauri/src/install_page.rs` serves `GET /` on the local companion port with browser-specific manual unpacked-extension instructions (`chrome://extensions`, `edge://extensions`, etc.).
- When Orbiter first opens on `view === 'new'` (`"Where shall we begin?"`), it shows provider launch cards and a small bottom callout (`"Already have a conversation? Save its link..."`), which does not clearly tell a new user whether they already have indexed conversations or how to import their existing history via Orbiter Link.

## Acceptance Criteria

- [ ] **Clearer install docs (`INSTALL.md` & `README.md`):**
  - Short, visual 3-step install guide (1. Install Orbiter desktop app, 2. Connect Orbiter Link in your browser, 3. Import your existing chats) with annotated screenshots of each step, including the *"Where shall we begin?"* screen.
  - Plain Windows SmartScreen / macOS "Open Anyway" callout while builds remain unsigned (until #102 signing lands).
- [ ] **Clearer first-run empty state in desktop UI:**
  - When `data.items.length === 0` (and/or no browser is paired), the `"Where shall we begin?"` / New chat panel explicitly indicates *"0 saved conversations yet"* and gives a clear primary path: **Start a new chat** OR **Import existing chats with Orbiter Link** (opening Connect/pairing directly).
  - When conversations ARE already saved (`data.items.length > 0`), show a quick cue (e.g. link to Find with count) so users immediately know whether they already have conversations indexed.
- [ ] **Local install page (`src-tauri/src/install_page.rs`):**
  - Uses plain language explaining what to download, how to load it, and what to click next to pair and import.

## Target Files

**Owned (Track G):**
- `INSTALL.md` — simplified visual install & tool-connection guide.
- `README.md` — concise quickstart section with first-run screenshot references.
- `src-tauri/src/install_page.rs` — clearer browser-detected install & pairing instructions.
- `docs/screenshots/*` — refreshed/annotated first-run screenshots if needed.

**Shared / Coordinate Before Touching:**
- `src/App.tsx` — first-run empty-state callout in `view === 'new'` (coordinate with Track A #144 and Track H #4/#98; keep diff isolated to the `view === 'new'` branch).

## Out of Scope / Guardrails

- Store publishing (Chrome Web Store / Edge Add-ons / desktop signing) is tracked in #100, #101, and #102 — keep manual zip instructions working as fallback until store listings exist.
- Do not require terminal commands for the happy path.

## Test Plan

1. Run automated checks:
   ```sh
   pnpm build && pnpm test && cargo test --manifest-path src-tauri/Cargo.toml
   ```
2. Verify local install page output:
   - Run `cargo test --manifest-path src-tauri/Cargo.toml install_page` to verify Chrome, Edge, Firefox, and fallback HTML rendering.
3. Walkthrough check:
   - Open Orbiter with a fresh empty workspace (`0` items) and with a populated workspace; confirm a first-time user can tell immediately whether chats exist and how to connect/import.
