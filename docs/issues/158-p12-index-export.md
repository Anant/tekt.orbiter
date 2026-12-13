# P-12 — Export and restore the index (titles, links, notes)

- **GitHub Issue:** not filed yet. Proposed by [#158](https://github.com/Anant/tekt.orbiter/issues/158) (P-12); awaiting Rahul's triage
- **Labels (suggested):** `execute`
- **Track:** new Track K: `src-tauri/src/export.rs` (new), Settings button
- **Dependencies:** none (fields grow with P-1)
- **Related:** #73, #52, #62
- **Planning:** [`docs/planning/158-phase1-parity-roadmap.md`](../planning/158-phase1-parity-roadmap.md), [`158-phase2-landscape-and-specs.md`](../planning/158-phase2-landscape-and-specs.md)

## Goal

Every reference product exports; Orbiter's index has no portable file besides the S3 push (#73). Add export to
Markdown, JSON, CSV and Netscape bookmarks HTML, and restore from Orbiter's JSON.

## Scope

T0 only: title, provider, kind, link, dates, parent, account, tags, note, pinned. Content export waits on #62.

## Acceptance Criteria

- [ ] Settings → Export offers the four formats; MCP gains `index_export` (no banned keys).
- [ ] Restore merges by id and keeps rows it does not mention (principle 7).
- [ ] Round-trip test: export → restore into an empty store → identical rows.
