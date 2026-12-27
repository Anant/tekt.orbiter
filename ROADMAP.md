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

## Shipped (v0.1.x – v0.3.0-alpha.6)

Floating robot widget with New chat / Find / Projects; native app for Windows, macOS, Linux;
Orbiter Link extension (save from Chrome/Edge/Firefox, import existing Claude, ChatGPT, Grok,
Gemini, and consumer Copilot chats/projects/bots); local MCP server (stdio + loopback HTTP with
copyable link); Settings overhaul with live status; move-pill shortcut, Escape step-back, and
Find recency/alphabetical sort; user-visible rename to Orbiter / Orbiter Link (#99, PR #103).
Details in `CHANGELOG.md`.

## Wave & release sequencing (parallel execution plan)

> **Superseded on 2026-12-27.** The current order is in [`.manage/ROADMAP.md`](.manage/ROADMAP.md),
> re-sequenced from the issues open on that date. The waves below are kept for the record and name
> issues that have since closed.

To let **Devin**, **Cursor Cloud Agents**, and **Claude Code web** execute remaining open issues
in parallel without merge conflicts, open work is sequenced into six waves mapped to file-disjoint
tracks below. Detailed implementation specs for the 16 priority issues live in `docs/issues/`.

> **Closeout note:** `#99` (PR #103) and large parts of `#83` (PRs #121, #126) and `#96` (PR #140)
> have already merged to `main` and remain open on GitHub pending owner verification/closeout.

### Wave 1 — Active parallel sprint (v0.3.0-alpha.7): bots, filtering & surface clarity

Runs concurrently across three disjoint tracks:

| Issue | Track | Scope | Spec |
| --- | --- | --- | --- |
| [#144](https://github.com/Anant/tekt.orbiter/issues/144) | Track A | Add **Bots** filter next to Chats and Projects in desktop Find | [`docs/issues/144-bots-filter.md`](docs/issues/144-bots-filter.md) |
| [#142](https://github.com/Anant/tekt.orbiter/issues/142) | Track B | Claude: detect both legacy Projects and Project Coordinators | [`docs/issues/142-claude-projects-and-coordinators.md`](docs/issues/142-claude-projects-and-coordinators.md) |
| [#143](https://github.com/Anant/tekt.orbiter/issues/143) | Track B | ChatGPT: detect ChatGPT bots / GPTs in parallel with Grok Bots (serialize with #142) | [`docs/issues/143-chatgpt-bots-gpts.md`](docs/issues/143-chatgpt-bots-gpts.md) |
| [#97](https://github.com/Anant/tekt.orbiter/issues/97) | Track C | Make Orbiter desktop app and Orbiter Link extension unmistakable | [`docs/issues/97-distinguish-app-and-extension.md`](docs/issues/97-distinguish-app-and-extension.md) |

### Wave 2 — Desktop UX polish & first-run onboarding (v0.3.0-beta)

Runs after Wave 1 merges (Track D can start immediately in parallel with Wave 1):

| Issue | Track | Scope | Spec |
| --- | --- | --- | --- |
| [#113](https://github.com/Anant/tekt.orbiter/issues/113) | Track D | Redesign the 3D desktop robot (`src/Robot.tsx` only) | [`docs/issues/113-redesign-desktop-robot.md`](docs/issues/113-redesign-desktop-robot.md) |
| [#4](https://github.com/Anant/tekt.orbiter/issues/4) | Track H | Close out low-res responsive window, hover pill & tray cadence | [`docs/issues/4-responsive-window.md`](docs/issues/4-responsive-window.md) |
| [#98](https://github.com/Anant/tekt.orbiter/issues/98) | Track H | Verify/tune Windows compact footprint & animation (serialize with #4) | [`docs/issues/98-windows-compact-responsive.md`](docs/issues/98-windows-compact-responsive.md) |
| [#94](https://github.com/Anant/tekt.orbiter/issues/94) | Track G | Simpler install docs, screenshots & clear first-run empty state | [`docs/issues/94-simpler-install.md`](docs/issues/94-simpler-install.md) |
| [#89](https://github.com/Anant/tekt.orbiter/issues/89) | Track G | Guided first-run install/pairing, MCP check/repair & store build prep | [`docs/issues/89-first-run-setup.md`](docs/issues/89-first-run-setup.md) |

### Wave 3 — Deep linking, custom-bot parity & queued renames (v0.3.0)

| Issue | Track | Scope | Spec |
| --- | --- | --- | --- |
| [#135](https://github.com/Anant/tekt.orbiter/issues/135) | Track E | Desktop app deep linking (Claude, ChatGPT/Codex, Grok) with HTTPS fallback | [`docs/issues/135-desktop-deep-linking.md`](docs/issues/135-desktop-deep-linking.md) |
| [#95](https://github.com/Anant/tekt.orbiter/issues/95) | Track B | Cross-provider custom bot/agent conversation cataloging & gap matrix | [`docs/issues/95-custom-bots-and-agents-chats.md`](docs/issues/95-custom-bots-and-agents-chats.md) |
| [#90](https://github.com/Anant/tekt.orbiter/issues/90) | Track B | Cross-provider parity umbrella (Claude, ChatGPT, Grok, Grok Bot) + #83/#96 verification | [`docs/issues/90-cross-provider-parity.md`](docs/issues/90-cross-provider-parity.md) |
| [#76](https://github.com/Anant/tekt.orbiter/issues/76) | Track I | Orbiter Link rename actuator (ChatGPT, Claude) + #54/#55 naming conventions | `.manage/issue.0076.rename-queue.md` |
| [#31](https://github.com/Anant/tekt.orbiter/issues/31), [#34](https://github.com/Anant/tekt.orbiter/issues/34), [#35](https://github.com/Anant/tekt.orbiter/issues/35), [#33](https://github.com/Anant/tekt.orbiter/issues/33) | Track I | Multi-account model, combined project list & start chat on project | `.manage/issue.0031.accounts-and-chat-types.md` |

### Wave 4 — Store listings, signing & auto-updates (v0.3.x GA)

Owner-gated for external store submissions and signing certificates:

| Issue | Track | Scope | Spec |
| --- | --- | --- | --- |
| [#102](https://github.com/Anant/tekt.orbiter/issues/102) | Track F | Decision record: Mac App Store vs. Microsoft Store vs. signed direct downloads (#56) | [`docs/issues/102-desktop-distribution-decision.md`](docs/issues/102-desktop-distribution-decision.md) |
| [#100](https://github.com/Anant/tekt.orbiter/issues/100) | Track F | Prepare & publish Orbiter Link on Chrome Web Store | [`docs/issues/100-chrome-web-store.md`](docs/issues/100-chrome-web-store.md) |
| [#101](https://github.com/Anant/tekt.orbiter/issues/101) | Track F | Prepare & publish Orbiter Link on Microsoft Edge Add-ons (+ #114 Firefox AMO plan) | [`docs/issues/101-edge-addons-store.md`](docs/issues/101-edge-addons-store.md) |
| [#45](https://github.com/Anant/tekt.orbiter/issues/45) | Track F | Verify signed desktop auto-updates & close S3-proxy update scope | [`docs/issues/45-auto-updates.md`](docs/issues/45-auto-updates.md) |
| [#51](https://github.com/Anant/tekt.orbiter/issues/51) | Track F | Install Orbiter via Claude Code skill | — |

### Wave 5 — Workspace API, MCP collections & S3 index sync (v0.4)

| Issue | Track | Scope |
| --- | --- | --- |
| [#7](https://github.com/Anant/tekt.orbiter/issues/7) | Track J | Single HTTP workspace API consumed by desktop frontend (see PR #71) |
| [#134](https://github.com/Anant/tekt.orbiter/issues/134) | Track J | MCP tracking, collection summaries/aggregations & serializable history/memory outputs |
| [#73](https://github.com/Anant/tekt.orbiter/issues/73) | Track J | Push and pull the index file to S3 |
| [#57](https://github.com/Anant/tekt.orbiter/issues/57), [#42](https://github.com/Anant/tekt.orbiter/issues/42) | Track J | Spec & phase-1 in-browser orchestration via Orbiter Link |
| [#11](https://github.com/Anant/tekt.orbiter/issues/11), [#5](https://github.com/Anant/tekt.orbiter/issues/5), [#19](https://github.com/Anant/tekt.orbiter/issues/19), [#20](https://github.com/Anant/tekt.orbiter/issues/20) | Backlog | Prime composer (needs signed-in verification), Claude Code/Codex sessions, Perplexity |

### Wave 6 — Orbits shared spaces, cloud sync & archive (v0.5 – v0.6)

- **v0.5 Shared Spaces & Sync:** `#14`, `#16`, `#15`, `#39`, `#52`, `#53`, `#58`, `#59`, `#60`, `#61`, `#63` (all `clarify` — require `shared-vs-overlay` and server decisions before coding).
- **v0.6 Archive:** `#62` (indexing decided in `.knowledge/content.indexing.md`: L0 in Phase 1; L1/L2 deferred to v0.6 as opt-in. Archive target and capture mechanism still open. #211 FTS5 search uses the L0 boundary).
- **Parked / Deferred:** `#17` (declarative robot genome, after `#113`), `#36` (local area scanning), `#50` (Linkwarden sync).

### Proposed — Wave P "Parity v2": threads, projects, bots, messages, named artifacts (#158)

> **Proposed, not scheduled.** From the #158 competitive review (AI Chat Keeper, ContextWizard, AI Chat
> Backup, MoveChat) and an open-source survey. Plan: [`docs/planning/158-phase1-parity-roadmap.md`](docs/planning/158-phase1-parity-roadmap.md);
> landscape and specs: [`docs/planning/158-phase2-landscape-and-specs.md`](docs/planning/158-phase2-landscape-and-specs.md).
> Messages and artifacts are split into T0 index / T1 counts / T2 content; T2 stays behind #62 (principle 2). Phase 1 indexes L0 only; L1/L2 are deferred to v0.6 — `.knowledge/content.indexing.md` (#206).

| Proposal | Type | Track | Spec |
| --- | --- | --- | --- |
| P-1 Entity model v2 (thread/project/bot/artifact, parent, account) | CLARIFY | I/J | [`158-p01`](docs/issues/158-p01-entity-model-v2.md) |
| P-2 Provider capability manifest + generated parity report | EXECUTE | B | [`158-p02`](docs/issues/158-p02-capability-manifest.md) |
| P-3 Parity conformance fixtures + signed-in verify checklist | EXECUTE | B | [`158-p03`](docs/issues/158-p03-parity-fixtures.md) |
| P-4 Named artifacts index (titles/links only; decision D1) | CLARIFY | B | [`158-p04`](docs/issues/158-p04-named-artifacts.md) |
| P-5 Message activity counts (decision D2) | CLARIFY | B | [`158-p05`](docs/issues/158-p05-message-activity.md) |
| P-6 Perplexity threads + Spaces (refreshes #19) | EXECUTE | B | [`158-p06`](docs/issues/158-p06-perplexity-threads-spaces.md) |
| P-7 Official data-export import, titles only | EXECUTE | K (new) | [`158-p07`](docs/issues/158-p07-official-export-import.md) |
| P-8 Move chat — transient cross-provider handoff (decision D3 under #62) | CLARIFY | L (new) | [`158-p08`](docs/issues/158-p08-move-chat.md) |
| P-9 Continue elsewhere without content (after #11) | EXECUTE | L | [`158-p09`](docs/issues/158-p09-continue-elsewhere.md) |
| P-10 More providers: feasibility + launch | CLARIFY | B | [`158-p10`](docs/issues/158-p10-more-providers.md) |
| P-11 Auto-import while a provider tab is open | EXECUTE | B | [`158-p11`](docs/issues/158-p11-auto-import.md) |
| P-12 Index export and restore | EXECUTE | K | [`158-p12`](docs/issues/158-p12-index-export.md) |
| P-13 Saved prompts and handoff templates | CLARIFY | L | [`158-p13`](docs/issues/158-p13-saved-prompts.md) |
| P-14 Cross-provider collections | CLARIFY | I/J + A | [`158-p14`](docs/issues/158-p14-collections.md) |

Track B items serialize after #142 → #143 → #155. New tracks: **K — Import/Export** (`src-tauri/src/export*.rs`,
`browser-extension/export-import.js`); **L — Composer & Handoff** (`browser-extension/handoff.js`, builds on #11).

## File-disjoint parallel track map

Assign at most **one active coding agent per track** at a time. Tracks with non-overlapping
owned paths can run concurrently across Devin, Cursor Cloud Agents, and Claude Code web with
minimal merge friction.

| Track | Issues | Exclusive Owned Files / Directories | Can Run in Parallel With | Must Serialize With |
| --- | --- | --- | --- | --- |
| **Track A — Desktop Search & Filter UI** | #144 | `src/App.tsx` (Find/Projects scope & results), `src/providers.mjs`, `tests/search.test.mjs`, `tests/providers.test.mjs` | B, C, D, E, F | H (both touch `src/App.tsx`) |
| **Track B — Extension Provider Scanners** | #142, #143, #95, #90, #83, #96 | `browser-extension/providers.js`, `browser-extension/background.js`, `tests/scanners.test.mjs`, `.knowledge/provider.web.endpoints.md` | A, C, D, E, F, G, H | Serialize #142 -> #143 -> #95 inside Track B |
| **Track C — Extension Popup & Setup Clarity** | #97 | `browser-extension/popup.html`, `browser-extension/popup.js`, `browser-extension/popup.css`, `browser-extension/icons/*`, `src/Preferences.tsx` (Connect status), `src/preference-groups.mjs`, `tests/popup-open.test.mjs`, `tests/preferences.test.mjs` | A, B, D, E, F, H | G (shares `src/Preferences.tsx`) |
| **Track D — 3D Robot Mascot** | #113, (#17) | `src/Robot.tsx`, `src/glance.mjs` (visual motion only), `tests/glance.test.mjs` | **All tracks** (fully isolated lazy chunk) | None |
| **Track E — Native Desktop Deep Linking** | #135 | `src-tauri/src/deeplink.rs` (new), `src-tauri/src/main.rs` (`open_url`), `src-tauri/src/providers.rs` | A, B, C, D, F, G | H (only if H edits `main.rs` tray code) |
| **Track F — Release, Stores & Auto-Updates** | #102, #100, #101, #114, #45, #56, #51 | `docs/decisions/*`, `docs/store/*`, `src/updates.mjs`, `tests/updates.test.mjs`, `scripts/*updater*`, `.github/workflows/release.yml` | A, B, C, D, E, H | G (shares `README.md`, `INSTALL.md`, `src-tauri/src/install_page.rs`) |
| **Track G — Onboarding & Install Docs** | #94, #89 | `INSTALL.md`, `README.md`, `src-tauri/src/install_page.rs`, `src-tauri/src/claude_desktop.rs`, `docs/screenshots/*` | B, D, E, H | C (Connect status in `Preferences.tsx`), F (store links in `INSTALL.md`/`install_page.rs`) |
| **Track H — Window Sizing & Placement** | #4, #98 | `src/placement.mjs`, `src/styles.css` (compact rules), `src-tauri/src/screen.rs`, `src-tauri/tauri.conf.json`, `tests/placement.test.mjs` | B, C, D, F, G | A (both touch `src/App.tsx`); serialize #4 & #98 |
| **Track I — Renames & Multi-Account Projects** | #76, #31, #34, #35, #33 | `browser-extension/renames.js`, `src-tauri/src/renames.rs`, `tests/renames.test.mjs` | D, E, F, G | B (if touching `background.js`), J (storage schema) |
| **Track J — Workspace API, MCP & S3 Sync** | #7, #134, #73, #57, #42 | `src-tauri/src/service.rs`, `src-tauri/src/store.rs`, `src-tauri/src/mcp.rs`, `src-tauri/src/index.rs`, `src/storage.ts` | D, F, G | I (storage schema) |

### Shared-file conflict hotspots (agent guardrails)

1. **`src/styles.css`** — effectively minified to a few dense lines; any two parallel PRs touching it will conflict. Keep Wave 1 PRs (#144, #97, #142/#143) out of `src/styles.css` wherever possible; reserve `src/styles.css` edits for Track H (#4/#98).
2. **`src/App.tsx`** — owned by Track A (#144) in Wave 1 and Track H (#4/#98) in Wave 2. Do not run Track A and Track H concurrently.
3. **`browser-extension/providers.js`** — owned exclusively by Track B; run #142 and #143 sequentially or in one coordinated PR rather than two uncoordinated branches.
4. **`browser-extension/manifest.json`** — version bumps and permission changes happen only in Track F release PRs unless a scanner strictly requires a new host permission.
5. **`ROADMAP.md` & `docs/issues/*`** — planning/spec PRs only; coding PRs should not edit `ROADMAP.md` in parallel.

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

Goal: a person's index syncs to storage they own, and people can join an orbit to share parts of it. Accounts and sync stay optional; local-only stays complete — `.knowledge/accounts.sync.md` (#229).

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
| Content capture and archive: decision record | [#62](https://github.com/Anant/tekt.orbiter/issues/62) | CLARIFY | Indexing is decided in `.knowledge/content.indexing.md` (#206): L0 in Phase 1; L1/L2 deferred to v0.6 as opt-in, not ruled out. Archive target, capture mechanism and the browsable map stay open on #62. #211 FTS5 search depends on the L0 boundary. |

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
