---
issue: 358
title: "Voice 'open .projects in ChatGPT' / 'open .inbox in Claude' fails on spoken 'dot', trailing punctuation, and chat-only default scope"
state: done
opened: 2026-12-23
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/358
owner: github
arkitype: [03]
prerequisites: [331]
---

# Spoken "dot", trailing punctuation, and scope

GitHub issue #358. This file is our reading of it. Built together with #331, in the same grammar.

## What was wrong

"Open dot projects in ChatGPT." failed three times over: the title is `.projects`, not
"dot projects"; the recogniser's full stop made the provider `ChatGPT.`, which is not a provider;
and `open` looked only at chats, while `.projects` is a project.

## What was built

- A leading "dot <name>" is read as `.<name>`, and ". inbox" as `.inbox`.
- Trailing `.`, `?`, `!` and `,` go before `in <provider>` is read.
- Provider names are matched through one alias list ("chat gpt", "co-pilot", …).
- `open` and `find` search chats, projects and bots.

## Ruled out

- **Replacing "dot" everywhere.** Only a leading one is a file-style name. A title that really
  says "dot" is still found: the literal words are tried too.
- **Stripping punctuation inside the query.** `.projects` and "Q3, revised" keep theirs.
- **Fixing it in the speech engine.** Every engine punctuates differently; the grammar is the one
  place they all pass through.

## Done when

The PR merges to `dev` with both sentences from the title in the shared fixture and green.
