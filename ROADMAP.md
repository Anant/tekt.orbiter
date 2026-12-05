# Tekt Orbiter roadmap

Status: proposed, for review. Nothing here is scheduled work until the owner approves it.
The detailed sequencing and dependency graph stay in [`.manage/ROADMAP.md`](.manage/ROADMAP.md);
this file groups the same work into milestones and says, for every next action, whether it needs a
decision first or is ready to build.

**Tracking.** Work is done in GitHub issues in this repository. Each issue is mirrored to the
owner's Notion system of record, which is where status and next actions are managed. Labels used here:
`clarify` = needs a decision or a written spec before anyone builds; `execute` = ready to build.
(Proposed labels, not yet created.)

**What Orbiter is.** A desktop companion (the Orbit robot) and the Orbit Link browser extension
that start, find and organise a person's AI chats (ChatGPT, Claude, Grok, later more) on their own
subscriptions, keep them in a local index, and, over the milestones below, sync that index to the
person's own bookmarks (Linkwarden, through tekt.leaves), run the browser on their behalf, let
people share an index by joining an "orbit", and finally archive everything.

**Names.** Repository: `tekt.orbiter` (renamed from `orbit`). Product, window title, installer files,
extension ("Orbit Link"), bundle identifier (`md.tekt.orbit`) and Firefox add-on id are unchanged for
now, so installed copies keep their data and pairing. See "Rename safety" in the pull request.

## Shipped (v0.1.x)

Floating robot widget with New chat / Find / Projects; native app for Windows, macOS, Linux;
Orbit Link extension (save from Chrome/Edge/Firefox, import existing Claude and ChatGPT chats and
projects); index mirrors the provider (renames refreshed, removed projects dropped). Details in
`CHANGELOG.md`.

## v0.2 — A dependable chat index, plus Linkwarden

Goal: the index you already have is fast, durable and installable by a non-developer, and your
saved chat and project links reach your own Linkwarden through `tekt.leaves`.

| Item | Issue | Type | Why / what is missing |
| --- | --- | --- | --- |
| Finish responsive window; keep the robot where it is put | #4, #12, PR #41 | EXECUTE | Specified, in progress |
| Per-item storage with timestamps and tombstones | #6 | EXECUTE | Unblocks #7, #14 and the sync work; the 2 MB blob is nearly full; migration must be proven on a synthetic workspace first |
| Chat deleted or archived at the provider leaves the index | #9 | EXECUTE | Needs a provider cursor or two agreeing sweeps (see issue) |
| One workspace API used by the frontend itself | #7 | EXECUTE | After #6 |
| Search Orbit and start a chat from the extension popup | #10 | EXECUTE | After #7 |
| Focus the filter on Find / Projects | #32 | EXECUTE | One file, no dependencies |
| Install instructions: show where to get and how to load the extension | #46 | EXECUTE | Install-page draft already exists in `.manage` |
| Release Chrome and Firefox zips | #40 | EXECUTE | Firefox packaging format to confirm |
| Cannot rename the browser node after connecting | #47 | CLARIFY | Needs repro steps and the expected behaviour |
| Linkwarden sync via tekt.leaves (proposed new issue) | new | CLARIFY | Decide: one-way push or two-way; which Linkwarden collection and tags per chat/project; per-user token handling; whether chats are "links" or only projects are |

## v0.3 — Accounts, projects and providers

Goal: one index across accounts and kinds of chat, with chats started in the right project.

