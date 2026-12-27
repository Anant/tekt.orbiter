---
issue: 227
title: "[W7-1.14] Drive mode with confirmation gates"
state: done
opened: 2026-12-20
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/227
owner: github
arkitype: [03]
prerequisites: [226, 235]
---

# [W7-1.14] Drive mode with confirmation gates

The Phase 1B client starts with a fresh native consent dialog on a Drive session. Only an
explicit turn calls the selected planner. Each acting line needs its own window reply within
30 seconds. Closing, silence, refusal, invalid commands, lost monitoring or changed targets
stop the turn. Resuming requires fresh consent.

The host supplies a parented dialog and a monitored desktop. On Windows use a COM-initialized
worker, a permitted foreground PID and window, physical screen coordinates and a live reader
for the effect and exact effective parameters. Refuse actions whose recipient, amount, payload
or other relevant state cannot be reliably identified. UI Automation resolves the focused or
hit-tested elements again before each event. Both drag endpoints are bound.

The executor handles move, click, double, drag, scroll, press and paced text. Unsupported
verbs and keys fail closed. Hooks ignore tagged events. Escape remains active while the worker
waits for a dialog response. A takeover cancels the worker and releases held inputs. Guide
has no posting dependency. No Phase 1A startup, settings, capture or model routing changes.
