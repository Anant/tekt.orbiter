# Code map — MIT chat indexers

Permalinks are pinned to the clone HEADs in [README.md](README.md). Line ranges were read
from those clones on 2026-12-21. Idea ids match [idea-queue.md](idea-queue.md).

Orbiter paths are relative to this repository at `dev` `977ae7e58a28a80601e2f6fe7300c4ca2ff3b56b`.

---

## MIT attribution / NOTICE

If a later change **copies** code (not merely an idea):

1. Add the upstream copyright + MIT permission notice to `NOTICE` and a file under
   `THIRD_PARTY_LICENSES/`.
2. Name the work in Settings → About.
3. Keep the upstream `LICENSE` text with the copied portion.

| Upstream | LICENSE permalink | NOTICE line if code is copied |
| --- | --- | --- |
| Kept | https://github.com/egroup-labs/kept/blob/c81d59f956fad8579f9b937ea01fb7cef2b2f2a1/LICENSE#L1-L21 | `Kept` — Copyright (c) 2026 E-Group Labs — MIT |
| ContextVolt | https://github.com/Rithvickkr/ContextVolt/blob/af22930c523d8465fce41019421efd4defc3bf35/LICENSE#L1-L21 | `ContextVolt` — Copyright (c) 2026 Rithvickkr — MIT. Do **not** copy `installer/LICENSE.txt`. |
| Polylogue | https://github.com/Sinity/polylogue/blob/9638d85c6978ea9c52da910e72889d333383496d/LICENSE#L1-L21 | `Polylogue` — Copyright (c) 2025 Sinity — MIT |
| OpenMem | https://github.com/arunrajiah/openmem/blob/2008831492524c2dd82c65d154646c95a0cf3ca3/LICENSE#L1-L21 | `OpenMem` — Copyright (c) 2026 OpenMem contributors — MIT |
| hstry | https://github.com/byteowlz/hstry/blob/0a780c01ee8b93741ee220a65a5c15c7ebd12da0/LICENSE#L1-L21 | `hstry` — Copyright (c) 2025 byteowlz — MIT |
| ThreadShelf | https://github.com/ChrystianSchutz/ThreadShelf/blob/7b8adc39b2f7db3de5e6f6abb1a23385febc7432/LICENSE#L1-L21 | `ThreadShelf` — Copyright (c) 2026 Chrystian Schutz — MIT |

Ideas without copied code need no NOTICE entry (`.knowledge/third-party.licences.md`).

---

## Idea → upstream permalinks → Orbiter landing

### 1. MCP server and local API