| Item | Issue | Type | Notes |
| --- | --- | --- | --- |
| Organise by account and chat type | #31 | EXECUTE | After #6 |
| Combined project list; start a chat on a project; assign across accounts | #34, #35, #33 | EXECUTE | After #31; #33 needs the multi-account model from #31 |
| Rename and organise chats into tasks, routines, reference, projects (proposed new issue) | new | CLARIFY | Naming convention first: `<prefix><area/project> - <outcome>` per the owner's thread-naming rule; decide manual-confirm vs automatic |
| Update mechanism for the app and extension | #45 | CLARIFY | Decide update source (GitHub releases vs the user's S3/proxy), signing, per-browser handling. No updater exists today |
| Claude Code and Codex sessions | #5 | CLARIFY | Held by decision until signed-in machines are available |
| Send a prompt to a found chat (prime, never submit) | #11 | CLARIFY | Can only be confirmed signed in |
| Perplexity, Grok beyond the website | #19, #20 | CLARIFY | Backlog / potential |

## v0.4 — Browser control

Goal: Orbiter can run and control a person's browser to index and rename chats in the background.

| Item | Issue | Type | Notes |
| --- | --- | --- | --- |
| Bundled browser control, session reuse, background index and rename | #42 | CLARIFY | Cannot start until decided: how the signed-in session is held (today's rule is "never stores passwords or cookies"), the browser automation approach, how captchas and 2FA are handed back to the person, and provider terms of service. A local-only first phase is the proposed way to learn without a cloud store |
| Spec the first phase of #42 (proposed new issue) | new | CLARIFY | A written decision record, then EXECUTE issues per phase |

## v0.5 — Orbits: shared spaces and sync

Goal: a person's index syncs to storage they own, and people can join an orbit to share parts of it.

| Item | Issue | Type | Notes |
| --- | --- | --- | --- |
| Chosen server and workspaces others can join | #14 | CLARIFY | Settle shared-vs-overlay (whose note wins) and team space vs federation; start with team space |
| Deployment modes (local SQLite / hosted Postgres) | #16 | CLARIFY | After #14 |
| Queue and addressing between nodes (for example per-project addresses) | #39 | CLARIFY | Security model, who may post to a queue |
| Mobile client, read-only | #15 | CLARIFY | After #16 |
| Sync the index to the person's own S3 bucket (proposed new issue) | new | CLARIFY | Format, one-way vs two-way, per-person isolation, conflicts |
| Ledger of every item and where it was sent (proposed new issue) | new | CLARIFY | Extends #6 tombstones |
| Naming convention for synced files (proposed new issue) | new | CLARIFY | Written convention |
| Local bot API and MCP over the index | draft in `.manage` | CLARIFY | After #7 and #14 |

## v0.6 — Archive

Goal: everything a person has organised can be archived to storage they control.

| Item | Issue | Type | Notes |
| --- | --- | --- | --- |
| Save full conversation content into the index and archive it (proposed new issue) | new | CLARIFY | Reverses "never message content" in today's principles; needs an explicit decision, consent model and storage target |
| Browsable map of what has been captured (proposed new issue) | new | CLARIFY | After the index is shared and synced |

## Parked / outside this repository

- #17 The robot as a declarative genome (P2) — independent; needs the owner's eye on the look.
- #36 Local area scanning (Craigslist/Nextdoor) — scope to be confirmed; may belong in an observer-style
  pipeline, not Orbiter.
- Portal manager with widget specs; exploratory tools that spider a whole organisation — likely other
  repositories (tekt.md, arkitype, the observer line). Decide where before filing here.

## Proposed new issues (not filed yet)

1. Linkwarden sync through tekt.leaves (decision record, then build)
2. Orbiter install path as a Claude Code skill
3. Sync a person's index to their own S3 bucket
4. Ledger of items and destinations
5. Naming convention for synced and organised chats
6. Rename and organise chats into tasks, routines, reference, projects
7. Update mechanism for the app and extension (split from #45 once decided)
8. Spec the first phase of bundled browser control (#42)
9. Personal sandbox and joining an orbit (join/invite flow, personal invite page)
10. Konotree-managed bucket as a sync target
11. Shared-folder sync (OneDrive, iCloud, Google Drive)
12. Content capture and archive (decision record)
13. Change detection for Google Drive and OneDrive (low priority)
14. Dogfood: run Orbiter on Anant's own inventory, and a 4–5 person shared-bucket demo
