---
issue: 395
title: Faceted search on the full-page results
state: open
opened: 2026-12-27
closed:
github: https://github.com/Anant/tekt.orbiter/issues/395
arkitype: []
prerequisites: []
---

# Faceted search on the full-page results

## What

Orbiter Link's full page (`search.html`) gets two filter rows under the field: what to search
(All, Chats, Projects, Bots) and provider. Each chip carries the number it would list. The count
line says how many the page of forty left out ("Showing 40 of 213 results").

`/search?facets=1` adds `facets: { type: {...}, provider: {...} }` to the answer. Each group is
counted with the other filter applied and its own left open, in `index::facets`.

## Why it matters

The page showed forty rows and no way to narrow them or to know there were more.

## Ruled out

- Counting in the extension from the rows it has. The page is capped at forty, so the numbers
  would be wrong exactly when filters matter.
- Sending facets on every `/search`. Counting walks every match; the popup opens on an empty
  query against thousands of rows and has a budget (see `find`).
- Remembering the filters across reloads. The query is a draft worth keeping; a forgotten filter
  that silently hides results is worse than choosing it again.
- Tag and pinned facets. Not asked for yet, and tags are unbounded; they need a design first.

## Not in this change

- The issue also asks for this page to become the home page / new tab. That overrides a browser
  setting and needs a manifest permission and a store review note, so it is the owner's call.
- A visual pass beyond the filters. "Not suck" needs eyes on a real browser.

## Done when

- [x] Type and provider chips with counts; a zero cannot be chosen.
- [x] Choosing a chip narrows the search and the other row's counts.
- [x] An Orbiter without facets still shows chips, without numbers; one without `type=bot` says so.
- [ ] Hand check in Chrome, Edge and Firefox.
