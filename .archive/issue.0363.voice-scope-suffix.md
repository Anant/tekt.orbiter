---
issue: 363
title: "Voice grammar: strip trailing 'in chats' / 'in projects' / 'in bots' scope suffix"
state: done
opened: 2026-12-23
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/363
owner: github
arkitype: [03, 04]
prerequisites: [331]
---

# A spoken scope at the end, more ways to say find, and refusals that say why

GitHub issue #363. This file is our reading of it, with two things asked for alongside it.

## What was wrong

- "find gtd in chats" searched for the words "gtd in chats". Only `in <provider>` was read at the end.
- "look for" was not a verb. After "Orbiter" the whole sentence was searched as a name, in every
  kind. Without "Orbiter" nothing ran, so Find kept whatever tab was selected before. That is why
  the tab looked stuck: the window does select the tab each `voice-find` names.
- "calculate 5x5 in calculator" gave no reason. With no model chosen it was dropped behind a green
  tick. With one chosen, or with dictation on, a real reason came back and `plainError` replaced it
  with "Didn't catch that", because it knew only two of the grammar's sentences.

## What was built

- `take_scope_suffix`: `in [my|the|saved] [provider] chat(s)|project(s)|bot(s)`.
- That suffix is strict: a miss is a miss. `Command` carries `strict`, because "project Apollo" and
  "Apollo in projects" otherwise parse the same. A bare kind may be a word in the title, so "Apollo
  project" is still tried in every kind (#331).
- `look for`, `look up`, `show me` and `show` are `find`.
- `NOT_A_COMMAND` answers speech no verb claims. Addressed speech is still searched as a name first;
  when nothing has that name, the window says so and that Orbiter cannot run other apps.
- `plainError` shows any refusal written as a sentence, and still hides adapter codes.

## Ruled out

- **Reading a plural without "in" as a kind.** "Side projects" is a title.
- **Retrying a suffix outside its kind.** "Open Apollo in projects" opened a chat called "Apollo
  Project". The cost: a chat titled "Lessons in projects" is found by "find lessons", not by its
  whole title.
- **Dropping a different kind before the suffix.** In "project Apollo in chats" the name is
  "project Apollo". Only a repeated kind ("chats about gtd in chats") is redundant.
- **A list of verbs Orbiter cannot do** ("calculate", "play", ...). It would never be complete, and
  each entry would hide a saved title that starts with that word.
- **Reading a kind in a bare name** ("Orbiter, gtd in chats"). Nobody said find, so it stays literal,
  as "Orbiter, project Apollo" does (#331).
- **Sending "show me ..." to the model** (#234). It is a find now, as `search` became in #331.

## Done when

The PR merges to `dev` with the issue's sentences in the shared fixture and both suites green.
