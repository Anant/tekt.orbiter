---
issue: 274
title: [QA] Fix misaligned/clipped toggle on 'Type into an open chat' setting
state: done
opened: 2026-12-21
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/274
owner: github
arkitype: [04]
prerequisites: []
---

# The Type into an open chat toggle keeps its track

The GitHub issue is the report. This file is the reading used while building it.

## What

Reported on `dev-latest` (0.3.0-dev.1). In Preferences, the **Type into an open chat**
switch is not the same control as the other rows: the track is a squished pill and the
mint knob sits past the right edge.

Every Preferences switch is the same `.toggle`. The row is a flex line, and the switch
had a width with no `flex-shrink: 0`. The insert-draft description is the longest copy
in Behavior, so that row is the one that crushed the track. The knob still translates
14px, so once the track is narrower than 33px the knob hangs off the end.

## Why it matters

The switch is how the user turns typing into an open chat on. A clipped control looks
broken and is harder to hit. The same shrink can hit any other Preferences toggle once
its description is long enough for the panel width.

## Ruled out

- A one-off class or a shorter description for this row alone. The other toggles share
  the same markup and the same shrink.
- Clipping the knob with `overflow: hidden`. That hides the overflow and leaves the
  track the wrong width.
- A new toggle component. The existing `.toggle` is the control; it needed a fixed
  track and a label that can wrap.

## Done when

- The Type into an open chat switch is 33×19 with the knob inside the track, on and
  off, at the compact panel width.
- 3D robot, Push to talk, Microphone, and the provider-row switches keep that same
  track.
- The setting label wraps; the switch does not shrink.
