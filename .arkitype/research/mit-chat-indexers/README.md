# MIT chat-indexer research dossier

Verified, code-pinned notes for the later Arkitype PRD. This folder does **not** rewrite
`.arkitype/00-arkitype.md`–`04-interface.md`, does **not** change app source, and does **not**
vendor the upstream trees. Clones lived only in `/tmp/mit-chat-indexers/` while this dossier
was written.

- Notion task: [Consolidated Plan & Arkitype PRD: Adopt MIT Chat Indexer Patterns](https://app.notion.com/p/43d02ca7ee938131b51de12d53adaeee)
- Orbiter pin: `dev` at `977ae7e58a28a80601e2f6fe7300c4ca2ff3b56b` (2026-12-20)
- Inspection date: 2026-12-21
- Companion files: [idea-queue.md](idea-queue.md), [code-map.md](code-map.md)

The next pass authors one consolidated Plan + Arkitype PRD and then updates `00`–`04` so the
app stays regenerable. This pass only records what the six MIT trees actually contain.

## How the pins were checked

Each repository was shallow-cloned (`git clone --depth 1`) into `/tmp/mit-chat-indexers/`.
HEAD SHA, commit subject, and the root `LICENSE` file were read from that clone. Every
permalink in `code-map.md` uses that full SHA.

Licence rule used here: the root `LICENSE` must be the MIT grant (permission notice +
as-is disclaimer). A second licence file, if present, is recorded even when it is not MIT.

## The six repositories

| Repo | HEAD SHA | Verified licence | Borrow | Skip |
| --- | --- | --- | --- | --- |
| [egroup-labs/kept](https://github.com/egroup-labs/kept) | `c81d59f956fad8579f9b937ea01fb7cef2b2f2a1` | MIT, Copyright (c) 2026 E-Group Labs. Root `LICENSE` only. | Tauri 2 desktop shell; loopback HTTP bridge with `Authorization: Bearer`; pairing/connect page that names the browser's extensions URL; SQLite WAL store; stdio MCP over the local vault; headless CLI (`daemon` / `status` / `list` / `search`). | Message-body ingest and Markdown vault of full chats (L1, deferred). Knowledge-graph / digest / agent-chat that call a model. `AllowOrigin::any()` CORS. Unauthenticated `/connect` that embeds the token in HTML. `/api/assets` with no auth. Coding-manager UI. |
| [Rithvickkr/ContextVolt](https://github.com/Rithvickkr/ContextVolt) | `af22930c523d8465fce41019421efd4defc3bf35` | Root `LICENSE` is MIT, Copyright (c) 2026 Rithvickkr. **`installer/LICENSE.txt` is not MIT** (no-redistribute installer EULA). Do not copy installer text or treat the installer as MIT. | SQLite FTS5 + BM25 keyword search; standalone FTS table (not external-content); `sqlite-vec` `vec0` tables; heuristic entity index for identifier-shaped tokens; Reciprocal Rank Fusion of keyword + vector hits; stdio MCP plus Streamable HTTP `/mcp` with a bearer token; read-only MCP tools (`search_vault`, `list_recent_contexts`, `vault_stats`, …). | Ask-Vault / Ollama summarisation (model calls). Storing `original_chat` bodies. MCP tools that return original chat text. Cloudflare tunnel. Browser interceptor that captures full chats. Installer EULA. |
| [Sinity/polylogue](https://github.com/Sinity/polylogue) | `9638d85c6978ea9c52da910e72889d333383496d` | MIT, Copyright (c) 2025 Sinity. `Cargo.toml` `license = "MIT"`. | Canonical split: keep original input bytes; parse into a derived index; session identity `origin:native_id`; title + `title_source`; provenance / parser version / commit numbers; STRICT tables; append-only schema additions; derived search files that can be rebuilt. One operation table driving CLI, HTTP and MCP. | Coding-agent session capture (Claude Code, Codex, Gemini CLI, hooks). Message / block / tool-call tables until L1 is opted in. `polylogue_act` (send / interrupt / embed). Web UI. Sinex primary mode. |
| [arunrajiah/openmem](https://github.com/arunrajiah/openmem) | `2008831492524c2dd82c65d154646c95a0cf3ca3` | MIT, Copyright (c) 2026 OpenMem contributors. Root `package.json` `"license": "MIT"`. | MV3 extension with a Chrome service worker and a separate Firefox manifest; per-provider content scripts; companion on `127.0.0.1`; append-only SQLite migrations; AES-256-GCM at rest with a key file mode `0600`; FTS fed with plaintext while ciphertext sits in the row; content-hash dedup before encryption. | Live capture of request/reply text (L1). Unauthenticated `POST /ingest` and `cors: { origin: true }`. MAIN-world page hooks that read chat bodies. Default-on capture of every turn. |
| [byteowlz/hstry](https://github.com/byteowlz/hstry) | `0a780c01ee8b93741ee220a65a5c15c7ebd12da0` | MIT, Copyright (c) 2025 byteowlz. Root `Cargo.toml` `license = "MIT"`. | Web-chat **adapter interface only**: `info` / `detect` / `parse` (+ optional `parseStream`, `parseSince`, `export`); canonical `Conversation` / `Message` / `CanonPart`; adapters `chatgpt`, `chatgpt-web`, `chatgpt-teams`, `claude-web`, `gemini`, `openwebui`, `lmstudio`, `jan`. CLI / TUI / MCP / API as separate crates over one core. Token-authenticated loopback ingest (`hstry-api`). | Coding-agent parsers: `claude-code`, `codex`, `cursor`, `aider`, `pi`, `gemini-cli`, `grok` (Grok Build under `~/.grok/sessions`), `github-copilot`, `opencode`, and the rest of the harness set. Playwright `hstry web` automation. Session `resume` into a coding agent. Message-body search until L1. |
| [ChrystianSchutz/ThreadShelf](https://github.com/ChrystianSchutz/ThreadShelf) | `7b8adc39b2f7db3de5e6f6abb1a23385febc7432` | MIT, Copyright (c) 2026 Chrystian Schutz. Root `package.json` `"license": "MIT"`. | Chat-history **archive handling**: ZIP ingest with skipped sidecar files; provider detection from export shape; prefer `.json` over a same-stem sibling; content-addressed assets; portable gzip backup with a size cap and SHA-256 source ids; ingest CLI (`--watch`, `--clear`). Loopback local API as a secondary pattern. MCP `read_thread` (`mcp/server.ts`) is a **v0.6 / opt-in L1 backlog** item: after the user consents to L1 message-body storage, MCP clients can search chats and then read the matching thread transcript, gated by the MCP allowlist. | The React UI (`client/`). Semantic embeddings and LanceDB. Local GGUF / OpenRouter generation. Obsidian vault tools. Codex / Claude Code live session watch. |

## What Orbiter already has (so the PRD does not re-invent it)

On this `dev` pin Orbiter already:

- Binds the companion to `127.0.0.1` on ports `41479–41483`, pairing token, extension-or-headless callers (`src-tauri/src/service.rs`).
- Speaks MCP on stdio (`orbit mcp` / `orbiter mcp`) and `POST /mcp` on the companion port (`src-tauri/src/mcp.rs`). Tools today: `index_list`, `index_search`, `propose_renames` / `queue_renames`, `rename_status`, `item_tag`. Results are an L0 allowlist.
- Stores the workspace as per-item SQLite rows (`src-tauri/src/store.rs` schema version `2`), with tombstones, settings, and `item_tags`. Search is still substring over titles, notes, URLs, providers and tags (`src-tauri/src/index.rs`). `#211` FTS5 is specified in `.knowledge/content.indexing.md` and is **not** built.
- Indexes L0 only. Message bodies stay forbidden until v0.6 opt-in L1/L2 (principle 2).
- Ships Orbiter Link as an MV3 extension that catalogs titles and links, never message content (`browser-extension/manifest.json`).

## Attribution if code is later copied

Orbiter is BSL 1.1. MIT reuse needs the upstream copyright notice and permission notice in
`NOTICE` and `THIRD_PARTY_LICENSES/`, and About must name the copied work. Ideas without
copied code do not need those texts (`.knowledge/third-party.licences.md`). ContextVolt's
installer EULA is not a source of reusable code.

Do not brand Orbiter with Kept, ContextVolt, Polylogue, OpenMem, hstry, or ThreadShelf.

## Out of scope for this dossier

Coding-agent session indexers; `RelayHistory`; `Omnilogue`; ThreadShelf UI; copyleft or
restricted trees `MyChatArchive`, `SyncNos`, `getAnamne`, `cass`, `bAInder`, `Vesti`.
Those stay on the backlog named in the Notion task.
