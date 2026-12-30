---
issue: 344
title: "[N25] Saved prompts and spoken routines"
state: in-progress
opened: 2026-12-22
closed:
github: https://github.com/Anant/tekt.orbiter/issues/344
owner: github
arkitype: [03, 04]
prerequisites: []
---

# Saved prompts and spoken routines

GitHub issue 344 is the request. Spec: `docs/issues/158-p13-saved-prompts.md`. This file is the
reading used while building it.

## What

The person keeps reusable prompts and named routines in a readable file next to the index,
`routines.json`. Settings edits that file. "Prime with…" on New chat and on a saved row fills
the composer from a prompt and never sends. Saying "run morning" runs the named routine one
step at a time through the same voice gates as if each step had been said.

Variables in a prompt are `{title}`, `{url}`, `{provider}` and `{note}`, filled from the saved
item. A new chat has only `{provider}`.

## Why it matters

A prompt the person reuses is their own words, like a note (principle 2). Priming is how those
words reach a provider without Orbiter submitting them (principle 5). A spoken routine is the
same actions, named, and it still stops when Stop is pressed (principle 9).

## Decision

Recorded here, from the principles already written:

- Stored locally, in the person's Orbiter data folder.
- Never sent anywhere except into the composer the person asked to fill.
- Never submitted.
- Not mixed into the L0 workspace document, and not written through the shared save path.

## Ruled out

- **Putting prompts in the workspace JSON.** The window and the companion service already share
  that document. A new field there would ride the save path #330 rewrites.
- **A model call to expand or run a routine.** Each step is a voice command. Drive still uses
  the model the person chose, through Drive's own gates.
- **Submitting, or treating a routine as approval.** A step that needs Drive still needs Drive
  open, and Drive still asks. A missing composer is reported.
- **Running the next step after several matches, a miss, or a Drive handoff.** The person
  chooses, or finishes Drive. Remaining steps are named and not run.
- **A routine that runs another routine.** A loop would keep going after Stop's first step.
- **Hardcoded app names.** Steps use the same grammar as speech.

## Done when

- [ ] Settings can create, edit and delete prompts and routines, and the file stays readable.
- [ ] Prime with… fills `{title}` `{url}` `{provider}` `{note}` and never sends.
- [ ] "run <name>" runs each step through the voice gates, and Stop ends the rest.
- [ ] The shared save path is untouched.
