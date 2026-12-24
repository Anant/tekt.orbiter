---
issue: 325
title: "[N6] Store compliance: privacy policy, disclosure screen, Firefox data declaration"
state: in-progress
opened: 2026-12-22
closed:
github: https://github.com/Anant/tekt.orbiter/issues/325
owner: github
arkitype: [03, 04]
prerequisites: []
---

# What the three stores ask for before Orbiter Link can be submitted

The GitHub issue is the report. This file is the reading used while building it.

## What

- **Policy:** `docs/store/privacy-policy.md`, linked from the Chrome, Edge and Firefox sections of
  `docs/store/orbiter-link.md`. The URL is the `main` path, because releases are cut from `main`.
- **Disclosure:** Import opens it and reads nothing until **Agree and import**. The text lives once,
  in `browser-extension/background/disclosure.js`, and a test finds each line in the policy.
- **The worker checks the answer**, not only the popup. The Grok catch-up after an update has no
  window, so a check in the popup alone would let it read before anyone agreed. An already-paired
  browser is therefore asked once too, and catches up when the person agrees.
- **Turning it off** is in the settings of the popup and the side panel, and stops an import that is
  running. Each run watches the answer for itself (`watchAgreement`), and a no lasts for that run. It
  is looked at before every provider request, every tab opened to read one, every batch and the
  reconciliation. `rethrowCancel` comes first in each catch that would otherwise carry on. The counts
  of the batches Orbiter saved are kept in the report.
- **Firefox:** `data_collection_permissions` with four required types, and `strict_min_version` 140.
  `scripts/package-extension.mjs` refuses to package anything else.
- **Edge:** its own description, which opens with the desktop-app requirement (Edge policy 1.2.3).

## Ruled out

- **Declaring `none` because nothing leaves the computer.** Mozilla counts data handled outside the
  add-on or the local browser, and names native apps. The Orbiter app is one.
- **Staying on Firefox 128.** Firefox shows the declaration at install only from 140. Below that the
  policy wants a second consent screen right after install, covering search and saving too.
- **A notice instead of a question.** Chrome asks for an action that clearly agrees.
- **Asking again on every import.** The answer is kept with a version, and a changed text asks again.
- **Checking the stored answer only between lists.** One list can be two scans of many pages, then many
  batches, then a reconciliation that deletes. All of that went on after the person said no.
- **Letting a run carry on because the person agreed again.** Agreeing again starts a new import.
- **Leaving Claude on the organization the import switched to.** Putting it back is the one thing a
  cancelled import still does on a chat site. It reads no list.
- **Gating Save current tab and search behind the same screen.** The issue is the first import. Those
  are a click or typing on a labelled control, and the policy covers them.
- **Declaring `technicalAndInteraction` now.** It may cover the browser name Link sends. It can only be
  optional, and a temporary add-on starts with it off, so honouring it would stop recording which
  browser a Firefox chat came from (#172). Open in `docs/store/orbiter-link.md`; decide it before the
  Firefox submission.

## Done when

- The policy URL opens from `main` and is in all three listings.
- A browser that has not agreed reads no chat list, from the popup or in the background.
- `web-ext lint` no longer reports `MISSING_DATA_COLLECTION_PERMISSIONS`.
