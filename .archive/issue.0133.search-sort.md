---
issue: 133
title: toggle chats by recency / alphabetical in search
state: done
opened: 2026-12-10
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/133
owner: github
arkitype: [04]
prerequisites: []
---

# Sort the search by recency or by title

## What

Find lists saved chats with no way to tell the order. The list was already most-recently-updated
after pins, but nothing said so, and there was no alphabetical order.

Find and Projects now have Recent and Alphabetical. Recent is the default: pins first, then most
recently updated. Alphabetical is pins first, then title, ignoring case, with a newer chat first
when two titles match. An accent stays with its letter, so “Éclair” is not filed after “Zebra”.
The choice is `chatSort` on the workspace settings, so it is still there
after a restart. An older workspace, or any other value, stays on Recent.

## Why it matters

A long list of chats is only useful if the person can see which ones moved lately, or find one
by name. One unnamed order cannot do both.

## Ruled out

- Letting alphabetical pull a pinned chat down into the alphabet. A pin is a choice to keep that
  chat in reach; the toggle orders everything else.
- Sorting only the chat scope. Projects in the same search follow the same order, or the control
  would do nothing on the Projects list.
- A second control in Preferences. The toggle sits on the search, which is where the order is seen.
  Settings only remember it.

## Done when

Recent is selected on a new workspace and lists the newest update first after pins. Alphabetical
lists A to Z after pins. Choosing either is still chosen after the workspace is saved and read
back. An unknown saved value reads back as Recent.
