# #101 — Publish Orbiter Link on Microsoft Edge Add-ons

- **GitHub Issue:** https://github.com/Anant/tekt.orbiter/issues/101
- **Wave:** Wave 4 (Distribution, Signing & Auto-Updates)
- **Track:** Track F — Release, Updater & Distribution (serialize with #100)
- **Dependencies:** #99 (Orbiter / Orbiter Link rename — landed in PR #103) and #100 (reuses the same MV3 build, privacy disclosures, and listing assets).
- **Related:** #100, #89, #114, #45, #56, #94

## Goal

Publish **Orbiter Link** on Microsoft Edge Add-ons so Windows/Edge users can install it in one click with automatic extension updates, removing manual Developer Mode zip loading on Edge.

## Current State

- The Edge zip is the Chrome store zip (`orbiter-link-edge-v<version>.zip`, same bytes), built by `scripts/package-extension.mjs` and attached on release. It is not submitted.
- `src-tauri/src/install_page.rs` already detects `Edg/` User-Agent and currently directs Edge users to `edge://extensions` + Developer mode + Load unpacked.
- No Microsoft Partner Center submission pack or Edge Add-ons listing URL exists yet.

## Acceptance Criteria

- [ ] Confirm the Chrome Web Store MV3 build (`browser-extension/`) passes Microsoft Edge Add-ons manifest/package validation, and document any Edge-specific differences (e.g. `gecko` key warning handling if any).
- [ ] Prepare Edge Add-ons listing assets under the **Orbiter Link** name (reusing #100 icon, screenshots, short/long descriptions, permission notes, and Principle 2 privacy disclosures).
- [ ] **Owner approval gate:** Confirm Microsoft Partner Center publisher account (Anant Corporation) and get Rahul's explicit go-ahead before uploading/submitting for certification.
- [ ] **Post-publish verification:**
  - Record the published Edge Add-ons extension ID.
  - Verify pairing with the Orbiter desktop app over loopback (`127.0.0.1:41479–41483`) from the certified Edge Add-ons build on Windows.
- [ ] **Docs & install page update:** Update `src-tauri/src/install_page.rs` (for `Edg/` User-Agent), `README.md`, and `INSTALL.md` with the Edge Add-ons listing link while keeping the zip fallback.

## Target Files

**Owned (Track F):**
- `docs/store/` — Edge Add-ons listing notes and certification checklist (shared pack with #100).
- `src-tauri/src/install_page.rs` — add Edge Add-ons one-click link for Edge browsers once live.
- `README.md`, `INSTALL.md` — add Edge Add-ons link once live.

**Shared / Avoid Touching in Parallel:**
- `browser-extension/providers.js` — owned by Track B.
- `browser-extension/popup.*` — owned by Track C (#97).

## Out of Scope / Guardrails

- **NO store upload or certification submission without Rahul's explicit approval.**
- Do not fork `browser-extension/` into separate Chrome vs. Edge codebases unless Partner Center rejects a specific manifest field (if so, strip only at zip-build time in a release script).

## Test Plan

1. Run automated checks:
   ```sh
   pnpm build && pnpm test && cargo test --manifest-path src-tauri/Cargo.toml
   ```
2. Validate Edge zip package:
   - Verify the zip loads cleanly in Edge with zero manifest errors and all icons/assets present.
3. Post-publish Windows Edge E2E check:
   - Install Orbiter Link from Microsoft Edge Add-ons, pair with Orbiter desktop, save a chat, run Import, and verify `install_page.rs` serves the Edge store link when requested with an `Edg/` User-Agent.
