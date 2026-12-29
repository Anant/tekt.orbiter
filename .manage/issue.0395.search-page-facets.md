---
issue: 395
title: Faceted search on the full-page results
state: in-progress
opened: 2026-12-27
closed:
github: https://github.com/Anant/tekt.orbiter/issues/395
arkitype: [03, 04]
prerequisites: []
---

# Faceted search on the full-page results

## What

Orbiter Link's full page (`search.html`) gets two filter rows under the field: what to search
(All, Chats, Projects, Bots) and provider. Each chip carries the number it would list. The count
line says how many the page of forty left out ("Showing 40 of 213 results").

`/search?facets=1` adds `facets: { type: {...}, provider: {...} }` to the answer. Each group is
counted with the other filter applied and its own left open, in `index::facets`.

The same page is also the resume home. Empty query: a Continue strip of the three most recent
threads, then one tile per connected provider (Chats and Projects, four rows, relative times), a
collapsed Not connected row, Hide titles, and the keyboard hints. Typing swaps the tiles for the
ranked list the filters already narrow. Owner approval of that layout: 2026-12-29, Rahul.

The new-tab override is optional and off by default. Link settings is where it is turned on. The
browser home page is not overridden. `search.html` stays reachable as a normal page either way.

## Why it matters

The page showed forty rows and no way to narrow them or to know there were more. After that, it
still did not look like a place to land, which is what the issue asked for next.

## New tab mechanism

Chrome and Firefox cannot make `chrome_url_overrides.newtab` conditional. Declaring it takes every
new tab, including when a setting is off. Chrome's extension policy treats a new-tab page as a
single purpose and asks for a separate extension when the override is optional. Firefox shows the
override at install and, unlike Chrome, will not let an extension navigate back to `about:newtab`.

Chosen: a companion add-on, **Orbiter Link New Tab**. Its only job is the override. The main
Orbiter Link manifest does not declare `chrome_url_overrides`, so the main install prompt and
store review stay about pairing, saving and import. The companion copies the built search page
and asks the main add-on for index reads, so the pairing token never leaves Orbiter Link.
Turning the setting on in Link settings records the intent and tells the person to install the
companion. Turning it off tells them to remove the companion: the main add-on cannot unload
another add-on's override. Rows on the companion open in the same tab. Rows on the standalone
`search.html` open a new tab.

## Ruled out

- Counting in the extension from the rows it has. The page is capped at forty, so the numbers
  would be wrong exactly when filters matter.
- Sending facets on every `/search`. Counting walks every match; the popup opens on an empty
  query against thousands of rows and has a budget (see `find`).
- Remembering the filters across reloads. The query is a draft worth keeping; a forgotten filter
  that silently hides results is worse than choosing it again.
- Tag and pinned facets. Not asked for yet, and tags are unbounded; they need a design first.
- Putting `chrome_url_overrides.newtab` on the main Orbiter Link manifest. Every installer would
  be asked to replace the new tab, including people who never turn the setting on. That is the
  store-review cost the companion avoids.
- A lightweight override page on the main add-on that hands the tab back when the setting is
  off. Chrome can be sent to `chrome://new-tab-page/`; Firefox refuses `about:newtab`. The
  override would still be declared at install, and a default-off setting would still flash the
  extension page on every new tab.
- A second full build of Orbiter Link that differs only by the override. Two pairings, two
  storage jars, and two listings of the same product.
- Overriding the browser home page (`chrome_settings_overrides.homepage`). The owner ruled that
  out. Only an optional new tab was approved.
- Last-message snippets on the Continue strip. That is conversation text. The strip uses title,
  note, tags, provider and time, which the L0 index already stores.
- Recency order for the tiles. Spatial memory beats freshness on a page opened many times a day.
  Continue carries cross-provider recency. Tile order is the person's, and it is saved.

## Not in this change

- Store listings for the companion. Packaging can emit the companion archives; attaching them to
  a release waits on the release workflow, which this change does not touch.
- A visual pass in Chrome, Edge and Firefox on a real signed-in profile.

## Done when

- [x] Type and provider chips with counts; a zero cannot be chosen.
- [x] Choosing a chip narrows the search and the other row's counts.
- [x] An Orbiter without facets still shows chips, without numbers; one without `type=bot` says so.
- [ ] Empty query shows Continue, provider tiles, not-connected, signed-out and indexing states.
- [ ] Typing restores the ranked list and the existing chips.
- [ ] Keyboard: `/`, arrows, Enter, Ctrl/Cmd+Enter, Esc, 1–6.
- [ ] New tab override is a companion add-on, off until installed; `search.html` stays a normal page.
- [ ] Hand check in Chrome, Edge and Firefox.
