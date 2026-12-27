---
issue: 277
title: "[QA] Clicking red Pair pill shows tiny dark sliver instead of expanding pair instructions"
state: done
opened: 2026-12-21
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/277
owner: github
arkitype: [04]
prerequisites: []
---

# Pair pill opens pairing

The GitHub issue is the report. This file is the reading used while building it.

## What

Unpaired, the robot carries a red Pair bubble. Clicking it is supposed to open Settings on Pairing, in the borrowed settings frame. On the native window the click can grow the window and leave the panel laid out at the collapsed height: the robot and pill show, and Preferences is missing or only a dark sliver. A later click that changes view, such as New chat, reflows the panel and the pairing instructions appear.

The native shell sizes itself with `100vh`. After `setSize`, WebKit can keep the collapsed viewport for a frame or longer, so the expanded panel has nowhere to draw. The sizing pass already knows the height it asked for. The shell uses that height, and a window resize updates it when the user drags a grip.

Clicking Pair sets the view to Settings, expands the panel, and asks for a sizing pass even when those flags are already set, so a stuck collapsed frame can recover.

## Ruled out

- Leaving the native shell on `100vh` alone. That is the stale measure after the Pair click.
- Changing `footprint()` or the settings bump. The open and settings sizes are already large enough; the panel was not using them.
- Opening Pair onto New chat and asking the user to find Settings. The bubble exists so pairing is one click.
- A Pair bubble on the pill. Issue 150 already moved it to the robot so Projects stays clickable.

## Done when

Clicking the red Pair bubble expands the native window and shows Pair a browser without a second click. A collapsed companion shows no empty bar under the pill (#286). `pnpm build` and `pnpm test` pass, including the Pair click state and native frame height tests.
