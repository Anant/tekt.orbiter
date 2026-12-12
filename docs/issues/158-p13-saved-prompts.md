# P-13 — Saved prompts and handoff templates (the person's own text)

- **GitHub Issue:** not filed yet. Proposed by [#158](https://github.com/Anant/tekt.orbiter/issues/158) (P-13); awaiting Rahul's triage
- **Labels (suggested):** `clarify`
- **Track:** Track L
- **Dependencies:** #11
- **Related:** P-9, P-8, ContextWizard templates
- **Planning:** [`docs/planning/158-phase1-parity-roadmap.md`](../planning/158-phase1-parity-roadmap.md), [`158-phase2-landscape-and-specs.md`](../planning/158-phase2-landscape-and-specs.md)

## Goal

Let the person keep reusable prompts and handoff templates in Orbiter and prime any provider with them.

## Decision needed

These are the person's own words, like `note` — not provider content — so principle 2 allows them. Confirm:
stored locally; synced only with the rest of the index; never sent anywhere else; never submitted (principle 5).

## Acceptance Criteria

- [ ] Decision recorded.
- [ ] CRUD in Settings; "Prime with…" in New chat and row menus; variables `{title} {url} {provider} {note}`.
