---
issue: 96
title: Chat import can finish without surfacing all available conversations
state: in-progress
opened: 2026-12-08
closed:
github: https://github.com/Anant/tekt.orbiter/issues/96
owner: github
arkitype: [03, 04]
prerequisites: []
---

# Import completeness report

The GitHub issue is the report. This file records what this lane ruled in and out. The signed-in check (a known older chat and a known recent chat each reopen at the original link) is still Rahul's, so the issue stays open.

## Ruled in

- After an import, each provider that was part of the run has a signed-in session row: added, filed, skipped (already saved), failed, and a reason.
- A Claude organization note is its own account row. The save counts stay on the session, because the saved rows are not tagged with an organization. The label travels with the list (`accounts`), because a name may contain a comma or parentheses and the sentence cannot be split back apart.
- An organization with no claude.ai chats is named and is not a retry. A refused organization is a retry.
- Unsupported surfaces already named in `NOT_INDEXED` are rows with failed 0. A retry will not index them. They are omitted when that provider was off or not in this catch-up.
- A retry hint names the rows that stopped early, failed to save, were refused permission, or were cut short by a throttle. A throttle says to wait a minute.
- An app that is off, a catch-up that did not include a provider, and a finished empty list do not ask for a retry.
- Two chat reads that disagree, or one that came back empty, still save what either of them found and do not ask for a retry. A sweep the companion refused because the list was short does.

## Reproduced offline, 2026-12-30

`tests/import-completeness.test.mjs` repeats the #174 fixture rows into lists long enough to page and runs the real import over them. No account was used, so this shows what the code did with these responses, not which of them a provider sent on the day of the report. Three causes, each of them a row the provider listed that Orbiter was never sent:

1. **A page was taken for the end of the list.** `pages` stopped at the first page that added nothing. A page the provider emptied, or one that was all archived projects, hid everything after it, and the report said the read finished. Both chat reads stopped at the same place, so they agreed, and the sweep was then allowed to remove the chats that were never read. Now only the provider's `total` ends the list, or a short page when there is none. A page that repeats the one before is reported as unfinished.
2. **The second read replaced the first.** Chats only the first read listed were dropped, whether the list had shifted between the two or the second was cut short. Now both are saved, and there is still no sweep.
3. **One failed page discarded the pages before it.** ChatGPT and Grok chats lost everything already read to a 500 or a 429. The signed-in tab is still tried first, because it may reach the end. If it does not, the pages that were read are saved and the list is reported as unfinished.

A list whose id field moved is now named as that, instead of "nothing came back to import".

## Ruled out

- Splitting added, filed and skipped across Claude organizations. That split would report a precision the read does not have.
- Treating a Grok workspace, a Gemini list, or a Copilot agent as an account. Those notes do not name an account, and a workspace id is redacted in the trace.
- Calling message endpoints to go looking for chats the list did not return. Those carry message bodies.
- Closing #96 from this change. Reopening a known old chat and a known recent chat is a live check.
- Ending an offset-paged list on a page that added nothing. That is the bug above: it cannot be told apart from a page the provider filtered.
- Asking once more after a short page with no `total`. A short page is that list's end (#136), and the extra request would be paid on every import.
- Skipping the tab when a worker read kept some pages. A partial list is a fallback, not an answer.
- Sweeping against the two reads combined. A union hides the disagreement the sweep is withheld for.
