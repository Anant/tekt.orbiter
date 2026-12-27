---
issue: 234
title: "[W7-1.4b] Opt-in AI intent routing for voice commands"
state: done
opened: 2026-12-20
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/234
owner: github
arkitype: [03]
prerequisites: [issue.0224.text-only-model-clients.md]
---

# Opt-in AI intent routing

GitHub issue #234 (`W7-1.4b`). This file is our reading of it, and a record of how it was built.

## What

Optional AI routing in `src-tauri/src/voice/route.rs`, on top of `model_clients.rs` (#224).

- Default settings: `ai_intent` is off. Grammar runs first. Unresolved speech stays unresolved.
  A counting classifier in the tests is never invoked.
- Opt-in: the user turns routing on, chooses a path, and confirms the recipient. Only then, and
  only for utterances the fixed phrases cannot resolve, the text is sent through `model_clients`.
- Suggested path when turning the feature on: a local model. Starting Claude Code per utterance
  takes seconds. CLI and own API key remain explicit choices; a failed path is not retried on
  another.
- Allowed intents: `search`, `open`, `focus`. A URL on an open or focus result is copied from an
  index hit. Invalid or malformed model output is refused and the utterance is searched locally
  (hits or a zero-hits message).
- Cancellation uses the session `CancelToken`. Esc-Esc / stop cancels the token and returns
  without waiting on inference; the model call is aborted.
- Dispatch is bound to the recipient the voice settings approved. A classifier aimed at another
  recipient is refused before any call.
- Phase 1A: no screen capture.

Grammar is `#217`'s `intent::resolve` (`find`, `open`, `search … in <provider>`). Unmatched
speech stays unresolved until the user opts in. The model may still return `search`, `open` or
`focus`.

## Why it matters

Principle 1: a fresh install never calls a model. Principle 8: the recipient is shown before the
first call, and consent to one recipient is not consent to another. Principle 9: stop never waits
on a model.

## Latency

Budget: local-model routing adds under 1 s at p95.

Measured on this Linux cloud agent, 2026-12-21: **10 ms p95** over 21 runs of
`local_routing_latency_p95_is_recorded_against_the_budget`, against an in-process fake Ollama
reply. That number is router overhead, not a local model.

Not measured: a real local model on a typical Windows laptop. This machine has no Ollama (or
other loopback model) listening, and it is not Windows. The 10 ms figure leaves almost the whole
1 s budget for the model itself.

## Ruled out

- A model call on default settings, including for unresolved speech.
- Calling a model before the recipient is confirmed.
- Silent fallback from a local model to a CLI, or from a subscription to an API key.
- Treating a URL in the utterance or the model reply as a link to open.
- Accepting intents outside `search`, `open`, `focus`.
- Waiting on inference after Esc-Esc or session stop.
- Screen capture in Phase 1A.
- Importing a desktop-shell or OS type into `voice/route.rs`.

## Done when

The acceptance list in #234 is met with tests, the PR merges to `dev`, and default routing still
makes zero model calls.
