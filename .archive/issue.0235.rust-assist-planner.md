---
issue: 235
title: "[W7-1.12b] Rust assist planner (replaces Freefall Python brain)"
state: done
opened: 2026-12-20
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/235
owner: github
arkitype: [03]
prerequisites: [issue.0207.freefall-arkitype-extract.md, issue.0209.os-traits-fakes-capabilities.md, issue.0224.text-only-model-clients.md]
---

# Rust assist planner

GitHub issue #235 (`W7-1.12b`). This file is our reading of it.

## What

- Native planner in `src-tauri/src/assist/`. A request plus permitted context becomes a
  structured proposal. The planner never executes a line.
- Vendored MIT crates from `walidboulanouar/freefall` at `67d3757`:
  `freefall-gate`, `freefall-lines`, and `freefall-pycompat` (required so `\s`/`\w`
  still match the Python gate). Location: `src-tauri/vendor/freefall/`.
- Model calls go only through `model_clients::complete_text`, the same three paths,
  recipient check and no-fallback rule as intent routing.
- Mode rules: `DryRun` (default) and `Guide` refuse acting commands. `Drive` marks
  each acting command as needing explicit per-action confirmation, and still needs
  drive consent. Gate deny still wins.
- Session `CancelToken` cancels an in-flight planning step (Esc-Esc / stop).

## Ruled out

- A Python brain process, a sidecar, port 8765, or any second listener.
- Re-expressing the deny patterns, or dropping `freefall-pycompat`.
- Vendoring the 11 MB gate parity fixture and the 6.4 MB lines parity fixture.
  Crate unit tests, decoys and the backtracking fixture are kept. Parity stays
  recorded against upstream commit `67d3757`.
- Calling a model from `assist/` except through `model_clients`.
- Executing a proposed action from the planner.
- `without_confirmations`, `--yes`, or any confirmations-off path.

## Done when

The acceptance list in #235 is met with tests, and the PR merges to `dev`.
