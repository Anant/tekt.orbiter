---
issue: 91
title: README current screenshots of Orbiter and Orbiter Link (alpha.3+)
state: done
opened: 2026-12-07
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/91
owner: github
arkitype: [04]
prerequisites: []
---

# Current screens, and the provider line

## What

The README "See it" pictures predate alpha.3, and there was no picture of Orbiter Link. The same
pull request lists Grok and Grok Bot with the other providers, and stops describing the local MCP
server as Claude Desktop only.

## Ruled out

- Replacing `resting.png`, `find.png`, `project.png`, `flat-resting.png`, or `demo.gif`. Those stay.
- A drawn rename-approval screen. [#76](https://github.com/Anant/tekt.orbiter/issues/76) is not
  built. The picture is the real popup line: how many renames are queued, and that nothing has
  been renamed.
- A fake extension popup. `capture.py --readme` loads `popup.html` in Firefox with the browser
  APIs stubbed and the loopback calls answered from the synthetic workspace.
- Private titles. The workspace in the new shots is synthetic.
- Changing `orbit`, the binary, or `md.tekt.orbit`. This is packaged and user-visible text only.

## Notes for the pictures

Preferences from Install Orbiter Link through Copy MCP URL does not fit in the design-height
panel with the robot on. The first-run shot uses a taller window so those controls are in one
frame. Find is wide enough that each row names its provider. Below that width the subtitle is hidden.
