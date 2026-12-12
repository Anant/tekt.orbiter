# #135 — Deep linking to Claude Desktop, ChatGPT/Codex Desktop, and Grok Desktop

- **GitHub Issue:** https://github.com/Anant/tekt.orbiter/issues/135
- **Wave:** Wave 3 (Desktop Deep Linking & Provider Parity)
- **Track:** Track E — Native Rust URL/App Launcher
- **Dependencies:** Grok Bot / ChatGPT Bot / Claude Coordinator indexing (#142, #143, #95) should land first so bots have canonical URLs to open.
- **Related:** #90, #95, #142, #143

## Goal

When opening a saved chat, project, or bot from Orbiter, optionally open it via the provider's installed **native desktop app** (Claude Desktop, ChatGPT Desktop / Codex Desktop, Grok Desktop if available) using verified OS deep-link / URI schemes so it switches tabs in the existing desktop process instead of spawning a new browser tab — with automatic, loud fallback to the official HTTPS web URL when the desktop app is not installed or does not support deep-linking that resource.

## Current State

- `src-tauri/src/main.rs:243` (`open_url`) validates every URL with `providers::validate_official_url(&url)` (HTTPS-only, strict `OFFICIAL_HOSTS` allowlist) and delegates to `open::that(parsed.as_str())`, which always opens the default web browser.
- `src-tauri/src/providers.rs` defines `OFFICIAL_HOSTS` and `PROVIDER_HOSTS` (HTTPS only).
- `src-tauri/src/claude_desktop.rs` already knows how to locate Claude Desktop on macOS/Windows/Linux for MCP config detection.
- No custom URI scheme mapping (`claude://`, `chatgpt://`, etc.) or desktop-app launch preference exists yet.

## Acceptance Criteria

- [ ] Research & document verified deep-link URI schemes (or CLI/OS handoff mechanisms) per provider and OS (macOS, Windows, Linux):
  - **Claude Desktop:** verify whether `claude://` supports direct `/chat/<uuid>` and `/project/<uuid>` navigation; document exact behavior or limitation.
  - **ChatGPT Desktop / Codex Desktop:** verify macOS/Windows URI schemes (`chatgpt://`, etc.) for `/c/<id>`, `/g/<id>`, and Codex threads.
  - **Grok / Grok Bot Desktop:** verify whether an official desktop app or PWA/scheme exists on macOS/Windows; if none exists, explicitly document web-only fallback.
- [ ] Add a pure, unit-tested resolver module (`src-tauri/src/deeplink.rs`) that maps a validated official HTTPS URL + provider + OS + installed-app check into either a verified deep-link target or the original HTTPS URL.
- [ ] Security invariant preserved: input URL MUST still pass `validate_official_url` / `validate_chat_url` first; deep-link construction only rewrites known path shapes (`/chat/<uuid>`, `/c/<id>`, `/project/<uuid>`, `/g/<id>`) using strict character allowlists (no command injection, no arbitrary scheme pass-through).
- [ ] If deep-link launch fails or the desktop app is not installed, fall back cleanly to the official HTTPS URL in the browser (never fail silently — Principle 6).
- [ ] User-controllable setting (defaulting safely — e.g. "Open in desktop app when installed" or per-provider preference) wired into `Settings` without breaking existing workspaces.

## Target Files

**Owned (Track E):**
- `src-tauri/src/deeplink.rs` (new) — URI scheme mapping, path sanitization, and OS app-detection helpers.
- `src-tauri/src/main.rs` — wire `open_url` (or new `open_item_url` command) to use `deeplink` resolver with HTTPS fallback.
- `src-tauri/src/providers.rs` — expose path-parsing helpers if shared.
- `.knowledge/provider.web.endpoints.md` (or new `.knowledge/provider.deeplinks.md`) — record observed vs. unsupported desktop deep-link schemes per OS.

**Shared / Coordinate Before Touching:**
- `src/Preferences.tsx` / `src/types.ts` — only if adding a UI toggle; keep the toggle minimal and coordinate with Track C (#97) / Track G (#89).

## Out of Scope / Guardrails

- Never bypass `OFFICIAL_HOSTS` validation or allow arbitrary custom URI schemes from user input or imported data.
- Do not auto-install desktop apps or require API keys (Principle 1).
- Do not claim macOS/Windows deep-link support without verifying on that OS (report untested platforms explicitly).

## Test Plan

1. Automated Rust checks:
   ```sh
   cargo test --manifest-path src-tauri/Cargo.toml
   cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
   ```
2. Unit tests in `src-tauri/src/deeplink.rs`:
   - Valid Claude/ChatGPT/Grok HTTPS URLs map to expected deep-link URIs when app is marked available.
   - Invalid hosts, query injection, path traversal (`..`), or unknown paths are rejected or safely fall back to validated HTTPS.
   - Missing desktop app returns HTTPS fallback.
3. Platform verification (macOS / Windows):
   - Click a saved Claude chat and ChatGPT chat in Orbiter with the respective desktop app running; verify it focuses/opens the conversation in the desktop app, and verify fallback to browser when the desktop app is uninstalled/disabled.
