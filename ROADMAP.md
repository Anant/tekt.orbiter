# Tekt Orbiter roadmap

Status: proposed, for review. Nothing here is scheduled work until the owner approves it.
The detailed sequencing and dependency graph stay in [`.manage/ROADMAP.md`](.manage/ROADMAP.md);
this file groups the same work into milestones and says, for every next action, whether it needs a
decision first or is ready to build.

**Tracking.** Work is done in GitHub issues in this repository, grouped on milestones
[v0.2](https://github.com/Anant/tekt.orbiter/milestone/1),
[v0.3](https://github.com/Anant/tekt.orbiter/milestone/2),
[v0.4](https://github.com/Anant/tekt.orbiter/milestone/3),
[v0.5](https://github.com/Anant/tekt.orbiter/milestone/4) and
[v0.6](https://github.com/Anant/tekt.orbiter/milestone/5).
Each issue is mirrored to the owner's Notion system of record, which is where status and next
actions are managed. The Type column uses the repository labels
[`clarify`](https://github.com/Anant/tekt.orbiter/labels/clarify) (needs a decision or a written
spec before anyone builds) and [`execute`](https://github.com/Anant/tekt.orbiter/labels/execute)
(ready to build).

**What Orbiter is.** A desktop companion (the Orbiter robot) and the Orbiter Link browser extension
that start, find and organise a person's AI chats (ChatGPT, Claude, Grok, later more) on their own
subscriptions, keep them in a local index, and, over the milestones below, sync that index to the
person's own bookmarks (Linkwarden, through tekt.leaves), run the browser on their behalf, let
people share an index by joining an "orbit", and finally archive everything.

**Names.** Repository: `tekt.orbiter`. The packaged app is Orbiter and the extension is Orbiter Link:
window and tray titles, installers, `Orbiter.app`, and the Windows install folder. The program and
its process stay `orbit`, as do `md.tekt.orbit`, `orbit.sqlite`, `ORBIT_*`, `orbit-v1`, the Firefox
id `orbit@anant.us`, the `"orbit": true` health marker, and the updater feed. An alpha.3 install
updates in place and keeps its index and its paired browser.

## Shipped (v0.1.x)

Floating robot widget with New chat / Find / Projects; native app for Windows, macOS, Linux;
Orbiter Link extension (save from Chrome/Edge/Firefox, import existing Claude and ChatGPT chats and
projects); index mirrors the provider (renames refreshed, removed projects dropped). Details in
`CHANGELOG.md`.

## [v0.2](https://github.com/Anant/tekt.orbiter/milestone/1) — A dependable chat index

Goal: the index you already have is fast, durable and installable by a non-developer, and the
index file can move to the person's own S3. Linkwarden sync ([#50](https://github.com/Anant/tekt.orbiter/issues/50))
is deferred.

| Item | Issue | Type | Why / what is missing |
| --- | --- | --- | --- |
| Finish responsive window; keep the robot where it is put | #4, #12, #41 | EXECUTE | The robot stays where it is put. Remembering that place is #70 |
| Per-item storage with timestamps and tombstones | #6 | EXECUTE | The row store is in. It is what the window and the companion write |
| Chat deleted or archived at the provider leaves the index | #9 | EXECUTE | Projects sweep on one read. Chats, including Grok, are removed only when two reads name the same ids |
| One workspace API used by the frontend itself | #7 | EXECUTE | After #6. Not the same as the MCP server |
| Search Orbiter and start a chat from the extension popup | #10 | EXECUTE | `GET /search` on the row store. Grok is included |
| Focus the filter on Find / Projects | #32 | EXECUTE | The caret is in the filter when Find or Projects opens |
| Push and pull the index file to S3 | [#73](https://github.com/Anant/tekt.orbiter/issues/73) | EXECUTE | The index file itself, in v0.2 |
| Install instructions: show where to get and how to load the extension | #46 | EXECUTE | Install-page draft already exists in `.manage` |
| Release Chrome and Firefox zips | #40 | EXECUTE | The release carries a zip and an xpi |
| Cannot rename the browser node after connecting | #47 | CLARIFY | Needs repro steps and the expected behaviour |
| Linkwarden sync through tekt.leaves | [#50](https://github.com/Anant/tekt.orbiter/issues/50) | DEFERRED | Not in the current sequence |

## [v0.3](https://github.com/Anant/tekt.orbiter/milestone/2) — Accounts, projects and providers

Goal: one index across accounts and kinds of chat, with chats started in the right project.

| Item | Issue | Type | Notes |
| --- | --- | --- | --- |
| Organise by account and chat type | #31 | EXECUTE | After #6 |
| Combined project list; start a chat on a project; assign across accounts | #34, #35, #33 | EXECUTE | After #31; #33 needs the multi-account model from #31 |
| Install Orbiter through a Claude Code skill | [#51](https://github.com/Anant/tekt.orbiter/issues/51) | CLARIFY | A skill install path beside the download installers |
| Naming convention for synced files and organised chats | [#54](https://github.com/Anant/tekt.orbiter/issues/54) | CLARIFY | Written convention: `<prefix><area/project> - <outcome>` |
| Rename and organise chats into tasks, routines, reference and projects | [#55](https://github.com/Anant/tekt.orbiter/issues/55) | CLARIFY | After [#54](https://github.com/Anant/tekt.orbiter/issues/54); decide manual-confirm vs automatic |
| One-download install | [#75](https://github.com/Anant/tekt.orbiter/issues/75) | EXECUTE | DMG, EXE, MSI, tar.gz, and the curl installer. In the v0.3 prerelease |
| Orbiter Link applies queued renames | [#76](https://github.com/Anant/tekt.orbiter/issues/76) | EXECUTE | The queue contract is documented. The browser does not apply a rename yet |
| Grok history import | [#78](https://github.com/Anant/tekt.orbiter/issues/78) | EXECUTE | grok.com conversation list. x.com/i/grok is not scanned |
| Update mechanism for the app and extension | #45, [#56](https://github.com/Anant/tekt.orbiter/issues/56) | settled | [#56](https://github.com/Anant/tekt.orbiter/issues/56) is settled: the Tauri updater, a signed manifest on GitHub releases, prereleases updating to newer prereleases. Orbiter Link stays a zip the person loads; the app says when a newer one is published |
| Claude Code and Codex sessions | #5 | CLARIFY | Held by decision until signed-in machines are available |
| Send a prompt to a found chat (prime, never submit) | #11 | CLARIFY | Can only be confirmed signed in |
| Perplexity, Grok beyond the website | #19, #20 | CLARIFY | Backlog / potential |

## [v0.4](https://github.com/Anant/tekt.orbiter/milestone/3) — In-browser orchestration and MCP

Goal: work happens in the person's own browser, through Orbiter Link, and assistants talk to the
local index over MCP. Orbiter does not drive a bundled or remote browser.

| Item | Issue | Type | Notes |
| --- | --- | --- | --- |
| In-browser orchestration | #42 | CLARIFY | Reframed: Orbiter Link works in the browser the person already uses. Not a bundled browser, and not a remote one |
| Spec the first phase of #42 | [#57](https://github.com/Anant/tekt.orbiter/issues/57) | EXECUTE | The written first phase of in-browser orchestration |
| MCP server for the index | [#74](https://github.com/Anant/tekt.orbiter/issues/74) | EXECUTE | Stdio and loopback HTTP on 127.0.0.1. Phase-one tools are in the v0.3 prerelease. This is its milestone |

## [v0.5](https://github.com/Anant/tekt.orbiter/milestone/4) — Orbits: shared spaces and sync

Goal: a person's index syncs to storage they own, and people can join an orbit to share parts of it.

| Item | Issue | Type | Notes |
| --- | --- | --- | --- |
| Chosen server and workspaces others can join | #14 | CLARIFY | Settle shared-vs-overlay (whose note wins) and team space vs federation; start with team space |
| Deployment modes (local SQLite / hosted Postgres) | #16 | CLARIFY | After #14 |
| Queue and addressing between nodes (for example per-project addresses) | #39 | CLARIFY | Security model, who may post to a queue |
| Mobile client, read-only | #15 | CLARIFY | After #16 |
| Sync the index to the person's own S3 bucket | [#52](https://github.com/Anant/tekt.orbiter/issues/52) | CLARIFY | Format, one-way vs two-way, per-person isolation, conflicts |
| Ledger of every item and where it was sent | [#53](https://github.com/Anant/tekt.orbiter/issues/53) | CLARIFY | Extends #6 tombstones |
| Personal sandbox, joining an orbit, and an invite page | [#58](https://github.com/Anant/tekt.orbiter/issues/58) | CLARIFY | Join/invite flow and a personal invite page; with #14 |
| A managed bucket as a sync target | [#59](https://github.com/Anant/tekt.orbiter/issues/59) | CLARIFY | Anant/Konotree account option beside one's own S3 |
| Sync through a shared folder (OneDrive, iCloud, Google Drive) | [#60](https://github.com/Anant/tekt.orbiter/issues/60) | CLARIFY | After #6, so two machines can merge |
| Change detection for Google Drive and OneDrive | [#61](https://github.com/Anant/tekt.orbiter/issues/61) | CLARIFY | Low priority; polling or each provider's change feed |
| Dogfood on Anant's inventory, then a 4–5 person shared demo | [#63](https://github.com/Anant/tekt.orbiter/issues/63) | CLARIFY | Needs #14 and a storage target |

## [v0.6](https://github.com/Anant/tekt.orbiter/milestone/5) — Archive

Goal: everything a person has organised can be archived to storage they control.

| Item | Issue | Type | Notes |
| --- | --- | --- | --- |
| Content capture and archive: decision record | [#62](https://github.com/Anant/tekt.orbiter/issues/62) | CLARIFY | Reverses "never message content" in today's principles; needs an explicit decision, consent model and storage target. The browsable map of what has been captured is part of this decision, after the index is shared and synced |

## Parked / outside this repository

- #17 The robot as a declarative genome (P2) — independent; needs the owner's eye on the look.
- #36 Local area scanning (Craigslist/Nextdoor) — scope to be confirmed; may belong in an observer-style
  pipeline, not Orbiter.
- Portal manager with widget specs; exploratory tools that spider a whole organisation — likely other
  repositories (tekt.md, arkitype, the observer line). Decide where before filing here.

## Filed from this proposal

1. [#50](https://github.com/Anant/tekt.orbiter/issues/50) Linkwarden sync through tekt.leaves — deferred
2. [#51](https://github.com/Anant/tekt.orbiter/issues/51) Install Orbiter through a Claude Code skill — [v0.3](https://github.com/Anant/tekt.orbiter/milestone/2)
3. [#52](https://github.com/Anant/tekt.orbiter/issues/52) Sync a person's index to their own S3 bucket — [v0.5](https://github.com/Anant/tekt.orbiter/milestone/4)
4. [#53](https://github.com/Anant/tekt.orbiter/issues/53) Ledger of every item and where it has been sent — [v0.5](https://github.com/Anant/tekt.orbiter/milestone/4)
5. [#54](https://github.com/Anant/tekt.orbiter/issues/54) Naming convention for synced files and organised chats — [v0.3](https://github.com/Anant/tekt.orbiter/milestone/2)
6. [#55](https://github.com/Anant/tekt.orbiter/issues/55) Rename and organise chats into tasks, routines, reference and projects — [v0.3](https://github.com/Anant/tekt.orbiter/milestone/2)
7. [#56](https://github.com/Anant/tekt.orbiter/issues/56) Decision record: update source and signing — settled. The app uses the Tauri updater
8. [#57](https://github.com/Anant/tekt.orbiter/issues/57) Spec the first phase of in-browser orchestration (#42) — EXECUTE, [v0.4](https://github.com/Anant/tekt.orbiter/milestone/3)
9. [#58](https://github.com/Anant/tekt.orbiter/issues/58) Personal sandbox, joining an orbit, and an invite page — [v0.5](https://github.com/Anant/tekt.orbiter/milestone/4)
10. [#59](https://github.com/Anant/tekt.orbiter/issues/59) A managed bucket as a sync target — [v0.5](https://github.com/Anant/tekt.orbiter/milestone/4)
11. [#60](https://github.com/Anant/tekt.orbiter/issues/60) Sync through a shared folder in OneDrive, iCloud or Google Drive — [v0.5](https://github.com/Anant/tekt.orbiter/milestone/4)
12. [#61](https://github.com/Anant/tekt.orbiter/issues/61) Change detection for Google Drive and OneDrive — [v0.5](https://github.com/Anant/tekt.orbiter/milestone/4)
13. [#62](https://github.com/Anant/tekt.orbiter/issues/62) Content capture and archive: decision record — [v0.6](https://github.com/Anant/tekt.orbiter/milestone/5)
14. [#63](https://github.com/Anant/tekt.orbiter/issues/63) Dogfood: Anant's inventory, then a 4–5 person shared demo — [v0.5](https://github.com/Anant/tekt.orbiter/milestone/4)
15. [#73](https://github.com/Anant/tekt.orbiter/issues/73) Push and pull the index file to S3 — [v0.2](https://github.com/Anant/tekt.orbiter/milestone/1)
16. [#74](https://github.com/Anant/tekt.orbiter/issues/74) MCP server for the index — [v0.4](https://github.com/Anant/tekt.orbiter/milestone/3)
17. [#75](https://github.com/Anant/tekt.orbiter/issues/75) One-download install — [v0.3](https://github.com/Anant/tekt.orbiter/milestone/2)
18. [#76](https://github.com/Anant/tekt.orbiter/issues/76) Orbiter Link applies queued renames — [v0.3](https://github.com/Anant/tekt.orbiter/milestone/2)
19. [#78](https://github.com/Anant/tekt.orbiter/issues/78) Grok history import — [v0.3](https://github.com/Anant/tekt.orbiter/milestone/2)
