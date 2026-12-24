# 01 — Infrastructure

Runtime, packaging and release. Product-specific values come from the `SITE PROFILE` in `00`.

```yaml
runtime:
  shell: Tauri 2 (Rust)
  frontend: React 18 + TypeScript, Vite 6
  renderer: Three.js (lazy-loaded; see the robot toggle in 00)
  icons: lucide-react
  package_manager: pnpm
  node: ">=22"
  rust: stable, edition 2021
  database: SQLite via rusqlite (bundled), WAL
  http: tiny_http 0.12 (companion service on 41479–41483; workspace API on 41489–41493)

commands:
  install: pnpm install
  dev_desktop: pnpm tauri dev
  dev_browser: pnpm dev              # http://127.0.0.1:1420; the real workspace when Orbiter is running and the address had #token=<pairing token>, otherwise this browser only
  build_frontend: pnpm build         # tsc && vite build
  build_installers: pnpm tauri build
  test_frontend: pnpm test           # node --test tests/
  test_native: cargo test --manifest-path src-tauri/Cargo.toml
  format_check: cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
  full_check: pnpm build && pnpm test && cargo test --manifest-path src-tauri/Cargo.toml

window_shell:
  decorations: false
  transparent: false                 # solid #10171c, so nothing behind it shows through
  always_on_top: false               # raised once when summoned; held only while the microphone is open
  visible: false                     # starts hidden; minimised in the taskbar where there is no tray
  skip_taskbar: true
  shadow: false
  accept_first_mouse: true
  resizable: true
  note: >
    resizable MUST stay true. With "resizable": false Tauri silently ignores every programmatic
    setSize, which defeats the responsive sizing in 04 with no error anywhere.
  csp: >
    default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline';
    img-src 'self' data: blob:; font-src 'self';
    connect-src ipc: http://ipc.localhost http://127.0.0.1:1420 ws://127.0.0.1:1420
      http://127.0.0.1:41489 http://127.0.0.1:41490 http://127.0.0.1:41491
      http://127.0.0.1:41492 http://127.0.0.1:41493
      https://github.com https://release-assets.githubusercontent.com;
    object-src 'none'; base-uri 'self'
  macos_private_api: true            # was for the transparent window; unneeded now, not yet removed
  settings: 780x560, its own decorated window, not owned by the main one

environment_variables:
  consumed: none
  scrubbed_from_children: [ANTHROPIC_API_KEY, OPENAI_API_KEY, and other API-key variables]
  note: a launched terminal must not inherit a key that would switch a tool off the user's plan

ci:
  file: .github/workflows/ci.yml
  runs: frontend build, node tests, cargo test, cargo fmt, unsigned installers as artifacts
  note: >
    Linux x64 and Windows x64 run on every code change. macOS Apple Silicon is
    required on main PRs, main pushes, and workflow_dispatch on main. A PR that
    targets dev, a push to dev, or a manual run off main skips that job; CI Gate
    then requires cargo-deny and the Linux/Windows matrix. Tagged releases still
    build Apple Silicon and Intel.
release:
  file: .github/workflows/release.yml
  trigger: a pushed tag (git tag v0.2.0 && git push origin v0.2.0)
  version_source: the tag
dev_prerelease:
  file: .github/workflows/dev-release.yml
  trigger: a push to dev, or workflow_dispatch
  version_source: 0.3.0-dev.<run_number>
  release: rolling tag dev-latest, prerelease true, make_latest false
  feed: https://github.com/Anant/tekt.orbiter/releases/download/updater-dev/latest.json
  note: >
    Never marks Latest and never writes updater/latest.json. Windows publishes NSIS only,
    because MSI does not support Tauri's in-place updater. PR CI and this channel skip
    macOS Intel; tagged releases still ship Orbit_<v>_x64.dmg. The Dev feed may omit
    darwin-x86_64.
  targets:
    - { os: windows, artifact: "Orbit_<v>_x64-setup.exe" }
    - { os: macos,   artifact: "Orbit_<v>_aarch64.dmg" }
    - { os: linux,   artifact: "Orbit_<v>_amd64.AppImage" }
    - { os: linux,   artifact: "Orbit_<v>_amd64.deb" }
  signing:
    macos: automatic once APPLE_CERTIFICATE, APPLE_CERTIFICATE_PASSWORD, APPLE_SIGNING_IDENTITY,
           APPLE_ID, APPLE_PASSWORD, APPLE_TEAM_ID exist as repository secrets
    windows: Microsoft Artifact Signing, gated on AZURE_CLIENT_ID, AZURE_TENANT_ID,
             AZURE_SUBSCRIPTION_ID, AZURE_ARTIFACT_SIGNING_ENDPOINT,
             AZURE_ARTIFACT_SIGNING_ACCOUNT, AZURE_ARTIFACT_SIGNING_CERTIFICATE_PROFILE.
             Absent: unsigned installer, release stays green. Partial: the job fails.
             SignCommand runs during tauri build so the updater minisign signature is
             computed over the Authenticode-signed installer. See docs/windows-artifact-signing.md.
             Pull-request CI stays unsigned.

browser_extension:
  location: browser-extension/
  shared_ui: src/ui/ (tokens, local font faces, provider glyph and result rows)
  build: pnpm build:extension  # Vite HTML entries, plain worker modules in build-extension/
  watch: pnpm watch:extension  # reload unpacked build after changes
  package: pnpm package:extension  # builds first, writes archives to dist-extension/
  manifest: 3
  loaded_unpacked: Chrome/Edge via Load unpacked; Firefox via Load Temporary Add-on
  note: >
    One folder serves both. Firefox sends no Origin header once the extension holds the host
    permission, so the service treats a missing Origin as a headless caller, not as a web page.

open_decisions:
  - id: remote-mode
    question: How is a chosen remote server run and reached?
    constraint: >
      The current service's security model is loopback + one static token + an extension caller.
      None of that survives exposure to a network. Remote is a separate binary or mode with
      per-user credentials and TLS, not a bind-address flag. Optional OAuth sign-in uses a
      local loopback redirect; index sync talks to user-owned storage from the desktop app.
      Neither widens this listener. See .knowledge/accounts.sync.md (#229).
    leaning: reach a self-hosted instance over a private network (e.g. a tailnet) before
             attempting anything public
    affects: [03]
  - id: mobile-shell
    question: PWA or native for the phone?
    leaning: PWA first — the frontend is already a browser app
    see: .manage/issue.0015.mobile-client.md
```
