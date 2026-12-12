# #158 Phase 2: open-source landscape and proposed issue specs

- **GitHub issue:** https://github.com/Anant/tekt.orbiter/issues/158
- **Status:** research notes plus proposed issues, for Rahul's triage. Nothing is filed or built yet.
- **Phase 1:** [`158-phase1-parity-roadmap.md`](158-phase1-parity-roadmap.md). That doc defines the
  tiers (T0 index / T1 counts / T2 content) and the decisions D1–D3 used here.

## How this was researched, and what could not be verified

- **Researched:** 2026-12-12.
- **GitHub repos:** README pages were read through WebFetch. Selected source files were read from
  `raw.githubusercontent.com`. Endpoint strings marked **(src)** below were taken from source files,
  not from READMEs.
- **Could not be fetched from this session:**
  - Edge Add-ons, Chrome Web Store, `aichatkeeper.com`, `vc067.github.io` and Greasyfork.
  - Those product summaries rest on search snippets, an official README (AI Chat Keeper), and the
    MoveChat repository, which is also the source of its landing page.
- **Edge listing ids in #158:** neither *ContextWizard* (`nknoac…`) nor *AI Chat Backup* (`hgknebf…`)
  could be matched to a page. The notes describe the same-named Chrome listings. Confirm in a browser
  before relying on them.
- **Licence.** Orbiter is **Business Source License 1.1**.
  - MIT, Apache-2.0 and BSD code may be reused with its notice kept.
  - GPL-3.0 and AGPL-3.0 code must **not** be copied into Orbiter. Learn the facts (paths, RPC ids,
    field names) and write the code fresh.
  - Unlicensed or custom-licensed code is treated as do-not-copy.

---

## 1. Landscape

### 1.1 Capture extensions and scripts

