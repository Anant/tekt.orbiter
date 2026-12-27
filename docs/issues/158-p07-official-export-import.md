# P-7 — Import the providers' official data exports — titles, ids and dates only

- **GitHub Issue:** not filed yet. Proposed by [#158](https://github.com/Anant/tekt.orbiter/issues/158) (P-7); awaiting Rahul's triage
- **Labels (suggested):** `execute`, `enhancement`
- **Track:** new Track K: `src-tauri/src/export_import.rs` (new) or `browser-extension/export-import.js` (new)
- **Dependencies:** P-1 for artifacts/bots; none for threads/projects
- **Related:** #96, #9, P-4, #62
- **Planning:** [`docs/planning/158-phase1-parity-roadmap.md`](../planning/158-phase1-parity-roadmap.md), [`158-phase2-landscape-and-specs.md`](../planning/158-phase2-landscape-and-specs.md)

## Goal

A second, endpoint-independent source of truth: read the ZIP/JSON a provider emails the user and index what
is in it — threads, projects, (for ChatGPT/Claude) artifact names — while the parser discards every body.

## Inputs (from Phase 2)

| Provider | File | Index fields |
| --- | --- | --- |
| ChatGPT | `conversations.json` (2026 split format too) | `id`, `title`, `create_time`, `update_time`, `gizmo_id`; canvas `metadata.canvas{textdoc_id,title,textdoc_type}` |
| Claude | `conversations-000.zip`, `projects-000.zip` | `uuid`, `name`, dates, project uuid; artifact `tool_use input.{id,title,type}` |
| Grok | `prod-grok-backend.json` | `conversation{conversation_id, title, create_time}` |
| Gemini | Takeout "Gemini Apps" activity (HTML) | **feasibility only** — no stable conversation id known |

Prior art: convoviz (MIT), openwebui-importer (MIT), claude-to-sqlite (Apache-2.0).

## Design constraints

- Streamed parse; message `content`/`text`/`parts` are skipped by the reader, never materialised into the index,
  logs, or the import report (field names only). A unit test feeds a fixture containing a sentinel string and
  asserts it appears nowhere in the output or the report.
- Ids map to the same stored ids as the live scanners (`chatgpt-<id>`, `claude-<uuid>` …) so live and export
  imports merge, not duplicate.
- An export never deletes anything (it is a snapshot); it only adds or fills gaps and reports
  "in export, not in live list" counts for #96.

## Rules out

- Keeping the uploaded archive after the import. It is read and released.
- Uploading the archive anywhere (principle 3).

## Acceptance Criteria

- [ ] ChatGPT, Claude, Grok exports import; re-running is idempotent.
- [ ] Sentinel test passes; report contains counts and field names only.
- [ ] Completeness line: "live list N, export M, missing from live K".

## Test Plan

`cargo test` / `pnpm test` with synthetic export fixtures.
