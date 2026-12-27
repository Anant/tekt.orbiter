---
issue: 327
title: "[N8] Auto-import while a provider tab is open"
state: done
opened: 2026-12-22
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/327
owner: github
arkitype: [03, 04]
prerequisites: [325]
---

# A new chat should be in Find without pressing Import

The GitHub issue is the report and `docs/issues/158-p11-auto-import.md` is the spec. This file is the
reading used while building it.

## What

- **A switch in Orbiter Link's settings**, beside the Import button, off for this release. It shows only
  after the import disclosure has been agreed to, and turning import off turns it off too.
- **A read is the newest page of each main list**, through the tab that is open. Each page is posted as
  it arrives. Orbiter answers with how many rows were new, and a page with none ends that list.
- **Once per provider in 15 minutes.** A page load starts a read that is due, and one alarm covers a tab
  nobody touches. The time is written before the first request, so a worker the browser ends part way
  does not start over at once.
- **A 429 ends that provider's run** and doubles the wait, up to four hours. The line under the switch
  and the copied import report both say so. The other providers are still read.
- **Import wins.** Pressing it ends an automatic read at the request it is on.

## Ruled out

- **Sweeping, ever.** This read stops early on purpose. A list that was not finished cannot say what is gone.
- **Keeping a list of known ids in the extension.** Orbiter already knows, and a second copy would be more
  of the person's history to store and explain.
- **Opening a tab, or falling back to the worker's own requests.** The open tab is the signed-in session.
- **Switching the Claude organization.** A full import does, for a list that refuses. Doing it unasked
  would change the account under the page someone is using. That organization waits for a full import.
- **Reading a private window.** Nobody asked for that one to be remembered.
- **The lists inside each project and bot, shared Grok workspaces, pinned Gemini chats, the ChatGPT custom
  GPT list and Claude Project Coordinators.** Each is a request or more on every read, whether or not
  anything changed. A chat that shows up only there waits for a full import.
- **Raising `DISCLOSURE_VERSION`.** What is read, kept and sent is the same, and the switch says when.
  Turning it on by default later is different: change the disclosure and raise the version then.
- **Replacing the last import report.** An automatic read has its own lines, so a report someone still
  needs is not overwritten every 15 minutes.
- **Doing it without the `alarms` permission.** A worker is ended after about 30 idle seconds, so a timer
  in it cannot wait 15 minutes. The permission shows no prompt and reads nothing.

## Not verified

- No real account was used. The list shapes are the fixtures a full import is tested with.
- The built extension was run in Chromium with ChatGPT and Orbiter both stood in for: off read nothing, on
  saved the first page through the open tab, a real alarm picked up a new chat, and a 429 moved the next
  read out to 30 minutes. Firefox was not run.

## Done when

- A chat started in an open tab is in Find within 15 minutes, on a real account.
- A release has shipped with the switch off. Then decide whether it goes on by default.

## Where it stands (2026-12-26)

Merged to `dev` in #383, switch off by default. Both lines above are still open: it has not been
timed on a real account, and no release has shipped with it.
