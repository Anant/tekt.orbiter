---
issue: 268
title: Settings gear, Advanced Search filters, and cross-browser UX regression pass
state: in-progress
opened: 2026-12-21
closed:
github: https://github.com/Anant/tekt.orbiter/issues/268
owner: github
arkitype: [03, 04]
prerequisites: []
---

# Settings gear, Advanced Search filters, and a Chrome / Edge / Firefox pass

The GitHub issue is the report. This file is the reading used while building it.

## What

Orbiter Link's paired popup keeps pairing, host permissions, import and diagnostics behind the
Settings gear. The main view keeps the status dot, search, New chat, and results. An unpaired
popup still shows Allow Orbiter access / Pair this browser on that main view.

Settings is four sections: Connection, Access, Import, and default provider. The default is a
choice this browser remembers; Orbiter's own `defaultApp` stays the fallback. The same sections
sit in the side panel, which already opens Settings to pair (#394).

Full-page search gets a filter toggle in the field. It opens provider, type (chats / projects /
bots), pinned, and tags. Provider and type go to `GET /search`. Pinned and tags are applied to
the returned matches, because the route does not take them. Apply closes the panel and the
toggle shows how many filters are on.

## Why it matters

A paired browser should search and open chats. Setup belongs behind the gear. Search that cannot
narrow by pin or tag leaves those rows in a list of forty.

## Ruled out

- A separate `settings.html`. The popup and the panel already share `popup.js`; a third page
  would be a third pairing surface, and Firefox's `options_ui` already opens the panel.
- Writing the default provider back to Orbiter. `/apps` is a read. Changing the desktop default
  from the extension would be a new write, and the window already owns that setting.
- Asking `/search` for `pinned` or `tag`. The route takes `provider`, `type` and `limit`. A new
  query param is a desktop change this issue did not ask for.
- Counting pinned or tag matches in the extension from the whole index. The page is capped at
  forty, so those two filters run on the matches Orbiter already returned, as the issue says.
- Store screenshots at 1280×800, and publishing to Chrome, Edge or Firefox. Those need a listing
  and a signed-in store account (#114).
- Changing `.github/workflows/release.yml`, git tags, or the shared save path #330 rewrites.

## Done when

- [x] Paired popup: pairing, permission, import and diagnostics live under the gear.
- [x] Unpaired popup: a Pair / Allow access path on the main view.
- [x] Advanced Search: toggle, filters, Apply, active-filter count.
- [x] Import, report and diagnostics still work from Settings.
- [x] Tests cover Firefox manifest differences without changing the Chrome/Edge packages.
- [x] Keyboard names and visible focus on the gear, split button, tray, results and filters.
- [ ] Hand check in Chrome, Edge and Firefox.
- [ ] Store screenshots and store publishing (#114).
