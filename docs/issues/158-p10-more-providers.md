# P-10 — More providers: feasibility table and launch support

- **GitHub Issue:** not filed yet. Proposed by [#158](https://github.com/Anant/tekt.orbiter/issues/158) (P-10); awaiting Rahul's triage
- **Labels (suggested):** `clarify`
- **Track:** Track B (scanners) / launcher (`src/providers.mjs`, `src-tauri/src/providers.rs`)
- **Dependencies:** P-2, P-3
- **Related:** #19, AI Chat Keeper / ContextWizard provider lists
- **Planning:** [`docs/planning/158-phase1-parity-roadmap.md`](../planning/158-phase1-parity-roadmap.md), [`158-phase2-landscape-and-specs.md`](../planning/158-phase2-landscape-and-specs.md)

## Goal

Decide which additional providers Orbiter should launch and, later, index — based on evidence, not guesses.

## Candidates (from the reference products and Phase 2)

| Provider | Launch | List endpoint knowledge | Licence-safe source |
| --- | --- | --- | --- |
| DeepSeek | easy | `chat.deepseek.com/api/v0/…` second-hand only | none read |
| Mistral Le Chat | easy | none public | ACE (AGPL, DOM) only |
| Meta AI | easy | none public | ACE (AGPL, DOM) only |
| Kimi, Qwen | easy | none public | — |
| Poe, HuggingChat | easy | not researched | — |

## Proposal

1. Launch-only support for any provider is cheap: add to `LaunchId`, provider marks, Settings toggles.
2. Import only after a signed-in trace records a list endpoint in `.knowledge/provider.web.endpoints.md`.
   Until then the P-2 manifest says `unsupported: no list endpoint observed`.

## Rules out

- DOM scraping of chat lists as an import path (fragile; and the main open-source DOM source is AGPL).

## Acceptance Criteria

- [ ] Rahul picks the launch set; each lands with a mark and a toggle.
- [ ] Per provider, an `observed` list endpoint or an explicit `unsupported` manifest entry.