| Project | Licence | Providers | Method | What Orbiter takes from it |
| --- | --- | --- | --- | --- |
| [pionxzh/chatgpt-exporter](https://github.com/pionxzh/chatgpt-exporter) (~3k★) | MIT | ChatGPT | Internal API | `gizmos/snorlax/sidebar?conversations_per_gizmo=0&cursor`, `gizmos/{id}/conversations?cursor` (src). **Pinned projects' chats are left out of the main list**, so it probes each project's first page (`fetchHiddenProjectConversations`). Canvas: `metadata.canvas{textdoc_id, textdoc_type, version, title}` on `canmore.*_textdoc` tool messages (src). The source says canvas was offered until May 2026 (unverified) |
| [brianjlacy/export-chatgpt](https://github.com/brianjlacy/export-chatgpt) | MIT | ChatGPT | API, CLI | `canvas_asset_pointer` as a second canvas carrier; Teams `account-id` |
| [agarwalvishal/claude-chat-exporter](https://github.com/agarwalvishal/claude-chat-exporter) (~770★) | MIT | Claude | API, console | Its `CLAUDE.md` is the best Claude contract found. Artifacts are `tool_use name=artifacts` with `input{command, id, title, type, language}`. **The title is `input.title`**, but it only appears in the conversation tree (T2) |
| [withLinda/claude-project-knowledge-exporter](https://github.com/withLinda/claude-project-knowledge-exporter) | n/v | Claude | API | `/api/organizations/{org}/projects/{id}/docs`: project knowledge files. Returns content, so only a names-only list route would be T0 |
| [LofiSu/grok-export-tool](https://github.com/LofiSu/grok-export-tool) | MIT | Grok, Grok Bot | API and socket | `response-node` and `load-responses` (T2; Orbiter already refuses both). Confirms the `ws/bot` JSON-RPC |
| [clappingmonkey/deplexity](https://github.com/clappingmonkey/deplexity) | MIT | Perplexity | API (uTLS) | **New for Orbiter** (src): `POST /rest/thread/list_ask_threads`, `GET /rest/spaces`, `GET /rest/collections/get_collection?collection_slug=`, `/rest/collections/{uuid}/project_files/tree`, `/rest/assets/search`. Cloudflare binds `cf_clearance` to TLS, so calls must run **in the page** |
| [j2h4u/perplexport](https://github.com/j2h4u/perplexport) | MIT | Perplexity | In-page fetch (Puppeteer) | Confirms the in-page requirement |
| [Covai-Labs/ACE](https://github.com/Covai-Labs/ACE) | **AGPL**: hazard | 9+ providers, including Mistral, Qwen, Meta AI | DOM | Proof that DOM capture scales to many providers. Has a "continuation" feature. Do not copy |
| [VC067/MoveChat](https://github.com/VC067/MoveChat) | MIT | ChatGPT, Claude, Gemini, Perplexity, DeepSeek | ChatGPT API, others DOM | Move chat: a full transcript `.md` and files injected into the target composer through `DataTransfer` on `<input type=file>`, with `paste`/`drop` fallbacks. Optional API-key summary; optional auto-send |
| [Shaivpidadi/ConvoPort](https://github.com/Shaivpidadi/ConvoPort) | MIT | multi | DOM | Preview before inject; selector fallbacks; a `validate:selectors` CI script |
| [sonymas/ctxport](https://github.com/sonymas/ctxport) | MIT | multi | DOM | A "Context Bundle": Markdown with frontmatter, modes Full / User-only / Code-only / Compact |
| [saeedezzati/superpower-chatgpt](https://github.com/saeedezzati/superpower-chatgpt) | Custom, no reuse | ChatGPT | — | UX reference only (folders, auto-sync) |

### 1.2 Official-export readers

| Project | Licence | Inputs | Takeaway |
| --- | --- | --- | --- |
| [mohamed-chs/convoviz](https://github.com/mohamed-chs/convoviz) (~900★) | MIT | ChatGPT export (2026 split format); Claude `conversations-000.zip` plus `projects-000.zip` and `memories-000.zip` | The Claude export now carries **projects**. Binaries are omitted (named only). Incremental re-runs keep user edits |
| [simonw/claude-to-sqlite](https://pypi.org/project/claude-to-sqlite) | Apache-2.0 | Claude export | A SQLite shape for exports |
| [yetanotherchris/openwebui-importer](https://github.com/yetanotherchris/openwebui-importer) | MIT | ChatGPT, Claude, **Grok** (`prod-grok-backend.json`) | Grok export shape: `conversations[].conversation{title, create_time, conversation_id}` |
| Google Takeout (Gemini) | — | "My Activity → Gemini Apps" (HTML), Gems separately | No open parser found. Activity HTML has no stable conversation id (unverified) |

### 1.3 Indexers, MCP and data models

| Project | Licence | Takeaway |
| --- | --- | --- |
| [mlshv/OwnYourChat](https://github.com/mlshv/OwnYourChat) | MIT (per README) | **Closest architecture to Orbiter.** An Electron app with one persisted session partition per provider; fetches run in the page. Schema: `conversations{provider, title, created, updated, synced_at, message_count, sync_error, sync_retry_count}` and `provider_state{status}`. MCP tools: `list_conversations`, `search_conversations`, `search_messages` |
| [queelius/ctk](https://github.com/queelius/ctk) | MIT | A conversation is a tree; SQLite FTS5; MCP server; importers for openai, anthropic, gemini and copilot |
| [dotCipher/ai-vault](https://github.com/dotCipher/ai-vault) | MIT | Already cited for Gemini paging. A projects/workspaces hierarchy index and an assets index with SHA-256 dedup |
| [HanaokaYuzu/Gemini-API](https://github.com/HanaokaYuzu/Gemini-API) (~3.9k★) | **AGPL**: facts only | RPC ids (src): `MaZiqc` list chats, `CNgdBe` list gems, **`jGArJ` LIST_GEMINI_APP_ARTIFACTS** (new), `hNvQHb`/`EqPOKe` read turns (T2, already refused), `ZKcapf` memories |
| [chathub-dev/chathub](https://github.com/chathub-dev/chathub) (~10.7k★) | **GPL**: hazard | Web-session multi-model chat. Has no handoff feature |
| [open-webui/open-webui](https://github.com/open-webui/open-webui) | Custom | Open WebUI chat JSON (`history.messages{id:{parentId, childrenIds}}`, `currentId`) is the de facto interchange format. ACE and openwebui-importer emit it |
| [yoavf/continuo](https://github.com/yoavf/continuo) | MIT | Handoff length policy: send the full transcript if it fits the target model's context; otherwise a structured brief plus the last turns |

### 1.4 Synthesis for Orbiter

1. **Endpoint knowledge per provider**, ranked by what may be reused:

   | Provider | Best sources |
   | --- | --- |
   | ChatGPT | pionxzh (MIT) |
   | Claude | agarwalvishal (MIT) |
   | Grok | LofiSu (MIT), ai-vault (MIT) |
   | Perplexity | deplexity (MIT), OwnYourChat (MIT) |
   | Gemini | HanaokaYuzu (AGPL, facts only) |
   | Copilot | **Orbiter's own notes are ahead of open source.** Copilot agents and Pages are undocumented everywhere |
   | DeepSeek, Mistral, Meta AI | DOM only, through AGPL ACE. No API-level knowledge is public |

2. **Data model.** Every serious tool models:
   - a **container** (project / workspace / Space) as the parent;
   - a **bot as a property of the conversation** (`gizmo_id`, gem id, `botAgentId`) and also as a
     listed entity;
   - artifacts as `{id, title, kind, version}`;
   - sync bookkeeping (`synced_at`, `sync_error`, per-provider status).

   This matches proposal **P-1**, and it backs keeping bots both as entities and as a link on the thread.

3. **Artifact names: body-free sources exist for only some providers.** Under D1, these are the routes:

   | Provider | Body-free route? | What exists |
   | --- | --- | --- |
   | Gemini | ✅ | `jGArJ` artifact list RPC (documented; shape unverified) |
   | Perplexity | ✅ | `/rest/assets/search` |
   | Grok | ✅ | `latestAssetMetadata` and `mediaTypes` on the chat row Orbiter already receives (field names observed; inner shape not yet) |
   | ChatGPT | ❌ | Canvas title only inside the conversation (T2). The image library is the remaining candidate (unverified) |
   | Claude | ❌ | Artifact title only inside the conversation (T2). Project knowledge file *names* are a candidate, if a names-only route exists (unverified) |

   So on ChatGPT and Claude, artifact names are reachable only through the **official exports**
   (P-7). The parser reads them and drops the bodies, or the provider gets a documented gap until
   #62 decides.

4. **Move chat prior art** agrees on four things:
   - inject into the target composer, preferring file attach for long transcripts;
   - carry the current branch only, with reasoning stripped;
   - show a preview before injecting;
   - check selectors for drift in CI.

   Orbiter's principles add three constraints: no auto-send, no API summary, and no persistence.
5. **Risks.**
   - **ToS:** every live method uses undocumented session endpoints. The official exports are the
     low-risk path.
   - **Churn, with dated evidence:** canvas retired, Claude's artifact format changed, Perplexity is
     behind a Cloudflare TLS binding, a DeepSeek `cache_version` change broke scripts.
   - **Copyleft:** the biggest Gemini and multi-provider DOM sources are AGPL or GPL.

   All of this supports principle 6 (degrade loudly) and P-2/P-3 (capability manifest and fixtures).

---

## 2. Proposed issues (for triage)

Each spec is in `docs/issues/`, in the same layout as the existing specs. Numbers are assigned when
the issues are filed. Nothing is filed yet.

| Proposal | Spec | Suggested labels | Milestone guess |
| --- | --- | --- | --- |
| P-1 Entity model v2: thread / project / bot / artifact, parent, account | [`158-p01-entity-model-v2.md`](../issues/158-p01-entity-model-v2.md) | `clarify`, `enhancement` | v0.3 (with #31) |
| P-2 Provider capability manifest and generated parity report | [`158-p02-capability-manifest.md`](../issues/158-p02-capability-manifest.md) | `execute`, `enhancement` | v0.3 |
| P-3 Parity conformance fixtures and signed-in verify protocol | [`158-p03-parity-fixtures.md`](../issues/158-p03-parity-fixtures.md) | `execute` | v0.3 |
| P-4 Named artifacts index (T0) | [`158-p04-named-artifacts.md`](../issues/158-p04-named-artifacts.md) | `clarify` (D1) | v0.3.x |
| P-5 Message activity counts (T1) | [`158-p05-message-activity.md`](../issues/158-p05-message-activity.md) | `clarify` (D2) | v0.3.x |
| P-6 Perplexity threads and Spaces (refresh #19) | [`158-p06-perplexity-threads-spaces.md`](../issues/158-p06-perplexity-threads-spaces.md) | `execute` after a signed-in check | v0.3.x |
| P-7 Official data-export import (titles only) | [`158-p07-official-export-import.md`](../issues/158-p07-official-export-import.md) | `execute` | v0.3.x |
| P-8 Move chat: transient cross-provider handoff | [`158-p08-move-chat.md`](../issues/158-p08-move-chat.md) | `clarify` (D3, under #62) | v0.4 |
| P-9 Continue elsewhere without content | [`158-p09-continue-elsewhere.md`](../issues/158-p09-continue-elsewhere.md) | `execute` after #11 | v0.4 |
| P-10 More providers: feasibility and launch | [`158-p10-more-providers.md`](../issues/158-p10-more-providers.md) | `clarify` | backlog |
| P-11 Auto-import on provider visit | [`158-p11-auto-import.md`](../issues/158-p11-auto-import.md) | `execute` | v0.4 |
| P-12 Index export and restore | [`158-p12-index-export.md`](../issues/158-p12-index-export.md) | `execute` | v0.3.x |
| P-13 Saved prompts and handoff templates | [`158-p13-saved-prompts.md`](../issues/158-p13-saved-prompts.md) | `clarify` | v0.4 |
| P-14 Cross-provider collections | [`158-p14-collections.md`](../issues/158-p14-collections.md) | `clarify` | v0.4 |
