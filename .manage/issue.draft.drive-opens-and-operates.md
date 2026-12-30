---
issue: draft
title: Drive opens the named app and works in it
state: in-progress
opened: 2026-12-25
closed:
github:
owner: file
arkitype: [03]
prerequisites: [issue.0227.drive-mode.md]
---

# Drive opens the named app and works in it

Lane 2 of the OS-control work. Lane 1 routes speech and text to Drive, Lane 3 owns the Windows layer.

## What

"Open Calculator and add 5 and 6" needed a model call to find the first step, and then an Approve on
every button. It now runs as one request:

- `stage::leading_open` reads the app and the task out of the words. Drive opens the app with no
  model call and hands the model only the task. Every name goes through the launcher and switcher;
  no app is special.
- A name that is neither installed nor open ("open the file menu and click Save") is not an app. The
  model gets the whole request and every step asks, as before.
- A window with too few controls can be planned from one picture of it.

## Decided

Rahul, 2026-12-25: routine clicks and keystrokes in the app the user just asked Orbiter to open run
after the 3-second Cancel / Now countdown. No Approve on every click.

All of these must hold: the window is the one opened for the request, the effect is `Other`, the
step is a click, double click, key, typed text, move or scroll, the control is not a password field,
and the app is not excluded. The session consent stays, and it says this.

## Ruled out

- Counting down for `open` itself. It chooses the window all the rest applies to, so it asks.
- Counting down for a drag, which can end in another app.
- Keeping the countdown after Drive moves to another app, even if it comes back.
- Counting down for text typed at something that is not a text field. There the letters are
  shortcuts: "e" archives a mail.
- Trusting the innermost control alone. The icon inside Send is called "arrow", so every button
  around the point has to be routine.
- A picture of a window that holds a password or card field, or of an app on the user's "Apps Guide
  and Drive never touch" list.

## Known limit

#338's classifier replaced the English word lists: a control it cannot vouch for asks. What is left is
in `issue.0338.drive-observe-act-preview.md`: a risky button the app itself names harmlessly still
counts down.

## Done when

On Windows, an "open <app> and <task>" request in two unrelated apps opens the app, counts down
through routine steps, and still asks at Clear, Delete, Send and Close.

## Where it stands (2026-12-26)

Merged to `dev` in #388. Review fixes went in with it: a key or the wheel during a countdown pauses
Drive, the controls are read again before a click the countdown let through, and "switch to" an
installed app that is not open says so instead of asking the model. That last one has no test. The
Windows check above has not been done. A click
outside Orbiter during a countdown takes over since #338.
