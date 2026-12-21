# Idea queue — MIT chat indexers

Prioritized adoptable ideas for Orbiter. Each item names the upstream pin, the Orbiter
landing site, and the principle that constrains it. Permalinks and line ranges live in
[code-map.md](code-map.md).

Priority order matches the Notion task: MCP and the local API first, then an optional
internal CLI/TUI, then data model, search, desktop bridge, capture, adapters, archives.

Phase 1 still indexes L0 only (titles, names, URLs, notes, tags). Anything that stores or
returns message text waits for v0.6 opt-in L1/L2.

---

## 1. MCP server and local API server (top priority)

Orbiter already has stdio MCP, `POST /mcp`, `GET /search`, and a separate workspace API.
The useful upstream ideas tighten that surface. They do not add a second write path.

### 1.1 One tool implementation, two transports

- **From:** ContextVolt `backend/mcp_http.py` (stdio `mcp_server` mounted at `/mcp` with
  `Authorization: Bearer`); Orbiter already does the same split in `mcp.rs` + `service.rs`.
- **Adopt:** keep one `mcp::handle` for stdio and HTTP. Document the shared contract in
  Arkitype `03`. Add MCP resources or a `vault_stats`-style `index_status` tool that returns
  counts only (ContextVolt `vault_stats`).
- **Do not adopt:** ContextVolt's option to turn HTTP auth off; tokens in `config.json`;
  tools that return `original_chat`.

### 1.2 Read-only vs write tools, nested by access

- **From:** Polylogue `docs/agents.md` three tools (`polylogue_read` / `_write` / `_act`);
  ContextVolt MCP is read-only by design.
- **Adopt:** mark Orbiter MCP tools with read-only vs write. Keep rename/tag as the only
  writes. Refuse any tool that would submit a provider composer (principle 5).
- **Do not adopt:** `polylogue_act` (`send`, `interrupt`, `embed`).

### 1.3 Search as a first-class MCP/HTTP result, still L0

- **From:** ContextVolt `search_vault`; hstry MCP `search` with mode + limit; Kept FTS
  snippets.
- **Adopt:** `index_search` should eventually call `#211` FTS5 over L0 fields and return
  rank, not a scan of every row. Keep the banned-key list (`messages`, `content`, `body`,
  cookies, keys).
- **Do not adopt:** hstry/Kept/OpenMem message-body search; ContextVolt semantic search
  until a local embedding path exists that does not violate principle 1.

### 1.4 Local API stays two listeners

- **From:** Kept loopback ingest; OpenMem companion `/health` + `/ingest`; hstry-api
  token ingest; ThreadShelf loopback routes.
- **Adopt:** companion remains the paired-extension + MCP listener; workspace API remains
  the app's own read/write. A bot API, if added, consumes the workspace/index, it does not
  widen `/chats`.
- **Do not adopt:** OpenMem ingest with no token; Kept `AllowOrigin::any()`; OpenMem
  `cors origin: true`.

### 1.5 MCP install that never writes the pairing token into a synced file

- **From:** Kept MCP README / `.mcp.json`; ContextVolt Claude Desktop snippet; Orbiter
  already writes Claude Desktop stdio without the token (`.manage/issue.0074.local-mcp.md`).
- **Adopt:** keep that rule. Optional later: the same stdio entry for Cursor / Codex if
  the owner asks. HTTP MCP URL stays token-in-header, never in the path.

### 1.6 Fail loudly on protocol and auth

- **From:** Polylogue daemon protocol identity; Orbiter already answers unknown MCP
  methods and `GET /mcp` 405.
- **Adopt:** keep naming the missing method. If Streamable HTTP SSE is ever added, it is
  a new decision; today's 405 stands.

### 1.7 `read_thread` — v0.6 / opt-in L1 MCP backlog

- **From:** ThreadShelf MCP `read_thread` in `mcp/server.ts` (tool table starts at
  L33–L55; the `read_thread` definition is L118–L138). Search returns hits; `read_thread`
  then loads the full normalized transcript of a matching thread.
- **Backlog, not skip:** keep this as a planned v0.6 MCP tool. After the user opts into
  L1 message-body storage for a named provider (principle 2, explicit consent), an MCP
  client can `index_search` / L1 search and then read the matching thread. The tool stays
  off the default allowlist until that consent is on. Phase 1 MCP continues to drop
  `messages`, `content` and `body`.
- **Gate:** explicit user consent per provider, plus the MCP allowlist. No silent L1
  read. Shared workspaces stay an L0 index (principle 2).
- **Do not adopt yet:** returning transcripts from Phase 1 `index_search`; reading a
  body the user has not opted in to store.

