---
issue: 226
title: "[W7-1.13] Guide mode"
state: done
opened: 2026-12-20
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/226
owner: github
arkitype: [03]
prerequisites: [224, 225, 235, 236]
---

# [W7-1.13] Guide mode

Phase 1B Guide mode: inspect one permitted capture target in memory, plan with a multimodal model,
point and explain on screen through `GuideOverlay`, and refuse every acting command at the client
boundary.

## Decisions

- **In-memory PNG encoding (`src-tauri/src/assist/frame_encode.rs`)**: converts one validated BGRA
  `CaptureFrame` to PNG + base64 in memory without touching disk, `Serialize`, logging, or Tauri
  (preserving `os::tests::capture_frames_never_reach_disk_or_logs`).
- **Multimodal model client extension (`src-tauri/src/model_clients.rs`)**: adds
  `PermittedScreenContext`, `MultimodalRequest`, and `complete_multimodal` on top of the #224 slim
  clients. Sends one permitted image block across Anthropic, OpenAI, OpenRouter, Ollama, and
  loopback OpenAI-compatible HTTP paths with `ensure_tool_free` and tool-reply refusal intact.
  Refuses `SignedInCli` for multimodal requests without silent fallback.
- **Defense-in-depth Guide client (`src-tauri/src/assist/guide.rs`)**: `run_guide_turn` wires
  `Capture` (#225) -> `plan_with_screen` (#235) -> `apply_guide_plan` -> `GuideOverlay` (#236).
  `apply_guide_plan` independently re-parses every line with `freefall-lines` and refuses every
  acting verb (`bad_command: guide mode never acts`), even if a caller passes a forged `Plan`.
  Imports no input-posting trait.

## Rules out

- Any direct code reuse from `sourabhsinha396/opendive`.
- Any screen-capture prompt or backend open during Phase 1A (voice + search + dictation).
- Any silent fallback from CLI to API key or local model when multimodal is requested.
- Any writing, logging, or serialization of raw `CaptureFrame` pixels.