| Idea | Upstream (pinned) | Orbiter today | Arkitype layer |
| --- | --- | --- | --- |
| 1.1 Shared stdio + HTTP MCP | ContextVolt HTTP mount and bearer: https://github.com/Rithvickkr/ContextVolt/blob/af22930c523d8465fce41019421efd4defc3bf35/backend/mcp_http.py#L1-L25 · token resolve: https://github.com/Rithvickkr/ContextVolt/blob/af22930c523d8465fce41019421efd4defc3bf35/backend/mcp_http.py#L76-L80 · stdio tools: https://github.com/Rithvickkr/ContextVolt/blob/af22930c523d8465fce41019421efd4defc3bf35/backend/mcp_server.py#L173-L222 · `vault_stats`: https://github.com/Rithvickkr/ContextVolt/blob/af22930c523d8465fce41019421efd4defc3bf35/backend/mcp_server.py#L335-L365 | `src-tauri/src/mcp.rs` `handle` L42–73, `tools` L92–150, `cli` L514–538; `src-tauri/src/service.rs` `POST /mcp` L645–646, `prepare_mcp` L759–815; `src-tauri/src/main.rs` early `mcp` exit L993–997 | `03` companion + MCP (MCP itself is missing from `03`) |
| 1.2 Nested access | Polylogue three tools: https://github.com/Sinity/polylogue/blob/9638d85c6978ea9c52da910e72889d333383496d/docs/agents.md#L45-L82 · ContextVolt read-only design: https://github.com/Rithvickkr/ContextVolt/blob/af22930c523d8465fce41019421efd4defc3bf35/backend/mcp_server.py#L1-L27 | `mcp.rs` banned keys L13–26; tools are mixed read/write without MCP hints | `03` |
| 1.3 Ranked L0 search | ContextVolt `search_vault` schema: https://github.com/Rithvickkr/ContextVolt/blob/af22930c523d8465fce41019421efd4defc3bf35/backend/mcp_server.py#L173-L192 · hstry MCP `search`: https://github.com/byteowlz/hstry/blob/0a780c01ee8b93741ee220a65a5c15c7ebd12da0/crates/hstry-mcp/src/main.rs#L141-L176 · Kept FTS query: https://github.com/egroup-labs/kept/blob/c81d59f956fad8579f9b937ea01fb7cef2b2f2a1/app/src-tauri/src/db.rs#L380-L401 | `index.rs` `search` L104–118 and `find` L133–165 (substring); `service.rs` `GET /search` L643, `search_chats` L1447+ | `02` `#211`, `03` |
| 1.4 Two listeners, token on write | Kept ingest auth: https://github.com/egroup-labs/kept/blob/c81d59f956fad8579f9b937ea01fb7cef2b2f2a1/app/src-tauri/src/server.rs#L29-L45 and https://github.com/egroup-labs/kept/blob/c81d59f956fad8579f9b937ea01fb7cef2b2f2a1/app/src-tauri/src/server.rs#L416-L427 · OpenMem **unauthenticated** ingest (counter-example): https://github.com/arunrajiah/openmem/blob/2008831492524c2dd82c65d154646c95a0cf3ca3/packages/companion/src/routes/ingest.ts#L5-L30 · hstry README token ingest: https://github.com/byteowlz/hstry/blob/0a780c01ee8b93741ee220a65a5c15c7ebd12da0/README.md#L72-L80 | Companion `service.rs` L1–10, routes L637–651; workspace API `workspace_api.rs` L1–22 | `01` ports, `03` routes |
| 1.5 MCP install without token in config | Kept MCP stdio server: https://github.com/egroup-labs/kept/blob/c81d59f956fad8579f9b937ea01fb7cef2b2f2a1/mcp/src/index.ts#L52-L66 and transport L194–196 | `claude_desktop.rs`; `mcp_link` keeps token out of the URL (`service.rs` L216–262) | `03` `connect_claude_desktop` / `mcp_link` |
| 1.6 Loud protocol errors | Polylogue protocol identity: https://github.com/Sinity/polylogue/blob/9638d85c6978ea9c52da910e72889d333383496d/docs/interfaces.md#L27-L28 | `mcp.rs` unknown method L65–67; `GET /mcp` 405 `service.rs` L874–877 | `03` |
| 1.7 `read_thread` v0.6 / opt-in L1 backlog | ThreadShelf MCP server table: https://github.com/ChrystianSchutz/ThreadShelf/blob/7b8adc39b2f7db3de5e6f6abb1a23385febc7432/mcp/server.ts#L33-L55 · `read_thread` tool: https://github.com/ChrystianSchutz/ThreadShelf/blob/7b8adc39b2f7db3de5e6f6abb1a23385febc7432/mcp/server.ts#L118-L138 · handler: https://github.com/ChrystianSchutz/ThreadShelf/blob/7b8adc39b2f7db3de5e6f6abb1a23385febc7432/mcp/server.ts#L367-L368 | Phase 1 MCP allowlist in `mcp.rs` / `index.rs` drops bodies. After L1 consent, a gated `read_thread` would land in `mcp.rs` | `03` MCP; `02` L1 tables |

### 2. Optional CLI / TUI

