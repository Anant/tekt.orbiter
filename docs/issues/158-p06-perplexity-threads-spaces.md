# P-6 — Perplexity: import threads and Spaces (refreshes #19)

- **GitHub Issue:** not filed yet. Proposed by [#158](https://github.com/Anant/tekt.orbiter/issues/158) (P-6); awaiting Rahul's triage
- **Labels (suggested):** `execute` after a signed-in check
- **Track:** Track B
- **Dependencies:** P-2/P-3 recommended; host permission for `www.perplexity.ai` in `manifest.json` (Track F gate)
- **Related:** #19, #90
- **Planning:** [`docs/planning/158-phase1-parity-roadmap.md`](../planning/158-phase1-parity-roadmap.md), [`158-phase2-landscape-and-specs.md`](../planning/158-phase2-landscape-and-specs.md)

## Goal

Bring Perplexity to the same bar as the other providers: threads, Spaces (as projects), and later assets (P-4).

## Current State

#19: launch only. `.knowledge/provider.web.endpoints.md` says "no list endpoint observed".

## Documented endpoints (Phase 2, MIT sources — deplexity, OwnYourChat)

| Purpose | Request | Body-free? |
| --- | --- | --- |
| Threads | `POST /rest/thread/list_ask_threads?version=…&source=default` | list rows — verify fields |
| Spaces | `GET /rest/spaces`; `GET /rest/collections/get_collection?collection_slug=` | names/ids — skip `instructions` |
| Space files | `/rest/collections/{uuid}/project_files/tree?path=` | names only (P-4) |
| Assets | `/rest/assets/search` | names only (P-4) |
| **Not called** | `GET /rest/thread/{uuid}` | carries answers (T2) |

Cloudflare binds `cf_clearance` to the browser TLS fingerprint: requests must run **in the page** (the same
in-page retry path Gemini/Copilot use), not from the extension's background fetch.

## Acceptance Criteria

- [ ] Signed-in trace confirms paths, the `version` value, paging, and row field names; recorded as `observed`.
- [ ] Threads stored as `perplexity-<uuid>`, Spaces as projects, threads filed under their Space.
- [ ] Import twice → 0 duplicates. Report degrades loudly on Cloudflare challenge pages (HTML instead of JSON).
- [ ] `perplexity` appears in `LaunchId`, provider marks, Find filter, MCP provider enum.

## Test Plan

Fixtures + `pnpm test`; the signed-in checklist row in P-3.
