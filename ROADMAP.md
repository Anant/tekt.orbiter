# Orbiter roadmap

Orbiter is a local AI workspace explorer and OS operator. You can use it without an Orbiter
account. Your index stays on your machine, and you choose what leaves it.

The [two-track plan](docs/roadmap/2026-12-two-track-indexer-voice-roadmap.md) sets the direction.
The [working roadmap](.manage/ROADMAP.md) tracks dependencies, open issues and hand checks.
This snapshot covers `dev` through [728c855](https://github.com/Anant/tekt.orbiter/commit/728c855).
The latest published release is [alpha.7](https://github.com/Anant/tekt.orbiter/releases/tag/v0.3.0-alpha.7).
Changes on `dev` may still need verification or a release.

## Track A — Index and explore every chat

**On dev.** Desktop and Orbiter Link share a local index. Import chats across providers,
search titles and metadata, filter by account on desktop, and browse same-named projects
together in a virtual shelf. Link has pairing, a Bots filter, Settings and advanced filters.
Its new tab shows recent threads and provider tiles until you type a search.

**Next.** Verify the browser surfaces together (#268, #395, #396) and address stale bot
links and panel usability (#428–#431). Report incomplete imports per account (#96), finish
account and kind filters (#31), and let people choose a source when starting a chat from a
combined project (#35). Extend provider coverage in the [stage 3 order](.manage/ROADMAP.md#stage-3--every-provider-every-kind).
Synthetic fixtures cover scanner regressions. Live parity still needs signed-in checks (#174, #90).

## Track B — Operate the OS by voice or text

**B1 works with an empty index.** The Windows launcher and window switcher use dynamic
discovery. Drive remains a preview. Verify action latency (#333), risk prompts and Stop
(#338) on Windows. Check hold-to-talk (#332) and accessibility readers (#336) on their
target systems before widening desktop control.

**B2 uses the index by choice.** Saved prompts and spoken routines (#344) and per-use
context preview and approval (#343) have landed. Check the signed-in composer path (#11)
before calling it verified. Filling a composer must leave submission to the user.

## Shared priorities

- Installation and pairing are in place. Distribution needs an owner decision (#102),
  signing identities (#161, #162) and store accounts (#114).
- Measure large indexes (#330) and support official export files (#328).
- Per-item storage and the workspace API are in place. Shared-folder sync (#60) comes
  before remote storage (#231). Shared workspaces need a decision on the trust model
  (#14). Sign-in waits for a sync target that needs it (#349).
