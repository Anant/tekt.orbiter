---
issue: 76
title: Orbit Link applies queued renames in the person's own browser
state: open
opened: 2026-12-05
closed:
github: https://github.com/Anant/tekt.orbiter/issues/76
owner: github
arkitype: [03, 04]
prerequisites: [issue.0074.local-mcp.md]
---

# The browser half of a rename

## What Orbit already does

The queue, the claim, and the result report are on the paired `127.0.0.1` channel. The contract,
including the statuses and the fields that must not be sent, is
[docs/rename-queue.md](../docs/rename-queue.md). When a result is `applied`, the saved title
changes and an older window save does not restore the previous one.

`browser-extension/renames.js` only counts `queued` rows for the popup. It does not claim and it
does not touch the page. That stub is there so the contract has a caller. It is not the actuator.

## What #76 still has to do

Claim an approved row, rename on chatgpt.com and claude.ai through the site's own control, show
a running state and Stop, pause on captcha / login / 2FA with `waiting_for_user`, and report
`applied`, `skipped`, or `failed` per item. The person approves the list first. No chat content,
cookies, or keys leave the browser.

## Ruled out

- Orbit performing the click itself, or shipping a browser to do it.
- The stub reporting `skipped` just to empty the queue. A waiting row stays `queued` until #76
  claims it.
- Applying a rename the person has not been shown.
