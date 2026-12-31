---
issue: draft
title: Live sound bars in the expanding Voice pill
state: done
opened: 2026-12-23
closed: 2026-12-30
github:
owner: file
arkitype: [04]
prerequisites: []
---

# Live sound bars in the expanding Voice pill

## What

While Orbiter is recording, the expanding `.voice-row` shows Listening text, In Orbiter, Expand and Stop. It does not show that the microphone is hearing speech. Add a compact five-bar meter in that row: bars follow the live `--voice-level` while listening, wait with a small pulse while arming, and settle into a calm processing pulse while transcribing. Idle, ready, error and denied hide the meter.

## Why it matters

Principle 8 asks for a visible indicator while a capture capability is live. The pill ring and robot halo already change colour, but a person speaking into a recorder looks for bars that move with their voice. Without them the expanding pill reads as a status label, not as a recording.

## Ruled out

- Re-rendering React at the microphone's 30 Hz. The existing per-frame `--voice-level` write stays the source; the bars read CSS variables.
- A canvas or Web Audio analyser in the window. Native already streams the level; a second capture path would fight consent and the session id.
- Growing the pill, shifting the four action buttons, or changing the 318×205 / `min(300px, 100%)` compact layout.
- Showing the bars when idle, or announcing them to a screen reader. The existing `role="status"` line stays the spoken state.
- Changing AI model lists, defaults, or any file outside the voice pill UI, styles and tests.

## Done when

Listening and arming show five bars in `.voice-row` that rise with speech and sit low when quiet; transcribing shows a calm pulse; idle shows none. Reduced motion keeps level scaling and drops the bounce. `pnpm test` and `pnpm build` pass, including the 318×205 layout check.
