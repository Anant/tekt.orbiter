---
issue: draft
title: A click during a Drive countdown is not seen as the user taking over
state: done
opened: 2026-12-26
closed: 2026-12-29
github:
owner: file
arkitype: [03]
prerequisites: []
---

# A click during a Drive countdown is not seen as the user taking over

## What

While a routine step counts down, the takeover monitor ignores the mouse. A key or the wheel now
pauses Drive (#388), a click does not. If the user clicks into the app during the three seconds
without changing the step's target, the step still runs.

## Why it matters

True North says low-risk actions run by themselves and the user stays in charge. A hand on the
mouse in the driven app is the user taking charge, and Drive acts over it.

## Ruled out

- Pausing on any click. Cancel and Now are clicks in Orbiter's own panel, so Now would pause Drive
  instead of running the step. `Physical::MouseDown` carries no position and no window.
- Leaving the keyboard out as well. Nothing in the countdown needs a key, so a key was safe to
  treat as takeover. The cost: Enter on a focused Now pauses instead of running.

## Done when

A click outside Orbiter's window during a countdown pauses Drive, and a click on Cancel or Now does
what the button says. The monitor needs to know where the click landed, or which window has it.

## What was done (2026-12-29, with #338)

`Physical::OwnClick`. The Windows hook asks which process owns the window under the pointer, and the
X11 adapter does the same, so a click in Orbiter's own window is let through and any other click
during a countdown takes over. The type is tested with fakes. The click itself is on the Windows desktop
list in `issue.0338.drive-observe-act-preview.md`.
