---
issue: 172
title: Setting: default browser for opening indexed chats (multi-browser aware)
state: done
opened: 2026-12-13
closed: 2026-12-13
github: https://github.com/Anant/tekt.orbiter/issues/172
owner: github
arkitype: [03, 02]
prerequisites: []
---

The GitHub issue is the report. This file is the reading used while building it. The desktop half is above; the default-browser setting is the lane after it.

## What

Chats indexed in Firefox open signed out when Orbiter launches Chrome, because the provider session lives in the browser that indexed them.

This change is the desktop half only. It detects installed browsers on macOS, Windows, and Linux, builds a launch command for a chosen browser, and remembers an optional `sourceBrowser` (name and profile) sent at pairing and import. The Settings screen, the per-item "Open in…", and the extension that sends the field come later.

## Ruled out

- Putting `sourceBrowser` on the item row. `store.rs` is the entity model and is being changed separately. The new `source_browsers` table is keyed by item id. A missing row reads as unknown, which is also what a chat saved before this field existed is.
- Guessing the browser from the user agent when the field is absent. The extension does not send it yet, and a guess would name the wrong browser.
- `cmd /c start` and `sh -c` for the launch. The URL is one argument. The Windows fallback is `rundll32 url.dll,FileProtocolHandler`, because a query string contains `&` and `start` would re-parse it.
- `open -a` on macOS. It drops `--profile-directory` once that browser is already running. The plan names the browser binary.
- A Linux Mint special case. Mint's Firefox is `firefox.desktop` plus `xdg-settings get default-web-browser`, the same facts other desktops report. mimeapps.list is only the fallback when that command is missing.
- The Settings control, the context-menu override, the per-provider default, and the index icon. Those need the extension and the window, which are later tasks. The settings control is the lane below. The other three are still later.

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

## Lane: the default browser setting

Preferences → Behavior → Default browser. The stored value is `settings.defaultBrowser`: a browser name, or `''` for the system default. The name is `paired.kind` (shown with the rename, so a row labelled Work laptop reads `Work laptop (Brave)`) or the name of a browser the desktop already detected. It is not the ` browser:` origin suffix, and it is not a profile.

Every open of a provider page or other link Orbiter launches goes through that choice. A choice that is still installed is used even after Forget pairing, because the choice names the browser and the binary is still there. Otherwise the system default opens, and the status says which:

- still paired, binary not found: `{name} is not installed, so this opens in the system default browser.`
- other browsers are paired, this one is not, and it is not installed: `{name} is no longer paired, so this opens in the system default browser.`
- nothing is paired and it is not installed: `The paired browsers were forgotten, so {name} opens in the system default browser.`

A list of installed browsers that has not come back yet is not treated as "none". The named browser is still tried, and the launcher's own fallback is the status.

### Ruled out here

- `Auto (browser that indexed it)`. A missing row is not a guess. This setting is an explicit choice. The lane below is what sends `sourceBrowser` on an import.
- Hiding the control when one browser is paired. System default and that browser are different choices, and the bug is that they differ.
- A profile on the choice. Link cannot see one, and an empty profile would look like the current one.
- The per-item "Open in…", the per-provider default, and the index icon. Those are the lane below, not this setting. The per-provider default is `settings.providerBrowsers`, keyed by the provider id, not an edit to `providers`.

## Done when

Detection and launch are pure functions, tested with file and environment fixtures for macOS, Windows, and Linux, including a Mint Firefox desktop file and the fallback when the chosen browser is not installed. An item with no source row reads as unknown. `cargo fmt --check` and `cargo test --manifest-path src-tauri/Cargo.toml` pass, and `pnpm test` passes. Live checks are on the pull request for Rahul. The extension was not part of the desktop half.

The setting is done when the choice persists, the list is System default plus paired kinds (with the rename) plus installed browsers, and a choice that is unpaired, forgotten, or missing opens in the system default with the status above.

## Lane: the row, Open in…, and the per-provider choice

Link sends `sourceBrowser: { name }` on the import body. That is the same name it already reports, and it is not a profile. The desktop stores it in `source_browsers`, keyed by item id, and the window reads the list with `source_browsers`. A chat with no row shows no browser and no mark. The mark is the index icon: a small letter for a known browser, and the name (and profile, when one was stored) beside it.

Open in… is on the row menu. It lists System default, paired kinds with their rename, and installed browsers — the same list as Default browser. Picking one opens that item in that browser. A name that is unpaired, forgotten, or not installed falls back to the system default with the same three sentences.

`settings.providerBrowsers` is keyed by the provider id already in `providers`. A missing key inherits the global choice. `''` is the system default for that provider. Precedence is the provider, then the global choice, then the system default. The fallback sentences are unchanged.

### Ruled out here

- Putting `sourceBrowser` on the item. The table stays the record. The window reads it beside the row.
- Guessing a browser when Link sent no name. The row stays blank.
- Using the `browser` query by itself to fill an item. The body field is what writes the row. The query still only names `paired.kind`.
- Writing that row under the id Link just minted. A save of a chat already stored matches by URL and keeps the stored id, and the browser is written on that id. A stale copy, a rejected payload, and a tombstone the store refused do not get a row.
- Sending a profile. Link cannot see one.
- `Auto (browser that indexed it)`, and hiding the control when one browser is paired. Those were already ruled out. This lane does not put them back.
- Editing `providers.js` or `providers/`. The override is a setting, keyed by the id that list already has.

## Done when

Detection, launch, and the global setting are already in. This lane is done when each indexed item shows the browser Link recorded (name and mark, or nothing), Open in… uses the same list and the same fallback, a per-provider choice overrides the global one with that same fallback, and the checks below pass. The original Auto mode and the single-browser hide stay ruled out.
