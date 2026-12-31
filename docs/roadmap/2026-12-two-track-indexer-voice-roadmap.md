# Two-track roadmap: chat indexer and voice (December 2026)

The approved two-track direction is summarized in the [overview](../../ROADMAP.md).
Use the [working roadmap](../../.manage/ROADMAP.md) for current sequencing. The findings,
proposals and dates below record the original December review at `3cada86`.

| | |
| --- | --- |
| Code reviewed | `dev` at `3cada86`, 22 December 2026 |
| Queue reviewed | 79 open issues and one open pull request, [#318](https://github.com/Anant/tekt.orbiter/pull/318) at `ae4a824` |
| Changed by this review | This file only. No app code, no issue closed, nothing merged |

**How to read the evidence.** *Ran* means it was executed for this review. *Read* means it was traced in the
code. *Inferred* means it follows from the code but was not reproduced. Statements with no label are *read*.
Not tested: any signed-in provider account, a physical microphone, real desktop automation, macOS or Windows
hardware, and the Rust tests locally (CI passed them on Linux and Windows for this commit).

## Summary

1. **The indexer works, but it can delete saved chats.** If someone uses two accounts with the same provider,
   importing one can remove the other's chats, notes and pins. This was reproduced against a copy of the
   deletion function. It is the first thing to fix, ahead of any new user.
2. **Voice search, voice open and dictation are real. Guide and Drive are not reachable.** Both are built and
   tested, but no command in the app calls them, although [#226](https://github.com/Anant/tekt.orbiter/issues/226) and [#227](https://github.com/Anant/tekt.orbiter/issues/227) are closed as completed.
3. **[#318](https://github.com/Anant/tekt.orbiter/pull/318) is good UI work with one routing regression.** "Open my GTM chat" goes to browser Drive instead of
   opening the saved chat. "Open Notepad" goes to the same place.
4. **The fastest route to DeskDive or Freefall quality is not a better model.** It is model-free commands for
   apps and windows, then the accessibility tree, then screenshots.
5. **The longest lead times are not code.** Microsoft and Apple enrolment and the store listings need Rahul,
   and should start now.

---

# 1. Current state, verified on `dev`

## 1.1 What works end to end

| Area | Works today | Evidence |
| --- | --- | --- |
| Desktop app | Launcher robot, search over titles, URLs, notes and tags, pins, row menu, tray, summon shortcut, Settings window, setup wizard, signed updates | `pnpm test`: 503 tests, 502 pass, 0 fail, 1 skipped; `tsc --noEmit` clean (*ran*) |
| Local index | SQLite with FTS5 and BM25 weighting, tombstones, browser provenance, rename queue, JSON export | `src-tauri/src/store.rs`, `src-tauri/src/index.rs` |
| Local service and MCP | Paired loopback bridge on 41479–41483; MCP over stdio and HTTP with list, search, tag and rename tools | `src-tauri/src/service.rs`, `src-tauri/src/mcp.rs` |
| Orbiter Link: import | Claude, ChatGPT and Grok lists, projects and bots. Gemini and Copilot have code but **no confirmed live run** | `browser-extension/providers/`; `.knowledge/provider.web.endpoints.md` |
| Orbiter Link: use | Search, save tab, New chat with browser choice, priming a composer without submitting (behind a setting) | `browser-extension/popup.js`, `browser-extension/open.js` |
| Voice | Hold-to-talk or click, local or cloud transcription, voice find, voice open, dictation into other apps, consent gates, kill switch | `src-tauri/src/voice_host.rs`, `src-tauri/src/voice/intent.rs` |
| Models | Own key for Anthropic, OpenAI, DeepSeek and OpenRouter; local Ollama; signed-in Claude CLI; live model list on request | `src-tauri/src/model_clients.rs`, `src-tauri/src/model_commands.rs` |

## 1.2 Closed as done, but not usable

| Issue | What the code shows | Needed |
| --- | --- | --- |
| [#226](https://github.com/Anant/tekt.orbiter/issues/226) Guide, [#236](https://github.com/Anant/tekt.orbiter/issues/236) pointer overlay | `run_guide_turn` (`src-tauri/src/assist/guide.rs`) is called only by tests | N18 |
| [#227](https://github.com/Anant/tekt.orbiter/issues/227) Drive, [#228](https://github.com/Anant/tekt.orbiter/issues/228) Linux input | `run_inline` (`src-tauri/src/voice_host/drive.rs`) is marked dead code; no Guide or Drive command is registered in `src-tauri/src/main.rs`. [#318](https://github.com/Anant/tekt.orbiter/pull/318) says the same about desktop Drive | N19 |
| [#230](https://github.com/Anant/tekt.orbiter/issues/230) OAuth for Google, Microsoft and GitHub | Closed by a documentation-only pull request, [#252](https://github.com/Anant/tekt.orbiter/pull/252). There is no OAuth or PKCE code | N30, and only when sync needs it |

## 1.3 Gaps, bugs and debt

**Data safety**

| Finding | Where | Severity |
| --- | --- | --- |
| **Importing account A deletes account B's chats.** Rows carry no account, so B's rows look deleted upstream. In the test, 500 A chats plus 100 B chats became 500, including pinned rows and rows with notes (*ran*, against a copy of the function). Tombstones then block re-import until a chat gets newer activity. The two safeguards do not help: up to 34% of rows may go at once, and requiring two matching reads changes nothing when both list the same account. Affects Claude and ChatGPT | `sweep_workspace` in `src-tauri/src/service.rs`; `browser-extension/providers/registry.js` | P0 |
| The workspace API has no token. Any local program, or any page served from `localhost`, can read or replace the whole index | `src-tauri/src/workspace_api.rs` | P1 |
| On Linux, saved API keys use the kernel keyring and do not survive a reboot, while the UI says "Saved in OS keychain" | `src-tauri/Cargo.toml` (`linux-native`) | P1 |

Until the first row is fixed: import only one account per provider, or export a backup first.

**Indexer reliability**

- One rate-limit response stops every later provider. The order is Claude, ChatGPT, Grok, Gemini, Copilot, so
  Copilot loses most often (`browser-extension/background/import.js`). This may contribute to [#151](https://github.com/Anant/tekt.orbiter/issues/151) and [#170](https://github.com/Anant/tekt.orbiter/issues/170) (*inferred*).
- If the import worker dies, the popup keeps Import disabled, because a stored `running: true` has no expiry
  (`browser-extension/popup.js`).
- Typing `{` in the extension's search page produces "Orbiter not running". The pattern builder does not
  escape braces (*ran*; `browser-extension/search.js`).
- Re-import does not refresh recency when the title and project are unchanged, so active chats sink.
- Being offline and being unpaired show the same message, "Pair this browser".
- Nothing imports on its own. The index is only as fresh as the last button press.

**Voice**

- Hold-to-talk works on Windows only. macOS and X11 adapters exist, but `src-tauri/src/main.rs` always asks the
  Windows adapter for the hotkey.
- "Streaming" re-decodes the last 8 seconds every half second (`src-tauri/src/voice/partial.rs`). It is local
  only; cloud engines show nothing until the end.
- There is no app launcher, window switcher or accessibility-tree reader.
- Drive plans once, from text, without seeing the screen. The sensitive-target list and the risk classifier
  have no production implementation. It should not be connected in this state.
- There is no microphone picker. Transcription gives up after 8 seconds even though a recording can last 120.

**Performance**, relevant from tens of thousands of rows: every text search runs an FTS integrity check and a
full scan (`src-tauri/src/index.rs`), and saving chats reloads the whole workspace for every 100 rows
(`src-tauri/src/service.rs`).

**Wrong or stale text**

- README, INSTALL and the app bundle description (`src-tauri/tauri.conf.json`) say Orbiter never asks for an API
  key. The setup wizard asks for two. README does not mention voice.
- `gpt-4.1-mini` is offered in the model picker (`src/settings/voice-preview.ts`) and
  [shuts down on 14 January 2027](https://platform.openai.com/docs/deprecations).
- `gpt-4o`, `llava` and `deepseek-reasoner` are **not** a live problem: they appear only in tests or comments,
  or nowhere. `deepseek-chat` is a vendor ID here, not a model.
- `NOTICE` says fonts are not bundled (the extension bundles them) and that `cpal` is Windows-only (it is not),
  and it omits the sherpa-onnx library.
- 55 of 75 numbered `.manage/` specs belong to closed issues but were never archived. `CLAUDE.md` says
  `./manage`; the script is `.manage/manage`.

**Large files that will cause merge conflicts:** `service.rs` (3,900 lines), `model_clients.rs` (3,642),
`browsers.rs` (1,913), `index.rs` (1,784). Give each one owner per wave rather than refactoring now.

**CI.** The only red job on `dev` is macOS Apple Silicon. GitHub cancelled it because no hosted runner was
available, which then fails the gate. That is a capacity problem, not a code failure.

## 1.4 Platform status

| Capability | Windows | macOS | Linux X11 | Linux Wayland |
| --- | --- | --- | --- | --- |
| Launcher, search, import | Works | Works | Works | Works |
| Summon shortcut | Works | Works | Works | Depends on compositor (*inferred*) |
| Record by clicking | Works | Works | Works | Works |
| Hold-to-talk anywhere | Works | Built, not connected | Built, not connected | Not available |
| Dictate into other apps | Works | Built | Built | Not available |
| Global double-Esc stop | Works | Built | Built | In Orbiter's window only |
| Screen capture | Built, not connected | **No code** | Built, not connected | Not available |
| Guide pointer | Built, not connected | Stub | Stub | Stub |
| Drive | Built, not connected | **No code** | Built, not connected | Not available |
| Signed installer | Wired, not active | Wired, activation unknown | Not applicable | Not applicable |

"Works" and "Built" reflect the code and CI, not a hardware test. macOS Intel is built only for tags and has
not been built since that rule began, so the next tag is its first exposure.

| Orbiter Link | Chrome | Edge | Firefox |
| --- | --- | --- | --- |
| Import, search, New chat | Works | Same package | Works, 128 and later |
| Store listing | Package ready, not submitted | Package ready, not submitted | Not submitted |
| Blocks submission | Privacy policy, disclosure screen | Privacy policy; must state that it needs the desktop app | Privacy policy; [data-collection declaration missing from the manifest](https://extensionworkshop.com/documentation/develop/firefox-builtin-data-consent/) |

Chrome requires a privacy policy and an in-product disclosure
[even when data stays on the device](https://developer.chrome.com/docs/webstore/program-policies/user-data-faq).

## 1.5 What [#318](https://github.com/Anant/tekt.orbiter/pull/318) already covers

**Do not re-spec:** the voice pill and drawer, the spoken "Orbiter" prefix, typed command routing, opening a
provider's home page in Chrome after inline approval, Drive step progress, the consent-window fix, and the
`--help` and `--version` flags.

**It does not cover** desktop Drive, a connected Guide (that tab is static text), or app launching.

Results from running its `routeCommand` directly:

| Said | Routed to | Should be |
| --- | --- | --- |
| "find chat on claude on GTM" | Local search | Correct |
| "open my GTM chat" | Browser Drive | **Open the saved chat.** Regresses [#217](https://github.com/Anant/tekt.orbiter/issues/217) |
| "open project Apollo" | Browser Drive | **Open the saved project** |
| "open Notepad", "switch to Chrome" | Browser Drive | App launcher (N14) |
| "find sales and type systems" | Browser Drive | Local search |
| "search pricing in Claude" | Local search for "pricing in Claude" | Search "pricing", Claude only |

At the last check, Linux, Windows and cargo-deny passed and macOS was still queued.

---

# 2. Queue triage: all 79 issues and [#318](https://github.com/Anant/tekt.orbiter/pull/318)

Effort is relative size: S is one small pull request, M is one substantial one, L is several. "N" numbers are
proposed new issues, listed in [section 5.5](#55-issues-to-file). Every closure is a recommendation for Rahul.

| Issue | Bucket | Status against `dev` | Priority | Effort | Notes |
| --- | --- | --- | --- | --- | --- |
| [#318](https://github.com/Anant/tekt.orbiter/pull/318) (PR) | Track B1 | Open; macOS check queued | P0 | S | Fix saved-item `open` before merge, or as the first follow-up |
| [#5](https://github.com/Anant/tekt.orbiter/issues/5) Claude Code and Codex sessions | Track A | Not started; launcher IDs only | P3 | L | AgentsView (MIT) already does this well. Consider import before building |
| [#11](https://github.com/Anant/tekt.orbiter/issues/11) Prime a found chat | Track A | Mostly shipped behind a setting; Copilot and projects refused | P1 | S | Never submits. The voice half is N23 |
| [#14](https://github.com/Anant/tekt.orbiter/issues/14) Shared server and workspaces | Drop/Backlog | Not started | P3 | L | After user-owned sync works |
| [#15](https://github.com/Anant/tekt.orbiter/issues/15) Mobile read-only client | Drop/Backlog | Not started | P3 | L | Needs [#231](https://github.com/Anant/tekt.orbiter/issues/231) first |
| [#16](https://github.com/Anant/tekt.orbiter/issues/16) Postgres and hosted mode | Drop/Backlog | Not started | P3 | L | Conflicts with local-first focus for now |
| [#17](https://github.com/Anant/tekt.orbiter/issues/17) Robot as declarative genome | Drop/Backlog | Not started | P3 | M | No user need yet |
| [#19](https://github.com/Anant/tekt.orbiter/issues/19) Perplexity | Track A | Launch only | P3 | M | Spec exists: `docs/issues/158-p06-perplexity-threads-spaces.md` |
| [#20](https://github.com/Anant/tekt.orbiter/issues/20) Grok beyond opening | Shipped/Close | Chats, projects and bots are in code | P2 | S | Close after one signed-in Grok import |
| [#31](https://github.com/Anant/tekt.orbiter/issues/31) Organize by account and type | Track A | Type done; **no account field** | P0 | M | Root cause of the deletion bug. Carries N1 |
| [#33](https://github.com/Anant/tekt.orbiter/issues/33) Start chats in the right project | Duplicate/Supersede | Not started | P3 | S | Fold into [#35](https://github.com/Anant/tekt.orbiter/issues/35) |
| [#34](https://github.com/Anant/tekt.orbiter/issues/34) Combined project list | Track A | Projects are searchable; no merged view | P2 | M | Needs accounts from [#31](https://github.com/Anant/tekt.orbiter/issues/31) |
| [#35](https://github.com/Anant/tekt.orbiter/issues/35) Start chat on a project | Track A | Not done; popup says projects have no composer | P1 | M | Open the project page first, prime second |
| [#36](https://github.com/Anant/tekt.orbiter/issues/36) Craigslist and Nextdoor scan | Drop/Backlog | Not started | Drop | L | Outside the product |
| [#39](https://github.com/Anant/tekt.orbiter/issues/39) Distributed node queue | Drop/Backlog | Not started | P3 | L | No near-term use |
| [#42](https://github.com/Anant/tekt.orbiter/issues/42) Bundled browser control | Drop/Backlog | Not started | P3 | L | N8 covers most of the need without a second browser |
| [#45](https://github.com/Anant/tekt.orbiter/issues/45) Automatic updates | Shipped/Close | Signed in-app updater ships | P2 | S | Remaining work is signing: [#161](https://github.com/Anant/tekt.orbiter/issues/161), [#162](https://github.com/Anant/tekt.orbiter/issues/162) |
| [#50](https://github.com/Anant/tekt.orbiter/issues/50) Linkwarden sync | Drop/Backlog | Deferred by its own title | Drop | M | [#231](https://github.com/Anant/tekt.orbiter/issues/231) replaces the need |
| [#51](https://github.com/Anant/tekt.orbiter/issues/51) Install via a Claude Code skill | Drop/Backlog | Not started | Drop | S | Wrong audience for Track A |
| [#52](https://github.com/Anant/tekt.orbiter/issues/52) Sync to own S3 | Duplicate/Supersede | Not started | P3 | M | Second target under [#231](https://github.com/Anant/tekt.orbiter/issues/231) |
| [#53](https://github.com/Anant/tekt.orbiter/issues/53) Ledger of items sent | Duplicate/Supersede | Not started | P3 | M | Part of the [#231](https://github.com/Anant/tekt.orbiter/issues/231) change format |
| [#54](https://github.com/Anant/tekt.orbiter/issues/54) Naming for synced files | Duplicate/Supersede | Not started | P3 | S | Part of the [#231](https://github.com/Anant/tekt.orbiter/issues/231) format spec |
| [#55](https://github.com/Anant/tekt.orbiter/issues/55) Rename and organise chats | Duplicate/Supersede | Tags and rename queue exist | P3 | S | Fold into [#76](https://github.com/Anant/tekt.orbiter/issues/76) |
| [#56](https://github.com/Anant/tekt.orbiter/issues/56) Update source and signing decision | Shipped/Close | Updater and signing design shipped | P2 | S | Distribution choice stays in [#102](https://github.com/Anant/tekt.orbiter/issues/102) |
| [#57](https://github.com/Anant/tekt.orbiter/issues/57) Spec bundled browser control | Duplicate/Supersede | Not started | P3 | M | Fold into [#42](https://github.com/Anant/tekt.orbiter/issues/42) |
| [#58](https://github.com/Anant/tekt.orbiter/issues/58) Sandbox and invites | Drop/Backlog | Not started | P3 | L | Needs accounts and sync |
| [#59](https://github.com/Anant/tekt.orbiter/issues/59) Managed bucket | Drop/Backlog | Not started | P3 | L | After user-owned targets |
| [#60](https://github.com/Anant/tekt.orbiter/issues/60) Sync through a shared folder | Track A | Research only | P2 | L | **First sync target.** No accounts or API keys |
| [#61](https://github.com/Anant/tekt.orbiter/issues/61) Drive and OneDrive change detection | Duplicate/Supersede | Research only | P3 | M | Later adapter under [#231](https://github.com/Anant/tekt.orbiter/issues/231) |
| [#63](https://github.com/Anant/tekt.orbiter/issues/63) Dogfood and shared demo | Track A | Not run | P1 | M | Exit test for A1, with 4–5 people |
| [#73](https://github.com/Anant/tekt.orbiter/issues/73) Push and pull index to S3 | Duplicate/Supersede | Not started | P3 | M | Whole-file last-write-wins contradicts [#231](https://github.com/Anant/tekt.orbiter/issues/231) and the no-blind-overwrite rule |
| [#76](https://github.com/Anant/tekt.orbiter/issues/76) Apply queued renames | Track A | Queue exists; extension counts but never claims | P1 | M | Claims also need an expiry |
| [#83](https://github.com/Anant/tekt.orbiter/issues/83) Grok and Grok Bot coverage | Shipped/Close | In code with tests | P2 | S | Same live check as [#20](https://github.com/Anant/tekt.orbiter/issues/20) |
| [#89](https://github.com/Anant/tekt.orbiter/issues/89) First-run setup remainder | Duplicate/Supersede | Wizard shipped in [#317](https://github.com/Anant/tekt.orbiter/pull/317) | P1 | S | Split between N22 and [#114](https://github.com/Anant/tekt.orbiter/issues/114) |
| [#90](https://github.com/Anant/tekt.orbiter/issues/90) Cross-provider parity | Track A | Umbrella; partly done | P2 | M | Keep as the one parity tracker |
| [#95](https://github.com/Anant/tekt.orbiter/issues/95) Custom bot conversations | Track A | Projects, GPTs, gems and Grok bots handled | P2 | S | Remaining: GPTs used but not created |
| [#96](https://github.com/Anant/tekt.orbiter/issues/96) Import misses conversations | Track A | Reports exist; causes remain | P0 | M | N2, N5 and N8 fix the known causes |
| [#99](https://github.com/Anant/tekt.orbiter/issues/99) Rename to Orbiter | Shipped/Close | Shipped in [#103](https://github.com/Anant/tekt.orbiter/pull/103) | P2 | S | Old names left in NOTICE move to N27 |
| [#100](https://github.com/Anant/tekt.orbiter/issues/100) Chrome Web Store | Duplicate/Supersede | Package ready | P0 | S | Track as a checklist in [#114](https://github.com/Anant/tekt.orbiter/issues/114) |
| [#101](https://github.com/Anant/tekt.orbiter/issues/101) Edge Add-ons | Duplicate/Supersede | Package ready | P1 | S | Track as a checklist in [#114](https://github.com/Anant/tekt.orbiter/issues/114) |
| [#102](https://github.com/Anant/tekt.orbiter/issues/102) Desktop distribution decision | Cross-Track/Platform/Dist | Undecided | P0 | S | Default: signed direct downloads |
| [#114](https://github.com/Anant/tekt.orbiter/issues/114) Store publishing plan | Track A | Not submitted | P0 | M | Needs N6 and Rahul's accounts |
| [#134](https://github.com/Anant/tekt.orbiter/issues/134) MCP review and aggregation | Track A | Six tools; no paging, totals or project, bot and account filters | P1 | M | Also feeds B2 recall |
| [#135](https://github.com/Anant/tekt.orbiter/issues/135) Desktop deep links | Track A | Browser links only | P2 | M | Verify each app's URL scheme first |
| [#151](https://github.com/Anant/tekt.orbiter/issues/151) Bots, Gemini, Copilot not indexed | Duplicate/Supersede | Code added in [#155](https://github.com/Anant/tekt.orbiter/pull/155) and [#188](https://github.com/Anant/tekt.orbiter/pull/188) | P1 | S | Live confirmation moves to [#170](https://github.com/Anant/tekt.orbiter/issues/170) and [#174](https://github.com/Anant/tekt.orbiter/issues/174) |
| [#158](https://github.com/Anant/tekt.orbiter/issues/158) Parity research roadmap | Duplicate/Supersede | Research done; 14 specs, most unfiled | P2 | S | File the useful specs, track in [#90](https://github.com/Anant/tekt.orbiter/issues/90) |
| [#161](https://github.com/Anant/tekt.orbiter/issues/161) Microsoft signing | Cross-Track/Platform/Dist | Workflow ready; no Azure values | P0 | M | **Rahul, now.** Validation can outlast this window |
| [#162](https://github.com/Anant/tekt.orbiter/issues/162) Apple signing | Cross-Track/Platform/Dist | Workflow ready; secrets unknown | P0 | M | **Rahul, now.** Also blocks [#237](https://github.com/Anant/tekt.orbiter/issues/237) |
| [#163](https://github.com/Anant/tekt.orbiter/issues/163) Sign in with Google | Cross-Track/Platform/Dist | Not built, despite [#230](https://github.com/Anant/tekt.orbiter/issues/230) | P3 | M | Only when a sync target needs it |
| [#164](https://github.com/Anant/tekt.orbiter/issues/164) Sign in with Microsoft | Cross-Track/Platform/Dist | Not built, despite [#230](https://github.com/Anant/tekt.orbiter/issues/230) | P3 | M | As above |
| [#165](https://github.com/Anant/tekt.orbiter/issues/165) Sign in with ChatGPT | Drop/Backlog | Deferred by its title | Drop | M | Keep the record, close as not planned |
| [#166](https://github.com/Anant/tekt.orbiter/issues/166) Sign in with Claude | Drop/Backlog | Deferred by its title | Drop | M | As above |
| [#167](https://github.com/Anant/tekt.orbiter/issues/167) Sign in with Apple | Cross-Track/Platform/Dist | Not built | P3 | M | Needs [#162](https://github.com/Anant/tekt.orbiter/issues/162) |
| [#168](https://github.com/Anant/tekt.orbiter/issues/168) ChatGPT Dots | Track A | No code | P2 | M | After Grok Bot is confirmed live |
| [#169](https://github.com/Anant/tekt.orbiter/issues/169) Claude Duet | Track A | No code | P2 | M | After [#168](https://github.com/Anant/tekt.orbiter/issues/168) |
| [#170](https://github.com/Anant/tekt.orbiter/issues/170) Copilot indexing | Track A | Code for three hosts; never confirmed live | P1 | M | Retest after N2. Needs a signed-in trace |
| [#174](https://github.com/Anant/tekt.orbiter/issues/174) Parity fixtures and checklist | Track A | Scanner tests per bug only | P1 | M | Spec: `docs/issues/158-p03-parity-fixtures.md` |
| [#193](https://github.com/Anant/tekt.orbiter/issues/193) "Load failed" toast | Shipped/Close | Fixed in [#201](https://github.com/Anant/tekt.orbiter/pull/201)–[#204](https://github.com/Anant/tekt.orbiter/pull/204) | P2 | S | XFCE check never done; reopen if seen |
| [#194](https://github.com/Anant/tekt.orbiter/issues/194) Settings link hit target | Shipped/Close | Fixed in [#201](https://github.com/Anant/tekt.orbiter/pull/201)–[#204](https://github.com/Anant/tekt.orbiter/pull/204) | P2 | S | As above |
| [#195](https://github.com/Anant/tekt.orbiter/issues/195) No tray icon on XFCE | Shipped/Close | Fixed in [#201](https://github.com/Anant/tekt.orbiter/pull/201)–[#204](https://github.com/Anant/tekt.orbiter/pull/204) | P2 | S | As above |
| [#196](https://github.com/Anant/tekt.orbiter/issues/196) Summon shortcut unclear | Shipped/Close | Fixed in [#201](https://github.com/Anant/tekt.orbiter/pull/201)–[#204](https://github.com/Anant/tekt.orbiter/pull/204) | P2 | S | As above |
| [#197](https://github.com/Anant/tekt.orbiter/issues/197) Robot off-screen | Shipped/Close | Fixed in [#201](https://github.com/Anant/tekt.orbiter/pull/201)–[#204](https://github.com/Anant/tekt.orbiter/pull/204) | P2 | S | As above |
| [#200](https://github.com/Anant/tekt.orbiter/issues/200) Empty-looking dropdowns | Shipped/Close | Fixed, then replaced in [#317](https://github.com/Anant/tekt.orbiter/pull/317) | P2 | S | As above |
| [#213](https://github.com/Anant/tekt.orbiter/issues/213) Issue hygiene | Shipped/Close | This table completes the preparation | P1 | S | Close once the close list is decided |
| [#223](https://github.com/Anant/tekt.orbiter/issues/223) Signed Windows Phase 1A | Cross-Track/Platform/Dist | Features ready; signing not | P1 | S | Blocked on [#161](https://github.com/Anant/tekt.orbiter/issues/161) |
| [#224](https://github.com/Anant/tekt.orbiter/issues/224) Text model clients | Shipped/Close | Shipped in [#246](https://github.com/Anant/tekt.orbiter/pull/246), [#260](https://github.com/Anant/tekt.orbiter/pull/260), [#315](https://github.com/Anant/tekt.orbiter/pull/315) | P1 | S | Linux keyring moves to N21 |
| [#231](https://github.com/Anant/tekt.orbiter/issues/231) Sync to user's storage | Track A | Decision record only | P2 | L | The one sync epic |
| [#232](https://github.com/Anant/tekt.orbiter/issues/232) Apple, LinkedIn, Meta sign-in | Cross-Track/Platform/Dist | Not built | P3 | L | Drop LinkedIn and Meta; Apple is [#167](https://github.com/Anant/tekt.orbiter/issues/167) |
| [#233](https://github.com/Anant/tekt.orbiter/issues/233) `sqlite-vec` search | Track A | Not started | P3 | M | Little value on titles alone; pair with N10 |
| [#237](https://github.com/Anant/tekt.orbiter/issues/237) macOS capture and input | Track B1 | Input partly built; no capture | P2 | L | Needs [#162](https://github.com/Anant/tekt.orbiter/issues/162) so permissions persist |
| [#243](https://github.com/Anant/tekt.orbiter/issues/243) Rename Freefall references | Track B1 | About 180 lines in 36 files | P3 | M | After B1 connects these modules. Keep MIT attribution |
| [#263](https://github.com/Anant/tekt.orbiter/issues/263) Extension redesign tracker | Track A | Several parts shipped | P1 | S | Closes with [#266](https://github.com/Anant/tekt.orbiter/issues/266) and [#268](https://github.com/Anant/tekt.orbiter/issues/268) |
| [#266](https://github.com/Anant/tekt.orbiter/issues/266) Offline state | Track A | Partial; offline looks like unpaired | P1 | S | Include the search page |
| [#268](https://github.com/Anant/tekt.orbiter/issues/268) Settings gear and filters | Track A | Gear has provider buttons only | P1 | M | Filters already exist in the bridge |
| [#275](https://github.com/Anant/tekt.orbiter/issues/275) Outer window border | Cross-Track/Platform/Dist | Not reproduced | P3 | S | Needs a screenshot |
| [#285](https://github.com/Anant/tekt.orbiter/issues/285) Light mode and icons | Cross-Track/Platform/Dist | Partial | P2 | M | After [#318](https://github.com/Anant/tekt.orbiter/pull/318) settles the styles |
| [#289](https://github.com/Anant/tekt.orbiter/issues/289) 3D mascot | Drop/Backlog | Not started | P3 | M | Optional |
| [#296](https://github.com/Anant/tekt.orbiter/issues/296) Actions to Node 24 | Cross-Track/Platform/Dist | Not started | P1 | S | Workflow files only |
| [#313](https://github.com/Anant/tekt.orbiter/issues/313) Settings, wizard, providers | Shipped/Close | Parts 1 and 2 merged; part 3 is [#318](https://github.com/Anant/tekt.orbiter/pull/318) | P0 | S | Close when [#318](https://github.com/Anant/tekt.orbiter/pull/318) merges |
| [#314](https://github.com/Anant/tekt.orbiter/issues/314) OS speed and parity | Track B1 | First milestone partly shipped in [#316](https://github.com/Anant/tekt.orbiter/pull/316) | P0 | L | Keep as B1 epic; split into N14–N19 |

---

# 3. Track A: consumer chat indexer and portable memory

## 3.1 Who it is for

Someone who uses two or three AI chat sites, cannot find last month's conversation, and will never open a
terminal. The test for each milestone is whether that person can finish it without help.

- Install from a store page and a signed installer, with no security warning.
- No API key, account or model needed for anything in Track A.
- Plain status text: "Orbiter isn't open", "Sign in to Claude, then try again", "Copilot stopped early: 40 of
  about 200 chats saved". Never one message for two causes.
- Nothing is lost by importing twice, switching accounts or going offline.

## 3.2 Product and privacy model

| Topic | Position |
| --- | --- |
| Default index | Titles, names, links, notes and tags. This follows the [#206](https://github.com/Anant/tekt.orbiter/issues/206) decision and `.knowledge/content.indexing.md` |
| Message text | Off by default. Later opt-in per provider, kept in its own table, removable separately. [#62](https://github.com/Anant/tekt.orbiter/issues/62) is closed, so N10 must carry this |
| Encryption | Today the database is plain SQLite and the pairing token is stored in it. Rely on disk encryption for titles and say so. **Require** encryption before message text or non-folder sync |
| Portability | JSON export exists. Add Markdown, CSV and a documented SQLite schema, plus restore (N7). A person must be able to leave with everything |
| Sync | The user's own storage: synced folder first, then S3 or WebDAV, then Drive or OneDrive. Anant holds nothing |
| Search | FTS5 stays the default. `sqlite-vec` (MIT/Apache, still pre-1.0) goes behind the search interface, off by default, once there is text worth embedding |
| Identity | Every row records provider, **account**, browser and kind. Showing an account label is optional; storing an opaque account ID is not |
| Other tools | MCP reads the same index with the same limits. Turning on message text does not turn it on for MCP |
| Writing to providers | Prime a composer, never submit. Renames run in the person's own tab after they approve them |

**Ruled out:** Anant-hosted storage as the default, silent content capture, a cloud model in the import path,
and deleting local rows because one account did not list them.

## 3.3 Provider coverage target

| Provider | Chats | Projects | Bots | Next step |
| --- | --- | --- | --- | --- |
| Claude | Yes | Yes | Coordinators, without their threads | Account ID; Duet ([#169](https://github.com/Anant/tekt.orbiter/issues/169)) |
| ChatGPT | Yes, not archived or shared | Yes | GPTs the user created | Account ID; used GPTs ([#95](https://github.com/Anant/tekt.orbiter/issues/95)); Dots ([#168](https://github.com/Anant/tekt.orbiter/issues/168)) |
| Grok | Yes | Yes | Yes | Confirm live, close [#20](https://github.com/Anant/tekt.orbiter/issues/20) and [#83](https://github.com/Anant/tekt.orbiter/issues/83) |
| Gemini | Code only | Not applicable | Gems, code only | Confirm live ([#174](https://github.com/Anant/tekt.orbiter/issues/174)) |
| Copilot | Code only | No | Code only | Confirm live ([#170](https://github.com/Anant/tekt.orbiter/issues/170)) |
| Perplexity | No | No | No | Later ([#19](https://github.com/Anant/tekt.orbiter/issues/19)) |

## 3.4 Open-source landscape

Orbiter is under BSL 1.1 and becomes Apache-2.0 on 30 October 2030. That is **source-available, not open
source**, and marketing should say so. MIT and Apache code can be reused with attribution. AGPL and GPL code
cannot be copied at all.

| Project | Licence | State, 22 December 2026 | Use to us |
| --- | --- | --- | --- |
| [AgentsView](https://github.com/kenn-io/agentsview) | MIT | Active, v0.52.0. Local coding sessions plus Claude, ChatGPT, Gemini and Grok web chats; FTS5 and optional semantic search | Strongest peer. Reference for [#5](https://github.com/Anant/tekt.orbiter/issues/5) |
| [Kept](https://github.com/egroup-labs/kept) | MIT | Quiet since June 2026. Tauri, stores message text | Similar architecture |
| [hstry](https://github.com/byteowlz/hstry) | MIT | v0.5.27, developer-focused | Import parsers |
| [Personal AI Memory](https://github.com/marswangyang/personal-ai-memory) | Apache-2.0 | v0.0.8 is final; support ended | A user group needing a new home |
| [OpenMem](https://github.com/arunrajiah/openmem) | MIT | Small; encrypted SQLite | Encryption approach. Unrelated to other "OpenMemory" projects |

**Avoid copying from:** ACE (AGPL), HanaokaYuzu's Gemini-API (AGPL), chathub (GPL), Joplin and SiYuan (AGPL).
CI checks Rust licences only, so add a JavaScript licence check.

**What Orbiter has that the peers above do not combine:** titles-only by default (all five index message
text), voice search, an always-available launcher, a record of which browser holds each chat, and projects,
gems and bots as first-class items. AgentsView is moving quickly on web chats, so the lead to defend is
**privacy and ease for non-technical people**, not the number of indexed sources.

## 3.5 Milestones

### A0. Foundation, reliability and hygiene

**Issues:** [#31](https://github.com/Anant/tekt.orbiter/issues/31) (account part), [#96](https://github.com/Anant/tekt.orbiter/issues/96), [#170](https://github.com/Anant/tekt.orbiter/issues/170) (retest), [#174](https://github.com/Anant/tekt.orbiter/issues/174), [#296](https://github.com/Anant/tekt.orbiter/issues/296). **New:** N1–N5, N26–N29.

- [ ] Importing account A never removes, tombstones or changes an account B row. A test covers two accounts, notes and pins.
- [ ] Existing rows with no account are never swept until an import has claimed them.
- [ ] A rate limit at one provider leaves the others running, and the report names the one that stopped.
- [ ] An interrupted import can be restarted from the popup.
- [ ] Searching for any single punctuation mark returns results or "no matches", never a connection error.
- [ ] A request to the workspace API without a token is refused.
- [ ] README, INSTALL and the bundle text match what the app asks for.

**Risk:** provider account IDs come from undocumented endpoints. If an ID is missing, import the rows but skip
deletion, and say so in the report.

### A1. Non-technical first run and store polish

**Issues:** [#114](https://github.com/Anant/tekt.orbiter/issues/114) (with [#100](https://github.com/Anant/tekt.orbiter/issues/100) and [#101](https://github.com/Anant/tekt.orbiter/issues/101)), [#102](https://github.com/Anant/tekt.orbiter/issues/102), [#161](https://github.com/Anant/tekt.orbiter/issues/161), [#162](https://github.com/Anant/tekt.orbiter/issues/162), [#223](https://github.com/Anant/tekt.orbiter/issues/223), [#263](https://github.com/Anant/tekt.orbiter/issues/263), [#266](https://github.com/Anant/tekt.orbiter/issues/266), [#268](https://github.com/Anant/tekt.orbiter/issues/268), [#63](https://github.com/Anant/tekt.orbiter/issues/63). **New:** N6, N22.

- [ ] Five non-technical people install, pair, import and find a chat unaided; at least four succeed on the first try.
- [ ] The installer and the extension show no unknown-publisher warning.
- [ ] Offline, unpaired and signed-out each have their own message and one button.
- [ ] The disclosure appears before the first import and matches the privacy policy.
- [ ] Setup finishes with no key, no microphone and no account.

**Risk:** store review and identity validation run on other people's schedules. Microsoft's organization
validation can take up to 30 business days.

### A2. Full provider and non-chat parity

**Issues:** [#90](https://github.com/Anant/tekt.orbiter/issues/90), [#95](https://github.com/Anant/tekt.orbiter/issues/95), [#168](https://github.com/Anant/tekt.orbiter/issues/168), [#169](https://github.com/Anant/tekt.orbiter/issues/169), [#170](https://github.com/Anant/tekt.orbiter/issues/170), [#174](https://github.com/Anant/tekt.orbiter/issues/174), [#35](https://github.com/Anant/tekt.orbiter/issues/35), [#76](https://github.com/Anant/tekt.orbiter/issues/76), [#11](https://github.com/Anant/tekt.orbiter/issues/11), [#34](https://github.com/Anant/tekt.orbiter/issues/34), [#135](https://github.com/Anant/tekt.orbiter/issues/135), [#19](https://github.com/Anant/tekt.orbiter/issues/19). **New:** N8.

- [ ] Each provider and kind is marked confirmed, partial or unsupported, with a date, generated from code.
- [ ] A chat started in a provider appears in search without pressing Import, while a tab for it is open.
- [ ] "New chat in this project" opens the right project in the right browser and account.
- [ ] Approved renames apply in the user's tab, stop on the first rate limit, and can be retried safely.

**Risk:** endpoints change without notice. Shape-only fixtures ([#174](https://github.com/Anant/tekt.orbiter/issues/174)) come before new providers.

### A3. Portable memory, then opt-in text and hybrid search

**Issues:** [#134](https://github.com/Anant/tekt.orbiter/issues/134), [#233](https://github.com/Anant/tekt.orbiter/issues/233). **New:** N7, N9, N10, N11.

- [ ] Export then restore reproduces every row, note, tag, pin and account on a clean machine.
- [ ] A provider's official export file can be imported, reading titles and dates only.
- [ ] MCP list and search return totals, a cursor, and filters for project, bot and account.
- [ ] With text indexing off, no message text reaches disk, logs or MCP. A test proves it.
- [ ] Turning a provider's text off deletes that provider's text.
- [ ] Search over 50,000 rows stays under 50 ms at the 95th percentile on a mid-range laptop.

**Risk:** message text changes the privacy promise. Ship N10 only after encryption, deletion and export work.

### A4. Sync, multiple devices and sharing

**Issues:** [#231](https://github.com/Anant/tekt.orbiter/issues/231) (absorbing [#52](https://github.com/Anant/tekt.orbiter/issues/52), [#53](https://github.com/Anant/tekt.orbiter/issues/53), [#54](https://github.com/Anant/tekt.orbiter/issues/54), [#61](https://github.com/Anant/tekt.orbiter/issues/61), [#73](https://github.com/Anant/tekt.orbiter/issues/73)), [#60](https://github.com/Anant/tekt.orbiter/issues/60), then [#163](https://github.com/Anant/tekt.orbiter/issues/163), [#164](https://github.com/Anant/tekt.orbiter/issues/164), [#167](https://github.com/Anant/tekt.orbiter/issues/167), [#59](https://github.com/Anant/tekt.orbiter/issues/59), [#58](https://github.com/Anant/tekt.orbiter/issues/58), [#14](https://github.com/Anant/tekt.orbiter/issues/14), [#15](https://github.com/Anant/tekt.orbiter/issues/15).

- [ ] Two devices edit offline, reconnect and converge with no lost note, tag or deletion.
- [ ] Each device writes only its own immutable change files, and the format carries a version.
- [ ] The first target needs no Orbiter account and no API key.

**Risk:** synced folders deliver files late and create conflict copies. Per-device append-only files avoid
both, which is why [#73](https://github.com/Anant/tekt.orbiter/issues/73)'s whole-file design is superseded.

---

# 4. Track B: voice as good as DeskDive and Freefall

## 4.1 The bar

| | [DeskDive](https://github.com/lymvista/DeskDive) | [Freefall](https://github.com/walidboulanouar/freefall) | Orbiter on `dev` |
| --- | --- | --- | --- |
| Licence | MIT or Apache-2.0 | MIT | BSL 1.1, with vendored Freefall crates |
| Common commands | Not established | **Instant, no model** ("open Safari") | Instant for the index only |
| Seeing the screen | Fast capture, 5.7 ms median | Accessibility tree first | Neither connected |
| Live transcript | Live audio model | Not established | Re-decoded previews, local only |
| Stop | About 11 ms | Visible and instant | Double-Esc; global on Windows |
| Confirmation | Local only | Drive, Guide, dry-run and background modes | Inline, built |

Peer numbers are the projects' own and were not reproduced. The existing reuse rule stands: Freefall code from
the pinned MIT commit with attribution; DeskDive for ideas only.

## 4.2 Stage B1: useful with zero chats indexed

**Issues:** [#314](https://github.com/Anant/tekt.orbiter/issues/314), [#318](https://github.com/Anant/tekt.orbiter/pull/318), [#313](https://github.com/Anant/tekt.orbiter/issues/313), [#237](https://github.com/Anant/tekt.orbiter/issues/237), [#243](https://github.com/Anant/tekt.orbiter/issues/243), [#161](https://github.com/Anant/tekt.orbiter/issues/161), [#162](https://github.com/Anant/tekt.orbiter/issues/162), [#223](https://github.com/Anant/tekt.orbiter/issues/223). **New:** N12–N22.

Order matters. Each step is useful alone, and each makes the next one safer.

**B1.1 Commands that need no model**

- One grammar in Rust. Today there are three, in `voice/intent.rs`, `voice/route.rs` and [#318](https://github.com/Anant/tekt.orbiter/pull/318)'s
  `src/voice-routing.mjs`, and they disagree (N12).
- `open <app>`, `switch to <app or window>`, `open <site> in <browser>` (N14).
- Resolution order for `open X`: exact saved item, running window, installed app, known site, then ask. A tie
  shows a short list and never guesses.
- [ ] With no index, no key and no network, "open Notepad" and "switch to Chrome" work.
- [ ] From end of speech to action is under 700 ms at the 95th percentile with local transcription.

**B1.2 Listening that feels live**

- Connect the macOS and X11 hold-to-talk adapters (N13).
- Real streaming local recognition with voice-activity endpointing, a microphone picker, and a transcription
  timeout that scales with recording length (N15, N22).
- Optional cloud streaming with `gpt-live-transcribe`, then Gemini's live transcription, using the user's key (N16).
- [ ] First words appear within 500 ms of speaking.
- [ ] If the cloud fails, Orbiter says so. It never switches provider silently.

**B1.3 Knowing what is on screen**

- A bounded accessibility-tree reader: Windows UI Automation first, then macOS AX, then AT-SPI (N17).
- Password fields and excluded apps are dropped at the source, before any model or log.
- Screenshots only when the tree is empty or the question is visual, and only of the target window.
- [ ] The tree for a typical window arrives in under 50 ms, the [#314](https://github.com/Anant/tekt.orbiter/issues/314) target, or reports a timeout.

**B1.4 Guide, then Drive**

- **Guide first (N18).** It points and explains but cannot act, so mistakes are cheap.
- **Drive second (N19).** Replace the one-shot plan with observe, act one step, observe again.

| Gate | Rule |
| --- | --- |
| Freefall gate and lines | Every action passes the review gate at planning and again just before it runs |
| Automatic steps | Only move and scroll, with a visible countdown |
| Everything else | Inline confirmation on this computer. Never by voice alone, a remote message or page content |
| Send, delete, pay, install, sign in | Always a hard pause. If the classifier is unsure, treat it as risky |
| Stop | Double-Esc, a visible Stop button and the tray. Stop always wins |
| Partial work | Report which steps ran. Do not claim an undo that does not exist |

- [ ] Drive stays unavailable until the risk classifier, sensitive-target list and app exclusions have production implementations and tests.
- [ ] Text found on screen can never add, approve or change a step.

**B1.5 Model routing**

| Need | Default | Options |
| --- | --- | --- |
| Commands | **No model** | Nothing |
| Transcription | Local, offered in setup | OpenAI, OpenRouter, later Gemini |
| Unclear requests | Off | Own key, local Ollama, signed-in CLI |
| Guide | User chooses | A vision model by own key or OpenRouter, or local `qwen3-vl:4b` |
| Drive | User chooses | A vision model by own key. No CLI |

- Rules: subscription and local options first, no model call by default, no silent fallback, and the recipient
  named before anything is sent.
- Signed-in CLI: official CLI in its own process, text only. Claude works today. Codex is refused in code even
  though the PRD names it; allow it only after checking its terms and flags.
- Curated IDs checked on 22 December 2026: `claude-opus-5-6`, `claude-sonnet-5-6`, `claude-haiku-5-5`,
  `gpt-6.2-sol`, `gpt-6-luna`, `deepseek-flash`, `deepseek-v4-pro`. Remove `gpt-4.1-mini` (N20). OpenRouter's
  curated IDs were **not** verified.
- The live `model_list` stays the source of truth. Cache the last good list, add Ollama's installed models, and
  take vision support from metadata where offered instead of guessing from the name.

**B1.6 Consent and platform parity.** Ask for the microphone at first use, not at install. Report each
capability per system instead of hiding gaps. Windows leads; X11 follows; macOS capture waits for signing
([#162](https://github.com/Anant/tekt.orbiter/issues/162)), since unsigned builds lose their permissions. Wayland gets click-to-talk and in-app commands, and says so.

**Ruled out in B1:** always listening, a wake word, remote approval, Drive as the default mode, and sending
screenshots when the tree is enough.

## 4.3 The seam between B1 and B2

A good start exists: the `SearchIndex` trait in `src-tauri/src/voice/intent.rs`. But the dispatcher builds the
SQLite version itself, so voice cannot run without the index. The target contract, as a sketch:

```rust
// voice/command.rs. Owned by B1. Must not import crate::index or crate::store.
pub enum Command {
    OpenApp { name: String },
    SwitchTo { target: String },
    OpenSite { site: String, browser: Option<String> },
    Memory(MemoryCommand),
    Unresolved { heard: String },
}

pub enum MemoryCommand {
    Find { query: String, provider: Option<String>, kind: Option<String> },
    Open { target: String, browser: Option<String> },
    Prime { target: String, prompt: String },
}

pub fn parse(transcript: &str) -> Command; // pure: no index, disk, network or model

// Implemented by Track A over index.rs. B1 receives None when there is no index.
pub trait MemoryIndex: Send + Sync {
    fn search(&self, query: &SearchQuery) -> Result<Vec<Hit>, String>;
    fn lookup_url(&self, url: &str) -> Result<Vec<Hit>, String>;
}

pub struct Host {
    pub apps: Arc<dyn AppLauncher>,             // os/
    pub windows: Arc<dyn WindowSwitcher>,       // os/
    pub memory: Option<Arc<dyn MemoryIndex>>,   // None: B1 still works
}
```

- `parse` never needs the index. Only execution does.
- "Open X" is ambiguous by nature, so execution resolves it in the B1.1 order and skips memory when it is `None`.
- With no index, a memory command answers "No saved chats yet. Import some?" It never falls through to Drive.
- `Hit` carries titles and links only. Message text would need a separate trait, so nobody can add it by accident.
- [ ] A test build with `memory: None` passes the whole B1 command suite.

## 4.4 Stage B2: voice with Track A's index

**Issues:** [#11](https://github.com/Anant/tekt.orbiter/issues/11), [#134](https://github.com/Anant/tekt.orbiter/issues/134), and closed [#217](https://github.com/Anant/tekt.orbiter/issues/217) as the base. **New:** N23, N24, N25.

| Capability | How it works | Needs |
| --- | --- | --- |
| Instant voice search | Search chats, projects, bots and gems with no model. Extends [#217](https://github.com/Anant/tekt.orbiter/issues/217) | N12 |
| "Open my GTM chat in Firefox" | Resolve, then use the recorded browser unless one is named | N12, N23 |
| "Ask my Apollo project to summarise risks" | Open it, fill the composer, **stop**. The person sends | [#11](https://github.com/Anant/tekt.orbiter/issues/11), [#35](https://github.com/Anant/tekt.orbiter/issues/35), N23 |
| Context from other providers | Show the exact items and the recipient; the person approves each use | N24 |
| "What did I decide about pricing?" | Today: a list of matching titles. A real answer needs message text | [#134](https://github.com/Anant/tekt.orbiter/issues/134), N10 |
| Spoken routines | Saved prompts and steps in a readable file, run through the same gates | N25 |

- [ ] "Open" on two similar titles shows both and opens neither.
- [ ] No voice path can submit a message. A test asserts it for every provider.
- [ ] The context preview lists every title, link and note that would leave the computer, and the recipient.
- [ ] Recall answers cite their source chats, and say so when only titles were searched.

**Risk:** a title is untrusted text. It may be shown and matched, but never treated as an instruction.

---

# 5. Execution plan, 22 December to 3 January

## 5.1 Rules for every lane

- One owner per hot file per wave. Branch from `dev`, and give each change a `.manage/` file first.
- **Until [#318](https://github.com/Anant/tekt.orbiter/pull/318) merges, do not touch:** `src/App.tsx`, `src/VoiceChrome.tsx`, `src/VoiceDrawer.tsx`,
  `src/DriveLog.tsx`, `src/live-events.ts`, `src/placement.mjs`, `src/voice-routing.mjs`, `src/voice-ui.css`,
  `src/voice-ui.mjs`, `src-tauri/src/main.rs`, `src-tauri/src/voice_host.rs` and its folder,
  `src-tauri/src/assist/drive.rs` and its folder, `src-tauri/tests/cli_flags.rs`, and the voice tests.
- **macOS Intel stays out of pull-request CI and dev prereleases.** Only tags build it. Cut the next alpha early
  in Wave 3 so an Intel failure has time to be fixed.
- Limit concurrent pull requests. Each one needs a macOS runner, and capacity is already the bottleneck.

## 5.2 Waves

**Wave 1, 22–26 December. Safe alongside [#318](https://github.com/Anant/tekt.orbiter/pull/318).**

| Lane | Work, in order | Owns |
| --- | --- | --- |
| 1. Data safety | N1a: stop deleting while rows have no account, which pauses all import deletions. Then N1b: account field from extension to store | `service.rs`, `store.rs`, `browser-extension/providers/` |
| 2. Extension | N2, N3, [#266](https://github.com/Anant/tekt.orbiter/issues/266), then N6 | `browser-extension/background/`, `popup.js`, `search.js`, manifest |
| 3. OS modules | N14 launcher and switcher, then N17 Windows tree. New files, not connected | New files in `src-tauri/src/os/` |
| 4. Speech | N15 streaming recognizer and endpointing. Not connected | `src-tauri/src/stt/`, `voice/partial.rs` |
| 5. Housekeeping | N20, N26, [#296](https://github.com/Anant/tekt.orbiter/issues/296), N28, N27, N29 | Model list, docs, workflows, `NOTICE`, `.manage/` |
| Rahul | Decisions below, [#318](https://github.com/Anant/tekt.orbiter/pull/318), Azure and Apple enrolment, store accounts, one signed-in import per provider | |

Dependencies: N1b changes the import payload, so it follows N2 in `background/import.js`. N1a does not wait.

**Wave 2, 27–30 December. After [#318](https://github.com/Anant/tekt.orbiter/pull/318) merges.**

| Lane | Work, in order | Needs |
| --- | --- | --- |
| 1. Seam | N12: one grammar, the seam, saved-item `open` | [#318](https://github.com/Anant/tekt.orbiter/pull/318) |
| 2. Hotkeys and connection | N13, then connect N14 | [#318](https://github.com/Anant/tekt.orbiter/pull/318); N12 for N14 |
| 3. Index | [#31](https://github.com/Anant/tekt.orbiter/issues/31) account view, N5, N7 | N1b |
| 4. Extension | [#268](https://github.com/Anant/tekt.orbiter/issues/268), [#35](https://github.com/Anant/tekt.orbiter/issues/35), then [#76](https://github.com/Anant/tekt.orbiter/issues/76) | N2, [#266](https://github.com/Anant/tekt.orbiter/issues/266) |
| 5. Service | N4, N21, then [#134](https://github.com/Anant/tekt.orbiter/issues/134) paging and filters | N1b merged, as both edit `service.rs` |

**Wave 3, 31 December to 3 January. Join the tracks and release.**

| Lane | Work | Needs |
| --- | --- | --- |
| 1. B2 | N23 | N12, [#11](https://github.com/Anant/tekt.orbiter/issues/11) |
| 2. Speech | Connect N15, N22 | N12 |
| 3. Guide | N18 on Windows, labelled preview | N17, N12 |
| 4. Release | Tag an alpha on 31 December, fix Intel if needed, submit Chrome, then Edge, then Firefox | N1, N2, N6, N26 |
| 5. Trial | [#63](https://github.com/Anant/tekt.orbiter/issues/63) with 4–5 people; fix only what blocks them | The alpha |

**If time runs short, cut in this order:** N18, N15 connection, [#76](https://github.com/Anant/tekt.orbiter/issues/76), [#35](https://github.com/Anant/tekt.orbiter/issues/35). **Never cut** N1, N2, N6, N12 or N20.

**Not in this window:** N19 Drive, N10 message text, [#231](https://github.com/Anant/tekt.orbiter/issues/231) sync, sign-in, and [#237](https://github.com/Anant/tekt.orbiter/issues/237).

**Good enough on 3 January:** no import can delete another account's chats; a new person can install, import
and find a chat without a key; and "open Notepad" and "open my GTM chat" both work by voice on Windows.

## 5.3 Five decisions for Rahul

| | Decision | Recommended default | If you choose otherwise |
| --- | --- | --- | --- |
| 1 | How to merge [#318](https://github.com/Anant/tekt.orbiter/pull/318) | Fix saved-item `open` in the same pull request, then merge. Label Guide and Drive "preview" | Merge now and fix in N12; voice open is broken on `dev` until then |
| 2 | Accept the close list and correct the closed issues | Yes. Close the list in 5.4; file N18, N19 and N30 rather than reopening [#226](https://github.com/Anant/tekt.orbiter/issues/226), [#227](https://github.com/Anant/tekt.orbiter/issues/227) and [#230](https://github.com/Anant/tekt.orbiter/issues/230) | Reopen them, which keeps history but mixes built and unbuilt work |
| 3 | Distribution, and who enrols | Signed direct downloads; Chrome, Edge, then Firefox. Start Azure and Apple enrolment today under Anant | App stores add review time, and their sandboxing is likely to conflict with dictation into other apps |
| 4 | When message text may be indexed | Not in this window. Per-provider opt-in, after encryption, export and deletion | Earlier recall by voice, at the cost of the simplest privacy promise |
| 5 | How far Drive goes this quarter | App launcher and Guide now. Drive waits for N19's safety work | A faster demo that acts without a real risk classifier |

## 5.4 Queue actions

**Close now, on code evidence:** [#45](https://github.com/Anant/tekt.orbiter/issues/45), [#56](https://github.com/Anant/tekt.orbiter/issues/56), [#99](https://github.com/Anant/tekt.orbiter/issues/99), [#193](https://github.com/Anant/tekt.orbiter/issues/193), [#194](https://github.com/Anant/tekt.orbiter/issues/194), [#195](https://github.com/Anant/tekt.orbiter/issues/195), [#196](https://github.com/Anant/tekt.orbiter/issues/196), [#197](https://github.com/Anant/tekt.orbiter/issues/197), [#200](https://github.com/Anant/tekt.orbiter/issues/200), [#224](https://github.com/Anant/tekt.orbiter/issues/224). Invite a reopen on
[#193](https://github.com/Anant/tekt.orbiter/issues/193)–[#200](https://github.com/Anant/tekt.orbiter/issues/200), since nobody repeated the XFCE check.

**Close as not planned:** [#36](https://github.com/Anant/tekt.orbiter/issues/36), [#50](https://github.com/Anant/tekt.orbiter/issues/50), [#51](https://github.com/Anant/tekt.orbiter/issues/51), [#165](https://github.com/Anant/tekt.orbiter/issues/165), [#166](https://github.com/Anant/tekt.orbiter/issues/166).

**Close after one more step:** [#20](https://github.com/Anant/tekt.orbiter/issues/20) and [#83](https://github.com/Anant/tekt.orbiter/issues/83) (a signed-in Grok import), [#313](https://github.com/Anant/tekt.orbiter/issues/313) ([#318](https://github.com/Anant/tekt.orbiter/pull/318) merges), [#213](https://github.com/Anant/tekt.orbiter/issues/213) (this list is
decided).

**Consolidate, then close the source:**

| Close | Into |
| --- | --- |
| [#33](https://github.com/Anant/tekt.orbiter/issues/33) | [#35](https://github.com/Anant/tekt.orbiter/issues/35) |
| [#55](https://github.com/Anant/tekt.orbiter/issues/55) | [#76](https://github.com/Anant/tekt.orbiter/issues/76) |
| [#57](https://github.com/Anant/tekt.orbiter/issues/57) | [#42](https://github.com/Anant/tekt.orbiter/issues/42) |
| [#52](https://github.com/Anant/tekt.orbiter/issues/52), [#53](https://github.com/Anant/tekt.orbiter/issues/53), [#54](https://github.com/Anant/tekt.orbiter/issues/54), [#61](https://github.com/Anant/tekt.orbiter/issues/61), [#73](https://github.com/Anant/tekt.orbiter/issues/73) | [#231](https://github.com/Anant/tekt.orbiter/issues/231) |
| [#100](https://github.com/Anant/tekt.orbiter/issues/100), [#101](https://github.com/Anant/tekt.orbiter/issues/101) | [#114](https://github.com/Anant/tekt.orbiter/issues/114) |
| [#89](https://github.com/Anant/tekt.orbiter/issues/89) | N22 and [#114](https://github.com/Anant/tekt.orbiter/issues/114) |
| [#151](https://github.com/Anant/tekt.orbiter/issues/151) | [#170](https://github.com/Anant/tekt.orbiter/issues/170) and [#174](https://github.com/Anant/tekt.orbiter/issues/174) |
| [#158](https://github.com/Anant/tekt.orbiter/issues/158) | [#90](https://github.com/Anant/tekt.orbiter/issues/90) |

**Defer:** [#5](https://github.com/Anant/tekt.orbiter/issues/5), [#14](https://github.com/Anant/tekt.orbiter/issues/14), [#15](https://github.com/Anant/tekt.orbiter/issues/15), [#16](https://github.com/Anant/tekt.orbiter/issues/16), [#17](https://github.com/Anant/tekt.orbiter/issues/17), [#19](https://github.com/Anant/tekt.orbiter/issues/19), [#39](https://github.com/Anant/tekt.orbiter/issues/39), [#42](https://github.com/Anant/tekt.orbiter/issues/42), [#58](https://github.com/Anant/tekt.orbiter/issues/58), [#59](https://github.com/Anant/tekt.orbiter/issues/59), [#163](https://github.com/Anant/tekt.orbiter/issues/163), [#164](https://github.com/Anant/tekt.orbiter/issues/164), [#167](https://github.com/Anant/tekt.orbiter/issues/167), [#232](https://github.com/Anant/tekt.orbiter/issues/232), [#233](https://github.com/Anant/tekt.orbiter/issues/233), [#243](https://github.com/Anant/tekt.orbiter/issues/243), [#275](https://github.com/Anant/tekt.orbiter/issues/275), [#289](https://github.com/Anant/tekt.orbiter/issues/289).

## 5.5 Issues to file

| ID | Title | Track | Priority | Effort |
| --- | --- | --- | --- | --- |
| N1 | Never delete rows from another account (a: stop-gap, b: account field; child of [#31](https://github.com/Anant/tekt.orbiter/issues/31)) | A | P0 | M |
| N2 | One provider's rate limit or crash must not stop or lock an import | A | P0 | M |
| N3 | Extension search: escape braces, keep the query out of the URL | A | P1 | S |
| N4 | Require a token on the workspace API | A | P1 | M |
| N5 | Refresh recency on re-import, and pick up provider renames | A | P1 | S |
| N6 | Store compliance: privacy policy, disclosure screen, Firefox data declaration | A | P0 | M |
| N7 | Export to Markdown, CSV and JSON, and restore. Spec: `docs/issues/158-p12-index-export.md` | A | P1 | M |
| N8 | Auto-import while a provider tab is open. Spec: `docs/issues/158-p11-auto-import.md` | A | P1 | M |
| N9 | Import official provider exports. Spec: `docs/issues/158-p07-official-export-import.md` | A | P2 | M |
| N10 | Opt-in message-text index per provider (v0.6, carries closed [#62](https://github.com/Anant/tekt.orbiter/issues/62)) | A | P3 | L |
| N11 | Index speed: integrity check, full scans, whole-workspace reloads | A | P2 | M |
| N12 | One voice grammar and the `MemoryIndex` seam; fix `open <saved item>` | B1/B2 | P0 | M |
| N13 | Connect hold-to-talk on macOS and X11 | B1 | P1 | S |
| N14 | App launcher and window switcher (from [#314](https://github.com/Anant/tekt.orbiter/issues/314)) | B1 | P0 | M |
| N15 | Streaming local recognition, endpointing, scaled timeouts (from [#314](https://github.com/Anant/tekt.orbiter/issues/314)) | B1 | P1 | M |
| N16 | Cloud streaming transcription with the user's key (from [#314](https://github.com/Anant/tekt.orbiter/issues/314)) | B1 | P2 | M |
| N17 | Bounded accessibility-tree reader, Windows first (from [#314](https://github.com/Anant/tekt.orbiter/issues/314)) | B1 | P1 | L |
| N18 | Connect Guide on Windows | B1 | P1 | M |
| N19 | Drive: observe-act loop, risk classifier, sensitive targets, exclusions, then connect | B1 | P2 | L |
| N20 | Refresh the model list before 14 January; metadata-based vision; Ollama models | B1 | P0 | S |
| N21 | Keep Linux keys across reboots with Secret Service | B1 | P1 | S |
| N22 | Setup that works with no keys, plus a microphone picker | A/B1 | P1 | M |
| N23 | Voice: open a saved item in a named browser, and prime a chat | B2 | P1 | M |
| N24 | Context from the index, with preview and per-use approval | B2 | P2 | M |
| N25 | Saved prompts and spoken routines. Spec: `docs/issues/158-p13-saved-prompts.md` | B2 | P3 | M |
| N26 | Correct API-key and voice claims in README, INSTALL, bundle text and release notes | Platform | P0 | S |
| N27 | Correct NOTICE (fonts, `cpal`, sherpa-onnx, old names); add a JavaScript licence check | Platform | P1 | S |
| N28 | Retry the macOS job once when no runner was assigned | Platform | P1 | S |
| N29 | Archive 55 finished `.manage/` specs; fix the `manage` path and stale roadmaps | Platform | P2 | S |
| N30 | Build OAuth for a sync target when one needs it (replaces closed [#230](https://github.com/Anant/tekt.orbiter/issues/230)) | Platform | P3 | L |

## 5.6 What would change this plan

- **A provider account ID cannot be read reliably.** Then turn deletion off for that provider permanently.
- **The signed-in Copilot or Gemini check fails.** Then [#170](https://github.com/Anant/tekt.orbiter/issues/170) or the Gemini scanner moves up to P0, before new providers.
- **Store review rejects the desktop dependency.** Then the extension needs a useful standalone mode, which
  changes A1.
- **Streaming recognition is less accurate than today's local model.** Then stream for the preview only and
  keep the current model for the final text.
