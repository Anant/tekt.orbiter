# P-4 — Index named artifacts (titles and links only)

- **GitHub Issue:** not filed yet. Proposed by [#158](https://github.com/Anant/tekt.orbiter/issues/158) (P-4); awaiting Rahul's triage
- **Labels (suggested):** `clarify` (decision D1), `enhancement`
- **Track:** Track B (scanners) after P-1
- **Dependencies:** P-1, D1 ruling; P-7 for ChatGPT/Claude coverage
- **Related:** #158, #62, principle 2
- **Planning:** [`docs/planning/158-phase1-parity-roadmap.md`](../planning/158-phase1-parity-roadmap.md), [`158-phase2-landscape-and-specs.md`](../planning/158-phase2-landscape-and-specs.md)

## Goal

Index artifacts — canvases, documents, code, generated images, apps — by **name, kind, id, link and parent**,
consistently across providers, without ever storing an artifact's body.

## Decision needed (D1)

Is an artifact's name T0 index data like a conversation title? Proposed: **yes**, when read from a list or a
row field that does not carry the body.

## What is reachable without bodies (from Phase 2)

| Provider | Body-free source | Status |
| --- | --- | --- |
| Gemini | batchexecute `jGArJ` (LIST_GEMINI_APP_ARTIFACTS) | documented (HanaokaYuzu constants, AGPL — facts only); shape unverified |
| Perplexity | `/rest/assets/search` | documented (deplexity, MIT); after P-6 |
| Grok | `latestAssetMetadata`, `mediaTypes` on the chat row already fetched | field names observed; inner shape unverified |
| ChatGPT | none known for canvas; image library candidate | **gap** — canvas title lives in `metadata.canvas.title` inside the conversation (T2) |
| Claude | none known; project knowledge file names candidate | **gap** — artifact title is `tool_use input.title` inside the conversation (T2) |
| Copilot | Pages live in M365 SharePoint Embedded | **unsupported** (different host and sign-in) |

ChatGPT and Claude artifact names come through **P-7** (official exports), parsed locally with bodies discarded.

## Rules out

- Fetching a conversation tree (`/backend-api/conversation/{id}`, `chat_conversations/{id}?tree=true`,
  `hNvQHb`, `load-responses`) to harvest artifact titles — those responses carry bodies.
- Storing artifact descriptions, prompts, or preview text.

## Acceptance Criteria

- [ ] D1 recorded in `.knowledge/orbit.principles.md` (as a consequence under principle 2) and approved.
- [ ] Gemini, Grok (and Perplexity after P-6) produce `type: 'artifact'` rows with `parent_id` set.
- [ ] Find can filter Artifacts; MCP `index_list kind=artifact` works.
- [ ] Gaps for ChatGPT/Claude/Copilot appear in the P-2 manifest with their reason.
- [ ] Each new endpoint entered in `.knowledge/provider.web.endpoints.md` with status.

## Test Plan

Fixtures per P-3; signed-in check of `jGArJ` and Grok row fields before marking `read`.
