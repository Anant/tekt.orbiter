---
issue: 172
title: Setting: default browser for opening indexed chats (multi-browser aware)
state: in-progress
opened: 2026-12-13
closed:
github: https://github.com/Anant/tekt.orbiter/issues/172
owner: github
arkitype: [03, 02]
prerequisites: []
---

The GitHub issue is the report. This file is the reading used while building the desktop half.

## What

Chats indexed in Firefox open signed out when Orbiter launches Chrome, because the provider session lives in the browser that indexed them.

This change is the desktop half only. It detects installed browsers on macOS, Windows, and Linux, builds a launch command for a chosen browser, and remembers an optional `sourceBrowser` (name and profile) sent at pairing and import. The Settings screen, the per-item "Open in…", and the extension that sends the field come later.

## Ruled out

- Putting `sourceBrowser` on the item row. `store.rs` is the entity model and is being changed separately. The new `source_browsers` table is keyed by item id. A missing row reads as unknown, which is also what a chat saved before this field existed is.
- Guessing the browser from the user agent when the field is absent. The extension does not send it yet, and a guess would name the wrong browser.
- `cmd /c start` and `sh -c` for the launch. The URL is one argument. The Windows fallback is `rundll32 url.dll,FileProtocolHandler`, because a query string contains `&` and `start` would re-parse it.
- `open -a` on macOS. It drops `--profile-directory` once that browser is already running. The plan names the browser binary.
- A Linux Mint special case. Mint's Firefox is `firefox.desktop` plus `xdg-settings get default-web-browser`, the same facts other desktops report. mimeapps.list is only the fallback when that command is missing.
- The Settings control, the context-menu override, the per-provider default, and the index icon. Those need the extension and the window, which are later tasks.

## Lane: the browser Link is running in

Orbiter Link sends `browser` on the Link query (`GET /pair`, and later `/apps`, `/search`, `/chats`, `/renames`). The value is JSON `{ "name": "Brave" }`. `name` is the only field. The desktop stores it as `paired.kind` and the Connect status line shows it. A rename changes `paired.label` only; the status then reads `Work laptop (Brave)`. Two Chromium browsers that share an extension id are two rows: the stored origin is `{origin} browser:{name}`. L11's default-browser setting should read `kind`, not that suffix, and should not require a profile.

`/health` does not carry the field. A missing field is not a guess, and this report does not write `source_browsers`. Item `sourceBrowser` is still absent until a later lane sends it.

A LibreWolf or Waterfox that paired before this report was stored as `browser:firefox`, because that user agent contains `Firefox/` and those requests send no Origin. When that is the only headless row, the first report of the fork moves that row and keeps a renamed label. A second headless row means `browser:firefox` may be a real Firefox, and the fork is stored beside it.

### Ruled out here

- Sending a profile. Link cannot see it, and an empty profile would look like "the current one" to a launch.
- Storing the user agent or the brand list. The report is the name.
- Guessing when brands and the user agent do not name a browser. The field is omitted and the coarse label stays.
- Using this report to fill `sourceBrowser` on an indexed item. A chat with no source row stays unknown.
- Putting Brave on Chrome's brands. Brave copies Chrome's user agent and brand list, so the extension asks `navigator.brave.isBrave()` and only then falls back to the user agent.

## Done when

Detection and launch are pure functions, tested with file and environment fixtures for macOS, Windows, and Linux, including a Mint Firefox desktop file and the fallback when the chosen browser is not installed. An item with no source row reads as unknown. `cargo fmt --check` and `cargo test --manifest-path src-tauri/Cargo.toml` pass, and `pnpm test` passes. Live checks are on the pull request for Rahul. The extension and the Settings UI are not part of this change.
