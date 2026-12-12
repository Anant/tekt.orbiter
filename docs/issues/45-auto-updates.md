# #45 — Automatic updates for Orbiter desktop packages and Orbiter Link

- **GitHub Issue:** https://github.com/Anant/tekt.orbiter/issues/45
- **Wave:** Wave 4 (Distribution, Signing & Auto-Updates)
- **Track:** Track F — Release, Updater & Distribution
- **Dependencies:** Decision record #56 (settled: Tauri updater + GitHub `updater` release feed) and #102 (desktop distribution decision: store vs. signed direct downloads). Extension auto-updates are solved by #100 (Chrome Web Store), #101 (Edge Add-ons), and #114 (Firefox AMO). S3 index sync is tracked separately in #73 / #52.
- **Related:** #56, #100, #101, #102, #73, #52

## Goal

Ensure Orbiter desktop packages update reliably across macOS, Windows, and Linux with signed manifests and clear UX, ensure Orbiter Link updates seamlessly (via store listings once published, or clear in-app notice for unpacked installs), and clarify/close the S3-proxy update question from the original issue against the settled #56 decision.

## Current State

- The Tauri in-app updater is already implemented (`src/updates.mjs`, `scripts/assemble-update-manifest.mjs`, `scripts/publish-updater-feed.mjs`, `scripts/verify-update-signatures.mjs`, `.github/workflows/release.yml`), reading `https://github.com/Anant/tekt.orbiter/releases/download/updater/latest.json` on launch and every 6 hours.
- `src/updates.mjs` compares `manifest.extensionVersion` against `BUNDLED_EXTENSION_VERSION` (`0.3.4`) and shows a toast telling the user when a newer Orbiter Link zip/xpi is published.
- Remaining gaps:
  1. Windows and macOS binaries are still unsigned until #102 / signing secrets are configured (blocking frictionless auto-updates on macOS Gatekeeper / Windows SmartScreen).
  2. Extension auto-updates do not happen for unpacked zips (requires #100/#101/#114 store publishing).
  3. The original #45 comment asked about updating from a user's own S3 bucket/proxy — needs explicit alignment with #56 (binary updates stay signed via GitHub Releases / stores; index sync to S3 is #73/#52) or an optional custom-feed decision if enterprise self-hosting requires it.

## Acceptance Criteria

- [ ] Confirm and document in #45 / #56 whether binary update feeds stay exclusively on GitHub Releases (`updater/latest.json`) + browser/OS stores, keeping S3 strictly for workspace index sync (#73, #52).
- [ ] Verify end-to-end signed updater manifest generation and signature verification across macOS (arm64 + x64), Windows (NSIS/MSI), and Linux (AppImage/tar.gz) in `.github/workflows/release.yml`.
- [ ] Verify `src/updates.mjs` handles:
  - Prerelease-to-prerelease upgrades (`alpha.N` -> `alpha.N+1`) and prerelease-to-stable upgrades.
  - Explicit **Check now** timeout (`MANIFEST_CHECK_MS`) and loud failure reporting for bad signatures / malformed manifests (Principle 6).
  - Clean suppression of the manual-zip Orbiter Link update banner when the extension is store-managed (once #100/#101 ship).
- [ ] Update `VALIDATION.md` or release checklist with a concrete N-1 -> N upgrade smoke test.

## Target Files

**Owned (Track F):**
- `src/updates.mjs` — update manifest checks, extension-update notice logic.
- `tests/updates.test.mjs` — semver, channel, timeout, signature-failure, and extension-offer tests.
- `scripts/assemble-update-manifest.mjs`, `scripts/publish-updater-feed.mjs`, `scripts/verify-update-signatures.mjs` — manifest assembly & verification.
- `.github/workflows/release.yml` — updater artifact publishing and signing steps.

**Shared / Avoid Touching in Parallel:**
- `src/App.tsx` — toast rendering already wired; avoid edits unless changing update banner behavior.
- `browser-extension/providers.js` — owned by Track B.

## Out of Scope / Guardrails

- Do not bundle S3 index sync logic into the binary updater (index sync is #73 / #52).
- Never disable minisign/updater signature verification (Principle 6 + security).

## Test Plan

1. Run automated checks:
   ```sh
   pnpm build && pnpm test && cargo test --manifest-path src-tauri/Cargo.toml
   ```
2. Run updater script checks:
   ```sh
   node --test tests/updates.test.mjs
   ```
3. Release smoke test (on prerelease tag):
   - Install `v0.3.0-alpha.N`, publish `v0.3.0-alpha.N+1` to the `updater` feed, click Settings → Updates → **Check now**, install and restart, and confirm the new version launches with the existing SQLite index and paired browser intact.
