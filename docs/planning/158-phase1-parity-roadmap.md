# #158 Phase 1: feature-first parity roadmap

- **GitHub issue:** https://github.com/Anant/tekt.orbiter/issues/158
- **Status:** proposed, for Rahul's triage. Nothing here is scheduled until it is triaged.
- **Base:** `dev` at `b95260c`. Also considered: open PR #155 (Grok uid socket, Gemini sidebar page, Copilot agents) and PR #156 (workspace HTTP API). Neither is merged.
- **Phase 2:** the open-source landscape and the issue specs are in [`158-phase2-landscape-and-specs.md`](158-phase2-landscape-and-specs.md) and `docs/issues/158-*.md`.

This phase compares four reference products by their **feature promises only** and maps those
promises onto Orbiter's five parity dimensions:

- threads
- projects
- bots / coordinators
- messages sent
- named artifacts

It ends with proposed roadmap additions. No feature code is written here.

---

## 1. Principles first: two of the five dimensions run into principle 2

`.knowledge/orbit.principles.md`, principle 2 (as amended by #205): Phase 1 stores titles, names,
URLs, notes and tags (L0). Message text is deferred to v0.6 as opt-in L1/L2, not permanently
ruled out. The #62 decision record is `.knowledge/content.indexing.md` (#206).

Every reference product below is a **content** product: it saves transcripts. Orbiter is an
**index** product. That difference is a choice, not a gap, and the roadmap keeps it. In practice
that means each parity dimension is split into tiers:

| Tier | What is stored | Principle status | Example |
| --- | --- | --- | --- |
| **T0: index** | Title, id, link, dates, kind, parent, account | Allowed today | A thread, a project, a bot, **an artifact's name and link** |
| **T1: counts** | Numbers and timestamps derived without keeping text | Allowed if the text is never stored or sent, but needs a ruling (see D1) | Message count per thread, prompts sent per provider per day |
| **T2: content** | Message bodies, artifact bodies, attachments | **Forbidden in Phase 1.** #62 / #206 defer L1/L2 to v0.6 as opt-in; see `.knowledge/content.indexing.md` | Transcript export, full-text search over messages, **move chat** |

Decisions this asks Rahul for (they are also issue specs in Phase 2):

- **D1: Are artifact names T0?** An artifact's title, like a conversation's title, is a label the
  provider shows in a sidebar or library. Proposed ruling: **yes**. Artifact names, kinds, ids and
  links are index data. Artifact bodies are T2.
  - *Rules out:* reading a conversation tree just to find artifact names. That route returns
    bodies. Artifact names are read only from list or library endpoints that do not carry bodies,
    or from row fields Orbiter already receives, such as Grok's `latestAssetMetadata`.
  - *Phase 2 found:* body-free artifact lists exist for Gemini (`jGArJ`), Perplexity
    (`/rest/assets/search`) and Grok (row fields). They do **not** exist for ChatGPT canvas or
    Claude artifacts. Their titles live only inside the conversation tree, so for those two
    providers the T0 route is the official data export (P-7) or a documented gap.
- **D2: Are message counts T1-acceptable?** Proposed ruling: **yes, when they come from a list row
  or a send-event counter that never touches the text.**
  - *Rules out:* fetching a transcript "only to count it".
- **D3: Move chat.** It needs the transcript in the browser, at least for a moment. Proposed ruling:
  allow a **scoped, transient exception** inside Orbiter Link only. In practice:
  - The transcript is read in the source tab and handed straight to the target tab's composer.
  - It is never written to the index, the service, the MCP server, sync, or the import report.
  - It primes the composer and never submits (principle 5).
  - It never calls a model API (principle 1). MoveChat's API-key "AI summary" mode is therefore
    **ruled out**.
  - This belongs under #62 as its own decision record, separate from archive.

---

## 2. What the reference products promise

The sources and their reliability are in the Phase 2 doc. In short:

- **MoveChat:** read from its MIT source.
- **AI Chat Keeper:** read from its official README.
- **ContextWizard and AI Chat Backup:** read from store snippets only. The store pages could not be
  fetched from this environment, and the Edge listing ids in #158 could not be matched with
  certainty.

| | AI Chat Keeper | ContextWizard | AI Chat Backup | MoveChat |
| --- | --- | --- | --- | --- |
| Positioning | Save and tag AI chats as a local knowledge base | "Unified context or memory layer" across AI chats | Local vault for AI chat backups | Switch AI models mid-chat, keeping every message |
| Price / licence | Free, proprietary | Freemium (paid sync) | Free | Free, **MIT** |
| Providers | 13: ChatGPT, Claude, Gemini, Grok, Perplexity, Copilot, DeepSeek, Kimi, Qwen, Doubao, Yuanbao, ERNIE, Zhipu | 10–14: adds HuggingChat, Poe, custom URL patterns | 5: ChatGPT, Claude, Gemini, Grok, Perplexity | 5: ChatGPT, Claude, Gemini, Perplexity, DeepSeek |
| Capture | Manual: the copy button saves a message, a floating bar saves the whole chat; DOM | **Passive**: MutationObserver, from install onward, no back history; DOM | Manual Save button; DOM | Manual "capture this session"; ChatGPT through the internal API, the rest through DOM |
| Threads | Yes (content) | Yes (content) | Yes (content) | Yes (content) |
| Projects | No (tags only) | "Workspaces" that mix providers | Not stated | No |
| Bots / GPTs / Gems | Not stated | Not stated | Not stated | Not stated |
| Messages | Saves single messages | Bookmarks on a message, reminders, prompt templates | Not stated | Role, content, reasoning and timestamp per message |
| Artifacts / files | Markdown with code blocks | Not stated | Not stated | Code, LaTeX, images and attachments (file **names** kept); artifact titles not modelled |
| Search | Local full-text, tag and platform filters | Titles, summaries and bodies across platforms | Keyword and platform | Title substring only |
| Export | MD, JSON, ZIP backup and restore | JSON (one variant also PDF, HTML, MD, CSV) | Backup and restore | MD, PDF, JSON, ZIP (md + json + images) |
| Cross-provider | None | "Context layer" wording only | **Seed prompts** to continue elsewhere | **Move chat**: a full transcript `.md` and the files attached in the target composer, optional auto-send; a separate summary mode that uses your own API key |
| Privacy | Local; anonymous telemetry on | Encrypted local; paid sync | Local, no telemetry | Local, no telemetry |

**What none of them does:**

- None indexes provider-side **projects**, **custom bots**, or **artifact names**.
- None imports **full back history** from the provider's own list. They capture forward, or one
  chat per click.
- None runs a **local MCP server**.

Orbiter already leads on the three structural dimensions: threads, projects and bots. It trails
on breadth of providers, on in-page convenience, and on everything that is content (T2).

---

## 3. Where Orbiter stands on `dev`

Legend:

- ✅ built and **observed** on a live account
- 🟡 built from public clients or the provider's bundle, **not yet seen signed-in** (or only in an open PR)
- ❌ absent
- ⛔ absent **by principle**

Sources: `browser-extension/providers.js`, `.knowledge/provider.web.endpoints.md`, `src-tauri/src/store.rs`.

| Dimension | Claude | ChatGPT | Grok | Gemini | Copilot | Perplexity | DeepSeek / Mistral / Meta AI / Kimi / Qwen |
| --- | --- | --- | --- | --- | --- | --- | --- |
| **Threads** | ✅ `chat_conversations`, all orgs | ✅ `backend-api/conversations` | ✅ `rest/app-chat/conversations`, including per-project and bot chats | 🟡 `MaZiqc`; #151 reports none indexed; #155 adds a sidebar page | 🟡 `/c/api/conversations`; #151 | ❌ #19 (launch only, no list endpoint) | ❌ |
| **Projects** | ✅ `projects`, archived skipped, swept | ✅ `gizmos/snorlax/sidebar`, cursor-paged, swept | ✅ `rest/workspaces` own and shared, not swept | ❌ no project RPC known (gap documented) | ❌ Pages and notebooks live in M365, not requested | ❌ Spaces | ❌ |
| **Bots / coordinators** | 🟡 Project Coordinators via `/v1/code/channels` and `is_coordinated` (#142) | ✅ sidebar GPTs; 🟡 `discovery/mine` (#143) | 🟡 `ws/bot` roster, never seen live (#151, #155) | 🟡 Gems `CNgdBe` kinds 2 and 1 | ❌ on `dev`; 🟡 agents in #155 | ❌ | ❌ |
| **Messages sent** | ⛔ T2 / ❌ T1 | ⛔ / ❌ | ⛔ / ❌ | ⛔ / ❌ | ⛔ / ❌ | ⛔ / ❌ | ⛔ / ❌ |
| **Named artifacts** | ❌ | ❌ (canvas, images library) | ❌ (`latestAssetMetadata` and `mediaTypes` are received and **dropped**) | ❌ (canvas) | ❌ (Pages are M365) | ❌ (pages) | ❌ |

**Cross-cutting gaps that block consistency, whatever the provider:**

1. **Entity model.**
   - `items.type` is `chat | project`. A bot is a project with `tags: ['bot']`, and the Bots filter
     (#144) depends on that tag.
   - There is no `artifact` kind, no generic parent link (only `project_id`), no `account` (#31),
     and no counts.
   - So "consistent across providers" cannot be expressed in the schema yet.
2. **Parity is prose, not data.** The parity matrix lives in #90's markdown and in
   `provider.web.endpoints.md`. Nothing in the import report says, per provider and per
   dimension, whether a dimension was read, unsupported, unverified, or ruled out by principle.
   Principle 6 (degrade loudly) wants this to be machine-visible.
3. **Sweeps.** Grok, Gemini and Copilot are never swept, because a row does not record its account.
   This is #31 again.
4. **Completeness.** Every provider depends on undocumented list endpoints. There is no second
   source of truth, such as the official data exports, to check counts against (#96).

---

## 4. Proposed roadmap additions

Grouped as a new **Wave P ("Parity v2")**. It follows the existing Wave 3 umbrella #90 and does not
replace it. Each line is a proposed issue, specced in `docs/issues/158-*.md`. Type follows the
repository labels: `clarify` means a decision is needed first, `execute` means it is ready once
triaged.

### P0: the model and the measuring stick (unblocks everything else)

| # | Proposal | Type | Why |
| --- | --- | --- | --- |
| P-1 | **Entity model v2**: `kind` = thread / project / bot / artifact; `parent_id`; `account`; optional counts. Migrate `tags:['bot']` | clarify then execute | Without it, "artifact" and "bot" are tags and conventions, not data. Serialize with #31 and #6 (Track I/J) |
| P-2 | **Provider capability manifest and parity report**: each scanner declares, per dimension, `read`, `unverified`, `unsupported:<reason>` or `principle:<n>`. The import report and Settings render it, and #90's matrix is generated from it | execute | Turns #90 into a test, not a table. Gaps become explicit (principle 6) |
| P-3 | **Parity conformance fixtures**: one recorded field-name fixture per provider and dimension in `tests/scanners.test.mjs`, plus the signed-in verify checklist | execute | Keeps parity from regressing when endpoints move |

### P1: close the structural gaps on today's six providers

| # | Proposal | Type | Why |
| --- | --- | --- | --- |
| P-4 | **Named artifacts, T0**: index artifact names and links where a body-free list exists: Gemini (`jGArJ`), Grok (`latestAssetMetadata`), Perplexity assets. ChatGPT canvas and Claude artifacts come through P-7 exports. Gaps are documented, never guessed | clarify (D1) | The new dimension #158 calls out. No reference product has it |
| P-5 | **Message activity, T1**: message count and last-message time where list rows carry them, plus an opt-in in-page **send counter** (counts and timestamps only) | clarify (D2) | "Messages sent" parity without crossing principle 2 |
| P-6 | **Perplexity provider: threads and Spaces**. Refresh #19 with documented endpoints | execute after a signed-in check | All four reference products support Perplexity; Orbiter only launches it |
| P-7 | **Official data-export import**: ChatGPT `conversations.json`, Claude export, Google Takeout (Gemini), Grok export. Titles, ids, dates and project links are kept; bodies are dropped in the parser, which never writes them | execute | A second source of truth for completeness (#96), and back history for providers whose list endpoints are unverified |

### P2: breadth and convenience, borrowed from the reference products

| # | Proposal | Type | Borrowed from |
| --- | --- | --- | --- |
| P-8 | **Move chat (switch provider mid-chat)**: transient, in-browser handoff from the source tab to the target composer. A transcript file or a provider-written summary; primes, never submits | clarify (D3, under #62) | MoveChat, AI Chat Backup ("seed prompts") |
| P-9 | **Handoff without content**: "continue this in X" primes the target with a **user-written** brief plus the source link and title. Shippable under today's principles | execute | MoveChat templates, #11 prime composer |
| P-10 | **More providers, launch then import**: DeepSeek, Mistral Le Chat, Meta AI, Kimi, Qwen, Poe. A feasibility table per provider | clarify | AI Chat Keeper (13), ContextWizard (10+) |
| P-11 | **Auto-import on provider visit**: incremental, debounced re-scan while a signed-in provider tab is open, instead of import-on-demand only | execute | ContextWizard's passive capture, done Orbiter's way (lists, not DOM) |
| P-12 | **Index export and restore**: Markdown, JSON, CSV, HTML bookmarks of the **index** (T0). Content export waits on #62 | execute | Every reference product exports; Orbiter's index has no portable file except #73 |
| P-13 | **Saved prompts and handoff templates**: the user's own text (allowed: it is the user's note, not provider content), primed into any provider through #11 | clarify | ContextWizard templates, MoveChat handoff templates |
| P-14 | **Cross-provider collections**: a user-made group that mixes threads, projects, bots and artifacts from many providers. It complements #34's same-name virtual projects | clarify | ContextWizard workspaces, AI Chat Keeper tags |

### Explicitly not proposed (and why)

- **Background DOM capture of transcripts** (ContextWizard, AI Chat Keeper). Ruled out by principle
  2, and DOM capture is the most fragile surface (principle 6). If #62 opens content, prefer
  provider list and export endpoints over DOM.
- **Auto-send** (MoveChat's toggle). Ruled out by principle 5.
- **API-key summaries for handoff** (MoveChat). Ruled out by principle 1. A summary may only come
  from the source provider itself, written by the user's own send.
- **Telemetry** (AI Chat Keeper ships with tracking on). Ruled out by principle 3.

### Sequencing

```
P-1 entity model ──┬── P-4 artifacts (needs D1)
  (with #31, #6)   ├── P-5 message activity (needs D2)
                   └── P-14 collections
P-2 capability manifest ── P-3 fixtures ── #90 acceptance
P-6 Perplexity, P-10 more providers ── reuse P-2 / P-3
P-7 export import ── checks #96 completeness
P-9 handoff without content ── #11 prime ── P-8 move chat (needs D3 under #62)
P-11 auto-import, P-12 index export: independent
```

Track ownership follows the existing track map in `ROADMAP.md`:

- P-2, P-3, P-4, P-6, P-10 and P-11 → **Track B** (scanners). Serialize them after #142, #143 and #155.
- P-1 → **Track I/J** (storage).
- P-7 and P-12 → a new **Track K**: import/export, which owns `src-tauri/src/export.rs` and a new
  `browser-extension/export-import.js`.
- P-8, P-9 and P-13 → **Track L**: composer and handoff, which owns
  `browser-extension/handoff.js` and builds on #11.
