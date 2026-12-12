# #100 — Publish Orbiter Link on the Chrome Web Store

- **GitHub Issue:** https://github.com/Anant/tekt.orbiter/issues/100
- **Wave:** Wave 4 (Distribution, Signing & Auto-Updates)
- **Track:** Track F — Release, Updater & Distribution (pairs with #101, #114)
- **Dependencies:** #99 (Orbiter / Orbiter Link rename — landed in PR #103), #89 (store-ready build prep), #97 (distinct extension icon/identity recommended before taking store screenshots).
- **Related:** #89, #101, #114, #45, #56, #94, #97

## Goal

Publish **Orbiter Link** on the Chrome Web Store so Chrome (and Brave/Vivaldi/Opera) users can install it in one click with automatic extension updates — eliminating manual Developer Mode zip loading and solving the Chrome half of #45/#56 extension updates.

## Current State

- `browser-extension/manifest.json` is already Manifest V3, named `"Orbiter Link"`, version `0.3.4`, with minimal permissions (`activeTab`, `scripting`, `storage`) and `optional_host_permissions` for `http://127.0.0.1/*` plus official provider origins.
- `.github/workflows/release.yml` attaches `Orbiter-Link-<version>.zip` and `.xpi`, and `orbiter-link-chrome-v<version>.zip` with Firefox-only keys removed (`scripts/package-extension.mjs`). Listing copy is `docs/store/orbiter-link.md`. The package is not submitted.
- Store listing metadata (privacy policy URL/text, permission justifications, 1280×800 screenshots, promo tiles) and publisher account ownership are not yet finalized in the repo.

## Acceptance Criteria

- [ ] **Manifest & permissions audit:** Verify `browser-extension/manifest.json` complies with Chrome Web Store MV3 policies:
  - Single-purpose description matches behavior.
  - Every permission (`activeTab`, `scripting`, `storage`) and `optional_host_permissions` entry has a written, accurate reviewer justification.
  - Zero remote code execution or broad `<all_urls>` host permissions.
- [ ] **Listing asset pack prepared in repo** (under `docs/store/chrome/` or release docs):
  - 128×128 icon, 1280×800 screenshots (under the Orbiter Link name and #97 distinct branding), short & full descriptions, and privacy disclosure matching Principle 2 (*"titles and links only, never message content, no cloud telemetry"*).
- [ ] **Owner approval gate:** Confirm Anant Corporation Chrome Web Store publisher account ownership and get Rahul's explicit go-ahead before uploading/submitting.
- [ ] **Post-publish verification:**
  - Record the published Chrome Web Store extension ID (permanent once published — see `break-freely-until-users` in `.arkitype/03-software.md`).
  - Verify pairing with the Orbiter desktop app over loopback (`127.0.0.1:41479–41483`) from the installed store build.
  - Verify automatic store update propagation on a subsequent version bump.
- [ ] **Docs & install page update:** Update `src-tauri/src/install_page.rs`, `README.md`, and `INSTALL.md` to link directly to the Chrome Web Store listing while keeping the GitHub release zip as an offline fallback.

## Target Files

**Owned (Track F):**
- `docs/store/` (new) — store listing copy, permission justifications, privacy disclosure, and screenshot checklist.
- `browser-extension/manifest.json` — only if Chrome Web Store validation requires metadata adjustments (keep Firefox `browser_specific_settings.gecko` intact).
- `src-tauri/src/install_page.rs` — add Chrome Web Store one-click link once live (keep zip fallback).
- `README.md`, `INSTALL.md` — add Chrome Web Store link once live.

**Shared / Avoid Touching in Parallel:**
- `browser-extension/providers.js` — owned by Track B.
- `browser-extension/popup.*` — owned by Track C (#97).

## Out of Scope / Guardrails

- **NO store submission without Rahul's explicit approval.** Preparation PRs only until go-ahead.
- Never broaden host permissions beyond `127.0.0.1` and explicit official provider domains.

## Test Plan

1. Run automated checks:
   ```sh
   pnpm build && pnpm test && cargo test --manifest-path src-tauri/Cargo.toml
   ```
2. Packaging & manifest validation:
   - Build the extension zip cleanly from `browser-extension/` (no dev junk files); verify `manifest.json` parses cleanly and loads in Chrome with zero manifest warnings.
3. Post-publish E2E check:
   - Install from the Chrome Web Store listing, pair with Orbiter desktop, run Save + Import, and verify `POST /chats` and `GET /search` work identically to unpacked builds.
