---
issue: 331
title: "[N12] One voice grammar and the MemoryIndex seam; fix `open <saved item>`"
state: done
opened: 2026-12-22
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/331
owner: github
arkitype: [03, 04]
prerequisites: []
---

# One voice grammar and the MemoryIndex seam

GitHub issue #331 (`N12`). This file is our reading of it, and a record of how it was built.

## What was wrong

Two grammars disagreed. `voice/intent.rs` read speech that was not addressed to Orbiter;
`voice-routing.mjs` read speech that was, and sent most of `open <saved item>` to the Drive panel.
The Rust one also could not be asked what a sentence meant without a search index in hand.

## What was built

- `intent::parse(&str) -> Command` is pure. `intent::execute(Command, &str, &Host) -> Outcome`
  is the only half that looks anything up.
- `Host { memory: Option<Arc<dyn MemoryIndex>>, drive }`. `voice/memory.rs` is the only file in
  `voice/` that knows SQLite. `Hit` carries titles and links, never content.
- `memory: None`, or an index with nothing in it, answers "No saved chats yet. Import some?" and
  never reaches Drive.
- The verb is the action. `find` lists everything that matches. `open` launches the one clear
  winner: the only exact title, or the only match. `ask` tries bots first and places the prompt
  without sending it. `new chat` starts one.
- `orbit`, `orbiter`, `or bit`, `orbital` and `hey orbit` are optional, and force workspace scope.
- Screen verbs (`click`, `type`, `switch to`, …) need the Drive panel open. Otherwise the answer
  is "Screen control is off. Open Drive to use it."
- A bot's spoken aliases are derived from its title.
- `voice-routing.mjs` is a mirror, for the browser preview and for choosing a panel. In the app a
  saved item is opened by Rust (`voice_run`). `tests/fixtures/voice-grammar.json` is run by both
  suites, so a change to one alone fails.

## Ruled out

- **Opening the first of several matches.** Tied titles are listed. A wrong chat opening is worse
  than one more choice.
- **Treating "cloud" as Claude.** It is an ordinary word in chat titles.
- **Refusing `find X in <unknown>`.** "Trips in France" is a title. Only `new chat in <unknown>`
  is an error, because there the name can be nothing else.
- **A Drive setting.** None exists. "On" means the Drive panel is open, which the user can see.
- **Sending an `ask` prompt.** Where it cannot be placed, it stays on screen.
- **Handing Find a spoken prompt as "title > prompt".** That is the typed syntax, and it splits
  at the first ">", which a saved title may contain. The prompt travels and is shown apart, and
  stays when nothing matched, so a misheard name can be corrected without saying it all again.
- **Searching again for a bot's alias.** No index holds it. The ids that matched are sent.
- **A second store of bot aliases.** v1 derives them; nothing to edit, sync or go stale.
- **Keeping bare `search <query>` unresolved** (#217). It is now a find: with the verb as the
  action, a model call to decide what "search" means has nothing left to decide.

## Not in this

- The desktop places an `ask` prompt only where `decidePrime` allows it. An existing chat goes
  through the same Orbiter Link handoff as a typed `> prompt` (#354), with the same setting.
  Named browsers and priming are #342.
- `open <app>` for installed applications is #333. `open <service> in Chrome` still goes
  to the existing browser review; a saved item with a named browser is #342.

## Done when

The PR merges to `dev` with one grammar in Rust, both suites green on the shared fixture, and the
command suite passing with `memory: None`.