---

## 2. Optional internal CLI / TUI

For power-user and agent workflows on this machine. Not a second product.

### 2.1 Headless CLI beside the window

- **From:** Kept `cli/` (`daemon`, `status`, `list`, `search`, `token`); hstry `hstry-cli`
  (`search`, `list`, `show`, `stats`); ThreadShelf `ingest-cli` / `search-cli`; Polylogue
  CLI as a thin client of one operation table.
- **Adopt:** `orbiter` subcommands that call the same index functions MCP uses:
  `orbiter index list|search|status`, `orbiter mcp` (already), maybe `orbiter pair-status`.
  JSON on stdout for agents. Exit non-zero with a named reason (principle 6).
- **Do not adopt:** Kept CLI printing the live token by default; hstry `resume` into a
  coding agent; ThreadShelf generation commands.

### 2.2 Optional TUI

- **From:** hstry `crates/hstry-tui`; Polylogue terminal picker / `--explain`.
- **Adopt later:** a read-only TUI over L0 search and list, same allowlist as MCP. Useful
  when the robot window is in the way.
- **Do not adopt:** a TUI that shows transcripts.

### 2.3 One operation table

- **From:** Polylogue `docs/interfaces.md` — CLI, HTTP and MCP generated from one table.
- **Adopt:** when CLI lands, declare list/search/tag/rename once and reuse from MCP.
  Arkitype `03` should hold that table.

---

## 3. Canonical SQLite data model (Polylogue)

Orbiter already migrated off the JSON blob (`store.rs` version `2`). The remaining gap is
a regenerable schema in Arkitype `02`, plus provenance Polylogue treats as first-class.

### 3.1 Archive vs derived index

- **From:** Polylogue `schema.rs` + `inputs.sql`: original bytes in `inputs`; parsed rows
  in a rebuildable index.
- **Adopt for L0 now:** keep `items` as the derived L0 index. Record `origin`, provider
  native id, and import provenance on the row (`origin` already exists). A later L1 archive
  of raw export bytes is a separate file/table, deleted independently (principle 2).
- **Do not adopt:** Polylogue message/block/tool_call tables in Phase 1.

### 3.2 Session identity and title provenance

- **From:** Polylogue `session` table (`id` = `<origin>:<native id>`, `title`,
  `title_source`); model `Title` / `TitleSource`.
- **Adopt:** L0 items already have deterministic import ids. Add an explicit title source
  (`provider` vs `user`) — `title_edited_by_user` is already a column. Keep provider,
  url, project_id, updated.

### 3.3 STRICT schema, append-only migrations, rebuildable FTS

- **From:** Polylogue STRICT tables and schema groups; OpenMem append-only
  `schema_migrations`; ContextVolt FTS schema version + drop/rebuild.
- **Adopt:** version the Orbiter schema in `settings` (already `storage=2`); never edit a
  shipped migration; FTS as a derived table that can be dropped and rebuilt from `items` +
  `item_tags`.

### 3.4 What Arkitype `02` must say after the next pass

`02-database.md` still describes the workspace as one JSON row. That is false on this
`dev` pin. The PRD/Arkitype pass must replace "current schema" with the `items` /
`tombstones` / `settings` / `item_tags` / `service` / `paired` / `source_browsers` tables
that `store.rs`, `index.rs`, `service.rs` and `source_browser.rs` actually create.

---

## 4. Hybrid search: FTS5 + sqlite-vec + exact entity index (ContextVolt)

### 4.1 FTS5 over L0 fields (`#211`)

- **From:** ContextVolt standalone `chunks_fts` + BM25; Kept `messages_fts` (but over
  bodies — do not copy the column list); Polylogue contentless FTS files.
- **Adopt:** `items_fts` over title, note, url, provider, tags. Standalone or
  contentless, not a fragile external-content table (ContextVolt comment at
  `database.py` 235–243). Query builder that ANDs tokens (Kept `normalize_fts_query`).
  Voice search (`voice/intent.rs` `SearchIndex`) swaps onto the same trait.
- **Phase 1 constraint:** no message text in the FTS table.

### 4.2 Exact entity / identifier index

- **From:** ContextVolt `entities` table + `entity_extractor.py` (no model call).
- **Adopt on L0:** extract identifier-shaped tokens from **titles, notes, tags, URLs**
  (project ids, ticket ids already in a title). Exact lookup beats substring for
  `chatgpt-<uuid>` and similar.
- **Do not adopt:** running the extractor over chat bodies in Phase 1.

### 4.3 sqlite-vec as a later, optional ranker