| Idea | Upstream (pinned) | Orbiter today | Arkitype layer |
| --- | --- | --- | --- |
| 2.1 Headless CLI | Kept CLI commands: https://github.com/egroup-labs/kept/blob/c81d59f956fad8579f9b937ea01fb7cef2b2f2a1/cli/src/cli.rs#L21-L80 · hstry CLI entry: https://github.com/byteowlz/hstry/blob/0a780c01ee8b93741ee220a65a5c15c7ebd12da0/crates/hstry-cli/src/main.rs#L1-L38 · ThreadShelf ingest CLI: https://github.com/ChrystianSchutz/ThreadShelf/blob/7b8adc39b2f7db3de5e6f6abb1a23385febc7432/src/ingest-cli.ts#L1-L25 | Only `orbiter mcp` / `orbiter mcp install` (`main.rs` L993–997, `mcp.rs` L514–538) | `01` commands, `03` |
| 2.2 TUI | hstry TUI crate present at this pin: `crates/hstry-tui` (workspace member in https://github.com/byteowlz/hstry/blob/0a780c01ee8b93741ee220a65a5c15c7ebd12da0/Cargo.toml) · Polylogue terminal: https://github.com/Sinity/polylogue/blob/9638d85c6978ea9c52da910e72889d333383496d/docs/interfaces.md#L1-L12 | none | `04` if a TUI is offered; otherwise `03` only |
| 2.3 One operation table | https://github.com/Sinity/polylogue/blob/9638d85c6978ea9c52da910e72889d333383496d/docs/interfaces.md#L16-L20 | MCP tools and HTTP routes are declared separately | `03` |

### 3. Canonical SQLite data model (Polylogue)

| Idea | Upstream (pinned) | Orbiter today | Arkitype layer |
| --- | --- | --- | --- |
| 3.1 Archive vs index | Schema rules: https://github.com/Sinity/polylogue/blob/9638d85c6978ea9c52da910e72889d333383496d/crates/store/src/schema.rs#L1-L15 · inputs (raw): https://github.com/Sinity/polylogue/blob/9638d85c6978ea9c52da910e72889d333383496d/crates/store/src/schema/inputs.sql#L1-L69 · architecture "keeps the original inputs": https://github.com/Sinity/polylogue/blob/9638d85c6978ea9c52da910e72889d333383496d/docs/architecture.md#L28-L34 | `store.rs` `items` L16–44; L0 only | `02` |
| 3.2 Identity + title source | Session row: https://github.com/Sinity/polylogue/blob/9638d85c6978ea9c52da910e72889d333383496d/crates/store/src/schema/index/session.sql#L7-L16 · `Title` / `TitleSource`: https://github.com/Sinity/polylogue/blob/9638d85c6978ea9c52da910e72889d333383496d/crates/model/src/session.rs#L24-L54 | `items.id`, `title_edited_by_user`, `origin` in `store.rs` L16–29 | `02` |
| 3.3 STRICT + rebuildable derived tables | Parse state: https://github.com/Sinity/polylogue/blob/9638d85c6978ea9c52da910e72889d333383496d/crates/store/src/schema/index/parse.sql#L8-L36 · FTS files: https://github.com/Sinity/polylogue/blob/9638d85c6978ea9c52da910e72889d333383496d/crates/store/src/schema/search.sql#L18-L21 · OpenMem migrations: https://github.com/arunrajiah/openmem/blob/2008831492524c2dd82c65d154646c95a0cf3ca3/packages/companion/src/db/migrations.ts#L1-L12 | `store.rs` `migrate` L67–80, storage version `2` | `02` |
| 3.4 Arkitype `02` must match rows | (Orbiter-only) | `store.rs` L1–44 vs `.arkitype/02-database.md` L10–16 (still the JSON blob) | `02` |

### 4. Hybrid search (ContextVolt)

| Idea | Upstream (pinned) | Orbiter today | Arkitype layer |
| --- | --- | --- | --- |
| 4.1 FTS5 + BM25, standalone table | FTS create + rationale: https://github.com/Rithvickkr/ContextVolt/blob/af22930c523d8465fce41019421efd4defc3bf35/backend/database.py#L235-L275 · BM25 query: https://github.com/Rithvickkr/ContextVolt/blob/af22930c523d8465fce41019421efd4defc3bf35/backend/database.py#L751-L788 · Kept token AND: https://github.com/egroup-labs/kept/blob/c81d59f956fad8579f9b937ea01fb7cef2b2f2a1/app/src-tauri/src/db.rs#L26-L33 | No `items_fts`. Substring in `index.rs` L213–232. Voice trait expects FTS later: `voice/intent.rs` L19–24 | `02`, `03` |
| 4.2 Entity index | Table: https://github.com/Rithvickkr/ContextVolt/blob/af22930c523d8465fce41019421efd4defc3bf35/backend/database.py#L363-L383 · extractor: https://github.com/Rithvickkr/ContextVolt/blob/af22930c523d8465fce41019421efd4defc3bf35/backend/entity_extractor.py#L1-L31 and L66–81 · lookup: https://github.com/Rithvickkr/ContextVolt/blob/af22930c523d8465fce41019421efd4defc3bf35/backend/database.py#L1080-L1120 | none | `02` |
| 4.3 sqlite-vec | Load + `vec0`: https://github.com/Rithvickkr/ContextVolt/blob/af22930c523d8465fce41019421efd4defc3bf35/backend/database.py#L97-L122 · semantic search: https://github.com/Rithvickkr/ContextVolt/blob/af22930c523d8465fce41019421efd4defc3bf35/backend/database.py#L1127-L1148 | none; rusqlite bundled, no vec extension in `Cargo.toml` | `01` deps, `02` |
| 4.4 RRF | https://github.com/Rithvickkr/ContextVolt/blob/af22930c523d8465fce41019421efd4defc3bf35/backend/main.py#L1566-L1581 · hybrid retrieve: https://github.com/Rithvickkr/ContextVolt/blob/af22930c523d8465fce41019421efd4defc3bf35/backend/main.py#L1689-L1721 | none | `03` |

### 5. Desktop and localhost bridge (Kept)

| Idea | Upstream (pinned) | Orbiter today | Arkitype layer |
| --- | --- | --- | --- |
| 5.1 Tauri 2 + loopback bind | Tauri 2: https://github.com/egroup-labs/kept/blob/c81d59f956fad8579f9b937ea01fb7cef2b2f2a1/app/src-tauri/Cargo.toml#L16-L21 · bind: https://github.com/egroup-labs/kept/blob/c81d59f956fad8579f9b937ea01fb7cef2b2f2a1/app/src-tauri/src/server.rs#L657-L693 | `src-tauri/tauri.conf.json`; companion bind `service.rs` L26–28 | `01` |
| 5.2 Bearer on ingest | https://github.com/egroup-labs/kept/blob/c81d59f956fad8579f9b937ea01fb7cef2b2f2a1/app/src-tauri/src/server.rs#L29-L45 | `service.rs` `authorized` / `token_matches` L985–1008 | `03` |
| 5.3 Connect page / extensions URL | UA → extensions URL: https://github.com/egroup-labs/kept/blob/c81d59f956fad8579f9b937ea01fb7cef2b2f2a1/app/src-tauri/src/server.rs#L56-L75 · connect page **embeds token** (do not copy): https://github.com/egroup-labs/kept/blob/c81d59f956fad8579f9b937ea01fb7cef2b2f2a1/app/src-tauri/src/server.rs#L77-L101 | `install_page.rs`; `GET /` | `03`, `04` |
| 5.4 Headless companion | Kept CLI daemon: https://github.com/egroup-labs/kept/blob/c81d59f956fad8579f9b937ea01fb7cef2b2f2a1/cli/src/cli.rs#L28-L34 | `orbiter mcp` only | `01`, `03` |
| CORS counter-example | Kept `AllowOrigin::any`: https://github.com/egroup-labs/kept/blob/c81d59f956fad8579f9b937ea01fb7cef2b2f2a1/app/src-tauri/src/server.rs#L666-L669 · OpenMem `origin: true`: https://github.com/arunrajiah/openmem/blob/2008831492524c2dd82c65d154646c95a0cf3ca3/packages/companion/src/server.ts#L29-L31 | Orbiter refuses web origins even with the token | `03` caller_classification |

### 6. MV3 capture and encryption (OpenMem)

| Idea | Upstream (pinned) | Orbiter today | Arkitype layer |
| --- | --- | --- | --- |
| 6.1 MV3 manifests | Chrome: https://github.com/arunrajiah/openmem/blob/2008831492524c2dd82c65d154646c95a0cf3ca3/packages/extension/manifest.json#L1-L66 · Firefox manifest exists beside it | `browser-extension/manifest.json` L1–51 | `01` browser_extension, `04` popup |
| 6.2 Pipeline shape (not L1 bodies) | Background POST: https://github.com/arunrajiah/openmem/blob/2008831492524c2dd82c65d154646c95a0cf3ca3/packages/extension/src/background/service-worker.ts#L1-L38 | Link `background/import.js`, `POST /chats` | `03` scanners |
| 6.3 AES-256-GCM at rest | https://github.com/arunrajiah/openmem/blob/2008831492524c2dd82c65d154646c95a0cf3ca3/packages/companion/src/lib/crypto.ts#L1-L70 · encrypt on write: https://github.com/arunrajiah/openmem/blob/2008831492524c2dd82c65d154646c95a0cf3ca3/packages/companion/src/db/repo.ts#L53-L78 · FTS from plaintext after dropping auto triggers: https://github.com/arunrajiah/openmem/blob/2008831492524c2dd82c65d154646c95a0cf3ca3/packages/companion/src/db/migrations.ts#L86-L98 and repo FTS helpers L73–87 | SQLite file is plaintext; model keys already in the OS keychain (`model_clients.rs`) | `02` when L1/sync lands |
| 6.4 Append-only migrations | https://github.com/arunrajiah/openmem/blob/2008831492524c2dd82c65d154646c95a0cf3ca3/packages/companion/src/db/migrations.ts#L1-L12 and L102-L123 | `store.rs` one-way migrate | `02` |

OpenMem init schema (conversation/message/raw_payload/FTS) is L1-shaped:
https://github.com/arunrajiah/openmem/blob/2008831492524c2dd82c65d154646c95a0cf3ca3/packages/companion/src/db/migrations.ts#L14-L82
— study for v0.6, do not land in Phase 1.

### 7. Web-chat adapters (hstry)

| Idea | Upstream (pinned) | Orbiter today | Arkitype layer |
| --- | --- | --- | --- |
| 7.1 Adapter trait | https://github.com/byteowlz/hstry/blob/0a780c01ee8b93741ee220a65a5c15c7ebd12da0/adapters/types/index.ts#L216-L245 | Live scanners in `browser-extension/providers/*.js`; no export-file trait | `03` |
| 7.2 ChatGPT web/export | chatgpt-web: https://github.com/byteowlz/hstry/blob/0a780c01ee8b93741ee220a65a5c15c7ebd12da0/adapters/chatgpt-web/adapter.ts#L1-L25 · chatgpt export: https://github.com/byteowlz/hstry/blob/0a780c01ee8b93741ee220a65a5c15c7ebd12da0/adapters/chatgpt/adapter.ts#L1-L15 · teams: https://github.com/byteowlz/hstry/blob/0a780c01ee8b93741ee220a65a5c15c7ebd12da0/adapters/chatgpt-teams/adapter.ts#L1-L16 | Link `providers/chatgpt.js` (live list, L0) | `03` |
| 7.2 Claude web export | https://github.com/byteowlz/hstry/blob/0a780c01ee8b93741ee220a65a5c15c7ebd12da0/adapters/claude-web/adapter.ts#L1-L40 | Link `providers/claude.js` | `03` |
| 7.2 Gemini export | https://github.com/byteowlz/hstry/blob/0a780c01ee8b93741ee220a65a5c15c7ebd12da0/adapters/gemini/adapter.ts#L1-L35 | Link `providers/gemini.js` | `03` |
| 7.3 Canonical conversation | https://github.com/byteowlz/hstry/blob/0a780c01ee8b93741ee220a65a5c15c7ebd12da0/adapters/types/index.ts#L24-L64 | L0 `Item` in store / workspace JSON assembled from rows | `02` |
| Skip: Grok Build parser | https://github.com/byteowlz/hstry/blob/0a780c01ee8b93741ee220a65a5c15c7ebd12da0/adapters/grok/adapter.ts#L1-L16 (`~/.grok/sessions`, coding agent) | Orbiter Grok is the **web** provider `grok.com` | — |

### 8. Archive handling (ThreadShelf)

| Idea | Upstream (pinned) | Orbiter today | Arkitype layer |
| --- | --- | --- | --- |
| 8.1 ZIP / folder ingest | Skip list + walk: https://github.com/ChrystianSchutz/ThreadShelf/blob/7b8adc39b2f7db3de5e6f6abb1a23385febc7432/src/ingest.ts#L20-L76 · ZIP assets, no path traversal: https://github.com/ChrystianSchutz/ThreadShelf/blob/7b8adc39b2f7db3de5e6f6abb1a23385febc7432/src/archive-zip.ts#L1-L42 | No export ZIP import; Link live import only | `03` when `#62` archive lands |
| 8.2 Provider detect | https://github.com/ChrystianSchutz/ThreadShelf/blob/7b8adc39b2f7db3de5e6f6abb1a23385febc7432/src/parser.ts#L160-L168 | Provider comes from the live scanner, not from an export file | `03` |
| 8.3 Portable backup | https://github.com/ChrystianSchutz/ThreadShelf/blob/7b8adc39b2f7db3de5e6f6abb1a23385febc7432/src/portable-backup.ts#L11-L31 · source ids: https://github.com/ChrystianSchutz/ThreadShelf/blob/7b8adc39b2f7db3de5e6f6abb1a23385febc7432/src/archive-source.ts#L1-L9 | `export_backup` Tauri command | `03`, `04` Sync section |
| 8.4 MCP over archive | https://github.com/ChrystianSchutz/ThreadShelf/blob/7b8adc39b2f7db3de5e6f6abb1a23385febc7432/mcp/server.ts#L33-L55 · `read_thread` is backlog item 1.7, not a skip | Phase 1 allowlist stays L0; v0.6 L1 may add gated `read_thread` | `03` |

---

## Side-by-side: where each idea lands in Orbiter

| Subsystem | Current Orbiter files | Arkitype files the PRD must update |
| --- | --- | --- |
| MCP | `src-tauri/src/mcp.rs`, `service.rs` (`/mcp`), `claude_desktop.rs`, `index.rs`, `main.rs` (`mcp` argv) | `01` (MCP on companion ports), `03` (tools, transports, allowlist) |
| Local API | `service.rs` companion; `workspace_api.rs` app API | `01` both port ranges; `03` routes including `/search`, `/apps`, `/renames*` |
| CLI / TUI | `main.rs` `mcp` only | `01` commands; `03` operation table; `04` only if a TUI is user-visible |
| SQLite model | `store.rs`, `index.rs` (`item_tags`), `service.rs` (`service`, `paired`), `source_browser.rs` | `02` rewrite of "current schema" |
| Search | `index.rs` substring; `voice/intent.rs` `SearchIndex` | `02` FTS; `03` search; `04` Find |
| Desktop bridge | `service.rs`, `install_page.rs`, `browser-extension/` | `01`, `03`, `04` |
| MV3 extension | `browser-extension/manifest.json`, `providers/`, `background/` | `01`, `03` scanners, `04` popup |
| Encryption | none for the workspace file | `02` open decision until L1/sync |
| Export adapters | none | `03` new import path, still L0 first |
| Archive ZIP | none | `03` / `#62` |

---

## `.arkitype/` regenerability audit

Test from `.arkitype/README.md`: hand `00`–`04` to a build agent with no checkout and it
rebuilds Orbiter. Audited against `dev` `977ae7e` on 2026-12-21. **This PR does not edit
those five files.** The next Arkitype pass must.

Wave W7 here means the December 2026 voice / assist / principles wave already merged to
`dev` (PRs `#238`–`#260` and neighbours), plus earlier landings that `00`–`04` never
absorbed.

### `00-arkitype.md`

| Gap | Code / tree | Why regenerability fails |
| --- | --- | --- |
| Product name still `Orbit` | `tauri.conf.json` `productName`: `Orbiter`; extension name `Orbiter Link` | A rebuild would ship the old name. |
| `version: 0.1.0` | `tauri.conf.json` / `Cargo.toml` `0.3.0-alpha.6.dev`; extension `0.3.5` | Wrong version in installers and About. |
| `max_body_bytes: 262144` | `service.rs` `MAX_BODY` is 1 MiB (comment: 256 KiB rejected a 6 000-chat sweep) | Import sweep would be specified too small. |
| `workspace_limit_bytes: 2000000` | Row store; workspace API body limit 16 MiB (`workspace_api.rs` L20–22) | Rebuild would restore the blob ceiling. |
| Window `minimum: 330×430` | `tauri.conf.json` `minWidth` 300, `minHeight` 180 | Native min size would not match. |
| SITE PROFILE still the only product file | W7 voice/PTT chords are partly listed (`push_to_talk`) | OK as far as it goes; OS capability names are not in `00`. |

### `01-infrastructure.md`

| Gap | Code / tree | Why regenerability fails |
| --- | --- | --- |
| HTTP line omits MCP, search, install page, rename queue | `service.rs` routes L637–651 | Companion would be rebuilt write-only. |
| Crates missing: `reqwest`, `keyring`, `tokio`, Windows `cpal` | `src-tauri/Cargo.toml` | Model clients and WASAPI would not compile from `01`. |
| `full_check` omits `cargo deny` | `CLAUDE.md` checks include `cargo deny` | CI/docs drift. |
| `os/` platform modules, `voice/`, `ptt.rs`, `session.rs`, `model_clients.rs` | present under `src-tauri/src/` | Runtime shape is larger than `01` describes. |
| MCP stdio binary mode | `main.rs` exits before Tauri | A rebuild might always open the window. |

### `02-database.md`

| Gap | Code / tree | Why regenerability fails |
| --- | --- | --- |
| **Current schema is still one JSON row** | `store.rs` L1–44: `items`, `tombstones`, `settings`; migrate to storage `2` | Largest break. `#6` landed; `02` still lists `per-item-rows` as an open decision. |
| `item_tags` missing | `index.rs` L11–16 | MCP tags would vanish. |
| `paired.kind`, `paired.last_seen` missing | `service.rs` paired migrations | Connect UI could not be rebuilt. |
| `source_browsers` missing | `source_browser.rs`; `03` mentions the table, `02` does not | Find rows could not show the source browser. |
| `#211` FTS described as future | still true — FTS is not built | Keep as intended, but L0 columns must be named against `items`, not the blob. |
| Validation-on-read still written against the JSON document | `store.rs` sanitizes rows | Wrong load path. |

### `03-software.md`

| Gap | Code / tree | Why regenerability fails |
| --- | --- | --- |
| Native commands omit `workspace_port`, `index_status`, `rename_browser`, `set_all_search_open`, `update_manifest::fetch_update_manifest` | `main.rs` invoke handler L1120 | Window IPC would be incomplete. |
| `capabilities` return shape is stale | `main.rs` `Capabilities` L39–56 (`os`, `arch`, `session`, `desktop`, `tray`, terminals, …) | W7-0.5 capability report (`os/mod.rs`) is a second, richer table and is not in `03` at all. |
| Companion routes omit `GET /`, `GET /search`, `GET /apps`, `/mcp`, `/renames*` | `service.rs` L637–651 | `#10` read route and `#74` MCP already shipped. `open_decisions.read-endpoint` is stale. |
| MCP tools, banned keys, protocol versions, stdio vs HTTP | `mcp.rs` | Core W-previous landing, absent from `03`. |
| `MAX_BODY` 1 MiB | `service.rs` L31–35 | Same as `00`. |
| W7-0.5 `os/` traits, fakes, kill switch | `os/mod.rs`, `os/fake.rs`, platform modules | Not specified. |
| W7-1.1 Windows AudioIn / WASAPI / `os/pcm.rs` | `os/windows/audio.rs`, `wasapi.rs`, `pcm.rs` | Not specified. |
| W7-1.2 push-to-talk implementation | `ptt.rs`, `os/windows/hotkey.rs` | Commands exist in `03`; the hotkey/register/release behaviour lives in `ptt.rs` and is only sketched. |
| W7-1.4a fixed-phrase voice search | `voice/intent.rs`, `voice/mod.rs` | Grammar, `SearchIndex`, unresolved vs model route — absent. |
| W7-1.11 model clients + OpenRouter | `model_clients.rs` | Commands are listed; CLI flags, keychain accounts, no-fallback, timeout/cancel are not specified enough to rebuild. |
| Session controller | `session.rs` | Absent. |
| Assist module | `assist/mod.rs` | Absent. |
| `mirror-not-archive` vs tombstones | `store.rs` has tombstones; `03` still says tombstones were ruled out | Decision text and schema disagree. The next pass must say which is true on `dev`. |

### `04-interface.md`

| Gap | Code / tree | Why regenerability fails |
| --- | --- | --- |
| Preferences Behavior omits Push to talk | `src/Preferences.tsx` L328–336; `preference-groups.mjs` `push-to-talk` | Shortcut is in `04` window.shortcuts; the settings controls are not. |
| Find on All / summon second-press | `main.rs` `SummonState`, `set_all_search_open` | Not in `04`. |
| Voice search UI | grammar exists; issue notes the UI caller is still W7-1.x | Record as unbuilt rather than inventing a view. |
| About / NOTICE already mentioned | `04` About note | OK. |

### W7 items already partly captured

- Principle 2 L0/L1/L2 note in `02`.
- Optional accounts/sync pointer in `00` constellation and `01` remote-mode.
- `mcp_link`, `push_to_talk_settings`, `model_*` commands in `03`.
- `push_to_talk` shortcut in `00` and `04`.
- Source-browser fields on pair/save in `03`.

### What the next Arkitype pass should do (order)

1. Rewrite `02` current schema from `store.rs` + `index.rs` + `service.rs` + `source_browser.rs`. Close or rewrite the `per-item-rows` open decision.
2. Bring `03` companion routes, MCP, workspace API, and the missing Tauri commands up to `dev`.
3. Add W7 `os/`, AudioIn, PTT implementation, voice grammar, session, model-client behaviour to `03` (and `01` for crates/`os` layout).
4. Align `00` name, version, body limits, window minima with `tauri.conf.json` and `service.rs`.
5. Add PTT settings and Find-on-All summon behaviour to `04`.
6. Only then fold the idea queue in this folder into `00`–`04` as **intended** work, marked unbuilt, so regenerating today's app does not invent FTS, sqlite-vec, or L1 capture.

Until that pass, `00`–`04` cannot regenerate the app on `dev`.
