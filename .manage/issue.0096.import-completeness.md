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
- Two chat reads that disagree, or one that came back empty, still save what they found and do not ask for a retry. A sweep the companion refused because the list was short does.

## Ruled out

- Splitting added, filed and skipped across Claude organizations. That split would report a precision the read does not have.
- Treating a Grok workspace, a Gemini list, or a Copilot agent as an account. Those notes do not name an account, and a workspace id is redacted in the trace.
- Calling message endpoints to go looking for chats the list did not return. Those carry message bodies.
- Closing #96 from this change. Reopening a known old chat and a known recent chat is a live check.
