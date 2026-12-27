---
issue: 132
title: Hitting escape should clear the search first, and then hide the search, and then hide the pill
state: done
opened: 2026-12-09
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/132
owner: github
arkitype: [04]
prerequisites: []
---

# Escape steps back one level

## What

Escape on the companion dismissed the whole widget. The search text, the open panel, and the
pill all went away on one press, including when the caret was in the search field.

Each press now steps back one level:

1. Clear the search text, when the search is on screen and the field is not empty.
2. Hide the search. The panel closes and the pill stays up, without needing the pointer on it.
3. Hide the pill. The next hover, or keyboard focus on the pill, shows it again.

A dialog, the row menu, or an open project is in front of the search, so Escape closes that
first and leaves the search text alone.

## Why it matters

Find is how a large workspace gets used. One key that throws away the query and the pill makes
the person start over, and it does it from inside the field they are typing in.

## Ruled out

- One press still closing the panel and the pill together. That is the bug.
- Counting key-repeat as another press. Holding Escape would walk every level in one gesture.
- A blur step while the caret is in the search field. Focus there is not its own level.
- Clearing the tool filter or the chat/project scope. Only the text.
- Letting a query that is not on screen consume the press. Preferences, New chat, and an open
  project do not clear a hidden query. An open panel that is not the search is still the level
  above the pill, so Escape closes that panel and leaves the pill up.
- Keeping the pill hidden from the keyboard after it was dismissed. Hover stays suppressed
  until the pointer comes back; keyboard focus can show it immediately.

## Done when

With text in Find or Projects, three presses clear the text, close the panel with the pill still
visible, then hide the pill. An empty field skips the clear. The same order holds when the caret
is in the search field. A dialog, the row menu, or an open project still closes on the first press.