- **From:** ContextVolt `vec0` tables, cosine, RRF fuse with keyword hits.
- **Adopt only when:** embeddings are produced locally or by a path the user turned on
  (principle 1), and only over L0 text in Phase 1. Vector tables stay deletable without
  touching `items`.
- **Do not adopt:** Ollama as a required dependency; Ask-Vault generation.

### 4.4 Reciprocal Rank Fusion

- **From:** ContextVolt `_rrf_fuse`.
- **Adopt:** when two L0 rankers exist (FTS + entity, later + vec), fuse by rank rather
  than mixing raw scores.

---

## 5. Desktop and localhost bridge patterns (Kept)

### 5.1 Tauri 2 + loopback server in-process

- **From:** Kept `src-tauri` (Tauri 2, axum on `127.0.0.1:18241`); Orbiter already uses
  Tauri 2 + `tiny_http`.
- **Adopt:** keep the in-process companion. Optional IPv6 loopback (`[::1]`) only if a
  browser actually needs it; Orbiter's extension already probes IPv4 ports.

### 5.2 Bearer token on every write

- **From:** Kept `check_auth` + `POST /api/ingest`.
- **Adopt:** already Orbiter's model. Keep constant-time compare (`service.rs`
  `token_matches`). Do not copy Kept's `provided != expected_token` string compare.

### 5.3 Connect / install page

- **From:** Kept `GET /connect` sniffs User-Agent to offer `chrome://extensions`,
  `edge://extensions`, etc.
- **Adopt the idea, not the page:** Orbiter already serves `GET /` as the install page.
  Browser-specific extensions URLs can improve that page. **Do not** put the pairing
  token in HTML. Orbiter's pairing window stays a user-opened 60-second gate.

### 5.4 Headless daemon for the same vault

- **From:** Kept CLI daemon sharing the vault with the desktop app.
- **Adopt:** `orbiter mcp` already opens the database without starting Tauri. A future
  `orbiter serve` must use the same store lock rules (principle 7).

### 5.5 Skip from Kept

Knowledge graph, digest, agent chat, Markdown body vault, unauthenticated asset URLs,
open CORS.

---

## 6. MV3 browser capture and encryption at rest (OpenMem)

### 6.1 MV3 shape Orbiter already mostly has

- **From:** OpenMem `manifest.json` (MV3, service worker, per-host content scripts) and
  `manifest.firefox.json`.
- **Adopt:** keep one Orbiter Link folder; Firefox event-page vs Chrome service worker
  already noted in Arkitype `01`. Per-provider modules already exist under
  `browser-extension/providers/`.
- **Do not adopt:** MAIN-world hooks; `document_start` capture of turns; live ingest of
  message text.

### 6.2 Capture stays titles and links in Phase 1

- OpenMem's whole product is live L1 capture. For Orbiter that is a v0.6 opt-in, per
  provider, with a visible indicator (principles 2 and 8). The idea to keep is the
  **pipeline shape**: content script → background → loopback POST → companion, with
  dedup by provider conversation id.

### 6.3 Encryption at rest (needed when L1 or sync lands)

- **From:** OpenMem `crypto.ts` AES-256-GCM; key file mode `0600` or env; repo encrypts
  title/content/raw payload; FTS indexed from plaintext; `content_hash` computed before
  encryption; migration 002 drops auto FTS triggers so ciphertext is never indexed.
- **Adopt for L0 now:** optional. L0 is titles and links; encrypting the SQLite file is
  a product decision, not required to ship FTS.
- **Adopt for L1 / sync:** client-side encryption before any copy leaves the machine
  (`.knowledge/accounts.sync.md`). Prefer OS keychain over a hex key file (Orbiter
  already uses the keychain for model keys). Never index ciphertext.
