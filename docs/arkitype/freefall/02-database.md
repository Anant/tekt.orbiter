# 02 — State: what Freefall keeps, and what Orbiter keeps instead

Freefall's safety core keeps very little. Everything below is either one small file or memory that
dies with the session.

## On disk

### `~/.freefall/client-consent.json` — accepted recipients

Source: `FF:clients/core/src/consent.rs:18` (`FILE`), `:37` (`Stored`), `:149` (`default_path`).

```yaml
path: "$HOME/.freefall/client-consent.json"   # USERPROFILE first on Windows, HOME first elsewhere (:149)
dir_mode: 0700 on unix, created on first write (:161)
shape: { accepted: [string] }                 # a sorted set of recipient names, e.g. ["Anthropic", "OpenAI"]
written: after every yes, as the union of what was accepted before and the recipients just accepted (:132)
read: before every real run (:66)
no_home: nothing is remembered; every run asks (:27)
unreadable_or_corrupt: treated as "no yes ever given" — ask again, then replace (:297 test)
never_written: on a no, or when no one could answer (:254 test)
```

A recipient set already covered — the same set, or a subset — does not ask again
(`FF:clients/core/src/consent.rs:89`). A new name asks, and says which name is new (`:102`).

**Orbiter.** Does not read or write `~/.freefall`. A consent record, when Phase 1B needs one, lives
in Orbiter's own app data next to the workspace, under the same rule as every other writer there:
keep what you have not seen (principle 7, `.knowledge/orbit.principles.md`). The record also
carries **what** was consented to (the capture scope and the modes), not only **to whom** — see
03 D2 — so a later run that widens scope asks again even with the same recipients.

```yaml
orbiter_consent_record (intended, not built):
  location: Orbiter app data (beside the workspace), never ~/.freefall
  key: (sorted recipient set, capture scope, highest mode)
  value: { granted_at, granted_via: "window" }   # only the window can grant; see 03 D2
  missing_or_unreadable: no consent
```

## In memory, per session

| State | Source | Lifetime |
| --- | --- | --- |
| Kill switch: last Esc time, stop reason | `FF:clients/core/src/safety.rs:12` | Latches until `reset()` |
| Input arbiter: recent mouse-move times | `FF:clients/core/src/safety.rs:84` | Rolling 0.25 s |
| Frame guard: binding, tripped reason | `FF:clients/core/src/privacy.rs:157` | Latches for the session |
| Gate: keys and buttons held by lines that ran | `FF:clients/brain/gate/src/rules.rs:241` (`Rules.held`) | Session |
| Gate: risk mode `"mutating"` or `"off"` | `FF:clients/brain/gate/src/rules.rs:243` | Session |

Orbiter keeps the same per-session state with the same lifetimes. None of it is persisted: a latched
kill switch or frame guard is not something a restart should resurrect, and not something a restart
should clear either — a new session starts clean by design.

## Never stored

Freefall's client stores no frames, no element tables, no typed text and no transcripts. Orbiter
keeps that, and adds its own standing rule: titles and links, never message content (principle 2).
Dictated or typed text passes through the gate and is not written to the workspace by the gate.

## open_decisions

- Whether consent expires (Freefall's never does).
- Whether revoking consent is a Settings action, and whether revoking ends a running session
  immediately (expected: yes, as a kill).
