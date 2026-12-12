# #102 — Decide desktop distribution: Mac App Store, Microsoft Store, or signed direct downloads

- **GitHub Issue:** https://github.com/Anant/tekt.orbiter/issues/102
- **Wave:** Wave 4 (Distribution, Signing & Auto-Updates)
- **Track:** Track F — Release, Updater & Distribution (decision record first, no code changes required until decided)
- **Dependencies:** Links directly to #56 (update source & signing decision record) and governs #45 (automatic updates) and #94 (simpler install).
- **Related:** #56, #45, #94, #89

## Goal

Produce a clear, evidence-backed **Architecture Decision Record (ADR)** recommending how the Orbiter desktop app should be distributed on macOS and Windows — comparing **Mac App Store**, **Microsoft Store (MSIX)**, and **Signed Direct Downloads** (Apple Developer ID + Notarization; Windows Authenticode / Trusted Signing) — so signing, packaging, and self-update work follows one coherent plan.

## Current State

- `.github/workflows/release.yml` builds unsigned direct downloads on GitHub Releases: DMG (Apple Silicon & Intel), EXE & MSI (Windows), DEB / AppImage / tar.gz (Linux), plus `install.sh` / `install.ps1`.
- `.github/workflows/release.yml` already has hooks for Apple signing/notarization when `APPLE_*` secrets are provisioned.
- Orbiter uses the Tauri in-app updater (`src/updates.mjs`, signed `updater/latest.json` on GitHub Releases), binds a loopback HTTP service on `127.0.0.1:41479–41483`, launches local terminals/folders, and writes Claude Desktop's MCP config file (`src-tauri/src/claude_desktop.rs`).

## Acceptance Criteria

- [ ] **Mac App Store feasibility analysis:**
  - Evaluate macOS App Sandbox restrictions against Orbiter's actual capabilities:
    - Loopback HTTP server (`com.apple.security.network.server` + `network.client`)
    - Launching arbitrary local folders (`open_folder`) and local terminals (`launch_code`)
    - Reading/writing Claude Desktop's config outside the app container (`~/Library/Application Support/Claude/claude_desktop_config.json`)
    - Prohibition on third-party self-updaters (must disable Tauri updater in MAS builds)
- [ ] **Microsoft Store feasibility analysis:**
  - Evaluate MSIX packaging & Store signing vs. Win32/FullTrust capabilities (`runFullTrust`), loopback permissions, terminal/folder launch, Claude Desktop config write, and Store-managed updates vs. Tauri updater.
- [ ] **Signed direct downloads analysis:**
  - Apple Developer ID certificate + notarization via existing `APPLE_*` workflow hooks (eliminates Gatekeeper "Open Anyway", keeps Tauri in-app updater).
  - Windows code signing (Azure Trusted Signing / EV or OV Authenticode certificate in CI) to eliminate SmartScreen warnings while keeping NSIS/MSI + Tauri updater.
- [ ] **Comparison matrix:** Weigh cost (annual fees/certs), review turnaround, update path, feature compatibility, and CI maintenance effort across all options (including a hybrid option, e.g. Signed Direct Downloads first + optional Microsoft Store MSIX later).
- [ ] **Recorded decision document:** Write the recommendation (e.g. in `.manage/issue.0102.desktop-distribution.md` or `docs/decisions/desktop-distribution.md`), cross-linked from #56, for Rahul's sign-off.
- [ ] **Owner gate:** No store submission or paid certificate purchase without Rahul's approval.

## Target Files

**Owned (Track F — documentation/decision only):**
- `docs/decisions/desktop-distribution.md` (new, or `.manage/` decision record) — the written ADR with comparison matrix and recommendation.
- `.github/workflows/release.yml` — read-only during decision phase; only edited in a follow-up PR once Rahul approves the chosen signing/packaging path.

**Shared / Avoid Touching:**
- All `src/`, `src-tauri/src/`, and `browser-extension/` files remain untouched in the decision PR.

## Out of Scope / Guardrails

- Do not submit to Mac App Store or Microsoft Store before Rahul approves the ADR.
- Do not remove Linux DEB/AppImage/tar.gz direct downloads.

## Test Plan

1. Technical verification (no app code changes):
   - Cross-check every capability cited in the ADR against actual code in `src-tauri/src/main.rs`, `src-tauri/src/service.rs`, `src-tauri/src/claude_desktop.rs`, `src-tauri/src/terminal.rs`, and `.github/workflows/release.yml`.
2. Review checklist:
   - Confirm ADR answers every checklist item in #102 and links cleanly to #56, #45, #94, and #89.