- **Do not adopt:** `OPENMEM_ENCRYPTION_KEY` in the environment as the primary store
  (principle 1's key rule is the same shape).

### 6.4 Append-only migrations

- **From:** OpenMem `migrations.ts`.
- **Adopt:** same rule as Polylogue — shipped migrations are immutable.

---

## 7. Web-chat provider adapters (hstry)

Focus: the adapter **interface** and the web-chat parsers. Coding-agent parsers are
backlogged separately.

### 7.1 Adapter contract

- **From:** hstry `adapters/types/index.ts` `Adapter`: `info()`, `detect(path) -> 0..1`,
  `parse()`, optional `parseStream` / `parseSince` / `export`.
- **Adopt:** a Rust (or shared) trait for **export-file** import, distinct from the
  live Orbiter Link scanners. `detect` returns a confidence and refuses paths it does
  not own (`isUnderCanonicalRoot` is for harness dirs — skip that helper except as a
  pattern for "this folder is not mine").

### 7.2 Web-chat adapters to study

| Adapter | Path | Use for Orbiter |
| --- | --- | --- |
| `chatgpt` / `chatgpt-web` | export `conversations.json` / mapping tree | Offline archive import (v0.6 / `#62`), L0 titles+ids first |
| `chatgpt-teams` | Teams browser export | Only if Teams is in scope later |
| `claude-web` | Claude.ai export JSON, including project chats | Same |
| `gemini` | Gemini / AI Studio export | Same; live Gemini import already exists in Link |
| `openwebui`, `lmstudio`, `jan` | local web UIs | Optional later providers, not Phase 1 |

### 7.3 Canonical conversation record

- **From:** hstry `Conversation` / `Message` / `CanonPart`.
- **Adopt for L0:** `externalId`, `title`, `createdAt`, `updatedAt`, `provider`,
  `readableId`. Leave `messages` empty until L1.
- **Do not adopt:** token/cost fields that require reading bodies; coding-agent
  `parentExternalId` trees.

### 7.4 Conformance fixtures

- **From:** each hstry adapter's `conformance/*.expected.json`.
- **Adopt:** fixture-driven tests when export import lands, matching Orbiter's
  "fail loudly, name the field that moved" rule.

---

## 8. Chat archive handling (ThreadShelf, UI skipped)

### 8.1 ZIP and folder ingest

- **From:** `archive-zip.ts`, `ingest.ts` (`SKIP_FILES`, walk, prefer `.json` over a
  same-stem other file, abort signal).
- **Adopt:** when `#62` archive import is built, skip `users.json`, `projects.json`,
  feedback sidecars; never turn a ZIP entry name into a filesystem path; preview counts
  before writing.

### 8.2 Provider detection from export shape

- **From:** `parser.ts` `detectProvider` (AI Studio chunks, Grok, Anthropic
  `chat_messages`, OpenAI mapping, OpenRouter, LM Studio).
- **Adopt:** detect, then parse. Unknown shape fails with the keys that were present
  (Orbiter import report already records field names only).

### 8.3 Portable backup

- **From:** `portable-backup.ts` gzip JSON, 512 MiB cap, SHA-256 `archive://` source ids
  (`archive-source.ts`).
- **Adopt:** Orbiter already has `export_backup`. A later portable format should carry
  L0 rows + tags + notes, a content hash, and a size cap. L1 bodies stay out until
  opted in.

### 8.4 Skip

`client/` UI, LanceDB, embeddings, llama.cpp, OpenRouter continuation, Obsidian,
live Codex/Claude Code watch. ThreadShelf `read_thread` is **not** skipped; it is
the v0.6 / opt-in L1 MCP backlog item in §1.7.

---

## 9. Explicit out of scope / skipped

| Item | Why it stays out |
| --- | --- |
| Coding-agent session indexers | Different product; Notion backlog. Includes hstry `claude-code`, `codex`, `cursor`, `pi`, `gemini-cli`, `grok` (Grok Build), Polylogue coding-agent sources, ThreadShelf agent-source watch. |
| `RelayHistory` | Named skip in the Notion task. Not cloned. |
| `Omnilogue` | Named skip in the Notion task. Not cloned. |
| ThreadShelf UI (`client/`) | Task says study archive handling only. |
| `MyChatArchive` | Copyleft / restricted. Not cloned. |
| `SyncNos` | Copyleft / restricted. Not cloned. |
| `getAnamne` | Copyleft / restricted. Not cloned. |
| `cass` | Copyleft / restricted. Not cloned. |
| `bAInder` | Copyleft / restricted. Not cloned. |
| `Vesti` | Copyleft / restricted. Not cloned. |
| ContextVolt `installer/LICENSE.txt` | Not MIT. |
| Any GPL/AGPL chat client | Facts only, per the parity-roadmap rule. |

---

## Suggested build order after the PRD (not issues yet)

1. Arkitype `00`–`04` regenerability pass (see the audit in `code-map.md`) — no product
   behaviour change.
2. `#211` L0 FTS5 + `index_search` / `GET /search` / voice `SearchIndex` on that index.
3. MCP/API polish: `index_status`, ranked search, CLI wrappers over the same functions.
4. L0 entity index for identifier-shaped titles/ids.
5. Export-file adapter trait + ChatGPT/Claude ZIP ingest of **L0 fields**, preview first.
6. sqlite-vec only after a principle-1 embedding path exists.
7. L1 capture, encryption, OpenMem-style pipeline — v0.6, opt-in per provider.
8. MCP `read_thread` (ThreadShelf pattern) — v0.6, only after L1 consent and the
   MCP allowlist allow a transcript read.
