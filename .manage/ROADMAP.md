# Orbiter working roadmap

[Overview](../ROADMAP.md) · [Two-track plan](../docs/roadmap/2026-12-two-track-indexer-voice-roadmap.md)

Keep this file active. Stages 2–3 cover Track A (index and explorer). Stage 4 covers Track B
(voice and OS control). They run in parallel. Stages 0–1 support both. Stages 5–6 follow.

## Shipped

- [x] Floating robot widget with the New chat / Find / Projects pill
- [x] Native app for Windows, macOS and Linux, with installers on every tag
- [x] Subscription check before launching Claude Code / Codex (built; not offered in the UI — #5)
- [x] Save straight from Chrome, Edge and Firefox into the running app
- [x] Import existing Claude and ChatGPT web chats **and** projects in one pass
- [x] Chats filed under the projects they belong to, and a re-import that repairs entries already
      saved — `2026.10.23.import-links-and-responsiveness.plan.md`
- [x] Why 21 of 34 Claude projects imported — the rows carry `archived_at`; `.archive/issue.0013`
- [x] The index mirrors the provider: a renamed project is renamed here, and one that is gone or
      archived is removed — #8 and #9, under the `mirror-not-archive` decision. Confirmed on live
      data: 498 titles refreshed, 2 projects removed
- [x] The extension is Orbiter Link, attached to every release as a zip — `.archive/issue.0028`
- [x] The robot stays where it is put. It used to walk up the screen, 64px at a time, after any
      move — `.archive/issue.draft.the-robot-walks-up-the-screen.md`
- [x] An end-to-end harness for Windows OS operations and Orbiter Link, run by `e2e.yml` and kept
      off CI Gate — `.archive/issue.draft.e2e-test-harness.md`

## The sequence through `dev` at 728c855 (2026-12-30)

Merged items stay here while a hand check or another acceptance criterion remains open.

The order follows True North: a person has to be able to install it and trust it before the
explorer matters, the explorer has to be whole before more providers are worth adding, and the OS
operator gets safer before it gets wider. Sync and sharing come last because every earlier stage
is complete without them.

### Stage 0 — Close out what is on `dev`

Nothing here is new work. It is the checking the merged work still owes.

1. **Released** — [alpha.7](https://github.com/Anant/tekt.orbiter/releases/tag/v0.3.0-alpha.7) followed the #407 promotion.
2. #333 app launcher and window switcher — connected on Windows by #387, #388 and #390. Owed: the
   hand check, and the 700 ms end-of-speech-to-action line.
3. #367 shared docked rail — both halves merged (#369, #376). Owed: confirm desktop and side panel
   match, then close.
4. #11 prime the composer — merged across #359 and #381. Owed: the signed-in check on both
   providers, in a tab that was open and one that was not.
5. #275 outer border — #370 removed the transparent halo. What can still draw a line is the
   rail's own edge or the Windows 11 border round an undecorated window. Owed: a look on Windows.
6. #348 housekeeping — #399 archived the closed numbered specs. Keep unfinished checks visible.

Hand checks owed on closed issues, recorded on each: a Linux reboot for #340, a fresh install for
#341, a clean-machine restore for #326, a signed-in Copilot account for #170, and the Windows
checks in `issue.draft.os-intent-router.md`, `issue.draft.drive-opens-and-operates.md` and
`issue.draft.windows-packaged-apps.md`.

### Stage 1 — Install it, pair it, trust it

1. #393 one pasted line to install — done (#397), closed.
2. #394 pairing inside the side panel — done (#400), closed. Owed: a look in Edge and Firefox.
3. #102 decide desktop distribution: stores, signed direct downloads, or both. Short, and #161,
   #162 and #223 follow from it.
4. #161 Microsoft Artifact Signing, then #223 the signed Windows release.
5. #162 Apple Developer ID and notarization. Also what lets macOS screen and accessibility
   permissions survive a new build, which #237 needs.
6. #114 publish Orbiter Link to the Chrome, Edge and Firefox stores, with the two lines of #325
   that need a listing to exist.

Needs the owner: store accounts (#114), Azure identity validation (#161), Apple enrollment and a
D-U-N-S number (#162), and the distribution decision (#102).

### Stage 2 — One explorer, the same everywhere

Extension:

1. #396 a Bots filter in Orbiter Link — merged (#402). Owed: a look in a real browser.
2. #395 full-page search — facets (#404) and resume home (#424) merged. Link itself replaces
   the new tab. Verify navigation and keyboard behavior in all three browsers.
3. #268 Settings and advanced filters merged (#414). Check alongside pairing and Bots in
   Chrome, Edge and Firefox before closing #263. Store work remains under #114.
   Follow-ups cover the footer (#429), provider button contrast (#430) and themes and filters (#431).
4. #368 what is left of the edge handle: the browser sliver and Windows AppBar reservation.

Index:

5. #96 an import that says what it could not read, per provider and account. Three ways it dropped
   listed chats are fixed and tested offline. Owed: the signed-in check of a known old and a known
   recent chat.
6. #31 accounts are on rows, and Find and Projects filter by them (#405). Left: a display name,
   the same filter in Orbiter Link, and an honest `kind`.
7. #34 virtual projects by shared name merged (#418). Verify live imported names across accounts.
8. #35 start a chat from a project row. Ask which member to use for a combined shelf.
9. #63, first half: run Orbiter on Anant's own inventory and write down what it cannot do. It is
   the test of everything above.

### Stage 3 — Every provider, every kind

In the owner's stated order: Grok Bot, then Dots, then Duet.

1. #83 Grok projects and Grok Bot. #20 is the same work and closes into it.
2. #398 Gemini notebooks, filed under Projects or Bots.
3. #168 ChatGPT Dots, including retired links under #428.
4. #169 Claude Duet.
5. #95 conversations started through custom bots and agents. The general case of the four above,
   so it is checked last and closes when they do.
6. #174 parity fixtures and the signed-in checklist. Offline tests merged (#413). Live checks remain.
7. #135 open a chat in the provider's desktop app when it is installed.
8. #76 apply queued renames in the person's own browser.
9. #90 the parity umbrella. Closes when its table is filled in.

Each of 1 to 4 starts with a signed-in look at the provider's own list, so each needs the owner's
account once.

### Stage 4 — Operate the OS, safely first

1. #338 Drive safety — merged (#412). The risk classifier, sensitive targets, exclusions, tray Stop and click
   takeover are built and tested. Owed: a run on a real Windows desktop, listed in the issue file.
   Drive keeps its preview label until that is done.
2. #332 hold-to-talk on macOS and X11 — connected (#406). Owed: holding the key on a Mac and on
   an X11 session.
3. #336 the accessibility-tree reader — macOS AX and Linux AT-SPI merged (#415) behind the Windows trait, and
   connected to Drive (`issue.draft.drive-observe-macos-linux.md`). Owed: Drive on a Mac, where its
   hands have never run, and on a real X11 desktop; a read on a Wayland session. It was to wait for
   the Windows run in item 1, which is still owed.
4. #237 macOS capture. Input came with item 3. After #162, or permissions reset on every build.
5. #335 cloud streaming transcription with the user's own key.
6. #314 the parity umbrella. Left after the above: one low-latency realtime or grounding path.
7. #343 per-use index context preview and approval merged (#417). Verify alongside #11.
8. #344 saved prompts and spoken routines merged (#416). Verify Stop and composer behavior.

### Stage 5 — Portable memory at scale

1. #330 index speed. Matters from tens of thousands of rows, which stage 3 makes more likely.
2. #328 import a provider's official export file.
3. #233 sqlite-vec behind the search interface, off by default.
4. #134 what MCP tools should be able to filter and report. The issue is a pasted chat and needs
   a written ask before anyone builds.

### Stage 6 — Sync, then shared orbits

Per-item storage (#6) and the workspace API (#7) are done, so nothing technical blocks this. One
decision does: #14's fork between a team space and federation, and `shared-vs-overlay`.

1. #60 sync through a shared folder. The first target, and it needs no sign-in.
2. #231 sync to the user's own storage, in a versioned format with tombstones.
3. #14 a chosen server and workspaces other people can join.
4. #58 personal sandbox, joining an orbit, the invite page.
5. #63, second half: the four-to-five person shared demo.
6. #59 a managed bucket for Anant and Konotree accounts.
7. #16 deployment modes, then #15 the read-only mobile client, which cannot exist without a
   reachable server.
8. #349 OAuth, only when a sync target needs it. #163, #164, #167 and #232 are sign-in for its
   own sake and wait behind it.

### Parked

Not sequenced. Each is an idea, a polish pass, or held by decision.

- #5 Claude Code and Codex sessions — no stable session identifier yet.
- #19 Perplexity — the next provider after stage 3.
- #42 bundled browser control and cloud-saved sessions — an idea; it cuts against principle 1.
- #39 addressing an orbit by email — an idea; read it with #14.
- #17 the robot as a genome, #289 mascot variations, #285 light mode and coloured icons.

### Dependencies

```
#393 install ──► #394 pairing ──► #114 stores ◄── #325 (listing lines)
#102 decision ─► #161 ─► #223 signed Windows
               └► #162 ─► #237 macOS capture, #167 Apple sign-in

#396, #395 ──► #268 ──► #263 closes
#31 accounts and kinds ──► #34 virtual projects ──► #35 start in a project

#83 ─► #398 ─► #168 ─► #169 ──► #95 ──► #174 ──► #90 closes

#338 Drive safety ──► #314 closes        #336 macOS, AT-SPI ──► #237

#60 shared folder ──► #231 own storage ──► #59 managed bucket
#14 (decision first) ──► #58 ──► #63 demo
                     └─► #16 ──► #15 mobile
#349 OAuth ──► #163, #164, #167, #232
```

### What this order rules out

- Starting sync or shared workspaces before install, pairing and signing work. A shared orbit
  nobody can install is not a product.
- Adding Perplexity, or anything in Parked, ahead of the four providers already promised.
- Widening Drive to another system without the safety work of #338. It is the same code on all three.
- Building sign-in for its own sake. Local use needs no account (principles 3 and 4), and the
  first sync target needs none either.

## Longer-lived

- [ ] Verify backup and restore on a clean machine (#326)
- [ ] Edit saved chats and re-link moved project folders
- [ ] Signed installers, so there is no first-launch warning

## Intake (split / sync later)

- [ ] `issue.draft.shared-memory-competitor-steals.md` — index-side UX stolen from
      Memocore / HeyBrain / SharedMemory / Memava / GBrain. Not an MCP memory product;
      sync into Find, prime (#11), shared workspaces (#14), and export issues when ready.
- [ ] `issue.draft.orbit-index-mcp.md` — local bot API + MCP over the **index**; same surface
      centrally for multi-user search and access requests (depends on #7 / #14).
- [ ] `issue.draft.saas-spider-sync.md` — MCP↔disk file sync first, then document
      names/metadata via computer-use (tekt.observer-style) or purpose-built shadow-DB
      connectors; local copy and/or team cloud copy.
- Link surface history lives in `issue.draft.extension-surface-sidebar-newtab.md`.
  See stage 2 for the current implementation and remaining checks.

- [ ] `2026.12.12.parity-roadmap.plan.md` — #158: parity across threads, projects, bots, message
      counts and named artifacts; move chat as a scoped exception under #62. Fourteen proposals
      (P-1…P-14) in `docs/issues/158-*.md`. P-3 became #174. Triage the rest before scheduling.

## Raised here, held for a decision

- [ ] `.archive/issue.0036.local-area-scanning.md` — a Craigslist/Nextdoor scan list and crawler, already
      built and running outside this repository. It shares Orbit's premise — the browser is where
      someone's context is — but not its shape: it crawls public listing sites on a schedule and
      stores what it finds, where Orbit reads the user's own chat lists on demand and stores
      titles and links. Folding it in changes what Orbit is, so it is **not scheduled** until
      `scanner-in-orbit-or-beside-it` is answered. The small version that would not change
      anything: the scanner stays its own program and posts findings to the companion service as
      ordinary entries.

## Not planned, deliberately

- Message content in Phase 1. L0 holds titles, names, URLs, notes and tags.
  L1/L2 are deferred to v0.6 as opt-in, not ruled out —
  `.knowledge/orbit.principles.md` principle 2, `.knowledge/content.indexing.md`
  (#62, #206). #211 FTS5 search indexes L0 only.
- An Orbiter account as a requirement for local use. Local-only stays complete —
  `.knowledge/orbit.principles.md` principles 3 and 4, `.knowledge/accounts.sync.md` (#229).
- Requiring an API key for local use. Optional cloud features use the person’s own key.
- Submitting a prompt on the user's behalf. Principle 5.
- Becoming a shared-memory / RAG vault for ChatGPT and Claude (Konotree's lane). See the
  draft above for what was reviewed and ruled out.
