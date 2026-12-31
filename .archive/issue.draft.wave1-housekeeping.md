---
issue: draft
title: Wave 1 housekeeping — model list, docs, NOTICE
state: done
opened: 2026-12-22
closed: 2026-12-30
github:
owner: file
arkitype: [03, 04]
prerequisites: []
---

# Wave 1 housekeeping — model list, docs, NOTICE

N20, N26 and N27 from the December 2026 two-track roadmap. Safe beside #318:
this change does not touch `src/App.tsx`, Voice UI files, `main.rs`,
`service.rs`, `store.rs`, or `browser-extension/`.

## What

- Drop deprecated `gpt-4.1-mini` from the live picker. Keep the 2026 curated
  IDs and live `model_list` discovery.
- Take Guide vision support from provider metadata when the catalog offers it.
  Fall back to a name heuristic only when metadata is absent.
- List the models Ollama already has on this device, over loopback, with no key.
- Correct README, INSTALL, the bundle description and release notes: a default
  install asks for no API key; optional AI & Voice can use a local model, a
  signed-in CLI, or the user's own key in the OS keychain.
- Correct NOTICE for bundled DM Sans and Manrope, cross-platform `cpal`,
  sherpa-onnx, and the Orbiter / Orbiter Link names. Keep the Freefall MIT
  attributions.

## Why it matters

`gpt-4.1-mini` shuts down on 14 January 2027. The docs still say Orbiter never
asks for a key, while the setup wizard can take one. NOTICE still says fonts
are not bundled and that `cpal` is Windows-only.

## Ruled out

- Changing `main.rs` to register a new command. Ollama listing rides on the
  existing `model_list` command with vendor `ollama`.
- Removing live `model_list` or replacing it with a frozen curated list.
- Editing Voice pill / Drive files owned by #318.
- Treating a missing Ollama daemon as a settings-open failure. The curated
  local defaults stay; an explicit list reports why Ollama did not answer.

## Done when

The picker no longer offers `gpt-4.1-mini`. Vision uses metadata when present.
Ollama's installed models can be listed. README, INSTALL and the bundle text
describe optional own-key AI & Voice. NOTICE matches the tree. The PR targets
`dev`.
