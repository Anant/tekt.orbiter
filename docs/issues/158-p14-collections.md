# P-14 — Cross-provider collections

- **GitHub Issue:** not filed yet. Proposed by [#158](https://github.com/Anant/tekt.orbiter/issues/158) (P-14); awaiting Rahul's triage
- **Labels (suggested):** `clarify`
- **Track:** Track I/J (storage) + Track A (Find UI)
- **Dependencies:** P-1
- **Related:** #34 (virtual projects by name), #55, ContextWizard workspaces
- **Planning:** [`docs/planning/158-phase1-parity-roadmap.md`](../planning/158-phase1-parity-roadmap.md), [`158-phase2-landscape-and-specs.md`](../planning/158-phase2-landscape-and-specs.md)

## Goal

A person-made group that mixes threads, projects, bots and artifacts from any provider ("everything about the
Q1 launch"), distinct from provider projects and from #34's same-name virtual projects.

## Decision needed

Overlap with #34 and with `folder`: one concept or two? Proposed: `folder` becomes a many-to-many collection
membership; #34 stays an automatic view.

## Acceptance Criteria

- [ ] Decision recorded; schema in P-1 updated.
- [ ] Add to / remove from collection in Find; a collection filter; MCP `index_list collection=`.
