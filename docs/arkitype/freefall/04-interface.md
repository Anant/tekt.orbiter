# 04 — Interface: protocol v1 vocabulary, and what the user is shown

`protocol/freefall-protocol.v1.json` is JSON Schema 2020-12 for the client–brain wire
(`FF:protocol/README.md:1-4`). Orbiter does not open that wire (01). It keeps the **vocabulary** —
mode names, capability names, error codes, confirm shapes — as the shape of its in-process messages,
so that the planner (#235) and the 1B primitives speak the words Freefall's tests already check, and
so a future remote brain, if one is ever chosen, is a transport change rather than a rename.

Unknown fields are rejected upstream (`additionalProperties: false`, `FF:protocol/README.md:22-23`).
Orbiter keeps that for its own structs: a field one side adds and the other does not know is an
error, not ignored.

## Modes

`FF:protocol/freefall-protocol.v1.json:24-25`, `FF:clients/protocol/src/lib.rs:104-115`.

| Mode | Upstream meaning | Orbiter |
| --- | --- | --- |
| `dry-run` | **Default.** Plan every event, post nothing; results carry `observed.via: dry-run` and the planned events. | Default. In 1A the only mode that exists for anything that would act. |
| `guide` | Explain, point, draw; never act. The client refuses acting lines itself. | Adopted when drawing arrives; no acting surface in 1A. |
| `background` | Act on the bound app only, without the user's pointer (`pid-events`, AX). | 1B. |
| `drive` | Post system input (`hid-events`); needs `drive_consent`. | 1B, with per-session window consent (03 D2). |

`session.create` requires `mode` and `modes` (the modes the client offers)
(`FF:protocol/freefall-protocol.v1.json:133`).

## Capabilities

`FF:protocol/freefall-protocol.v1.json:26`: `ax.query`, `ax.elements`, `live`, `voice.out`,
`draw`, `draw.visible`, `routines`. A client advertises what it does in `session.create.capabilities`;
the brain sends only what was advertised (e.g. draw lines only with `draw`,
`FF:protocol/freefall-protocol.v1.json` `x-draw.description`).

Orbiter 1A advertises none of `ax.*`, `draw*`, `live` with capture, or `routines`. `voice.out` is
the only one with a 1A meaning (spoken replies), and spoken replies are opt-in upstream too:
`live.start.speak` anything but `true` keeps it silent (`LiveStart`,
`FF:protocol/freefall-protocol.v1.json`).

## Client errors

`FF:protocol/freefall-protocol.v1.json:27`. Returned in `computer.command.results[].error`
(`CommandResult`, `:248`).

| Code | When |
| --- | --- |
| `stale_target` | the element or point no longer matches what the line was planned on |
| `no_frame_mapping` | the line names a frame the client does not hold (03, session test `:156`) |
| `no_target_app` | background, or an element line, without a bound app (03 S5) |
| `off_target_window` / `off_target_element` | the point or element is not in the bound app |
| `element_disabled` | the element is disabled |
| `background_focus` | the line would steal focus in background mode |
| `bad_command` | refused by the mode gate (03 S3, S4, S6), with a reason after `: ` |
| `draw_limit` / `draw_secure_field` / `draw_paused` | drawing limits; never over a password field |

Orbiter returns these codes unchanged, and a reason after `bad_command: ` names what refused the
line — the house rule "fail loudly with a message naming what moved".

`observed.via` (`:28`) says how a line ran: `ax-press ax-focus ax-insert ax-value ax-confirm
pid-events hid-events dry-run noop overlay`. `noop` is a line that is not input (`say`).

## Confirm

```yaml
confirm.request:   # brain → client, FF:protocol/freefall-protocol.v1.json:448
  required: [confirm_id, summary, countdown_s]
  cmd_id: string | null
  rule: "A client without UI answers from its policy; the default is deny. A timeout is a denial."
confirm.reply:     # client → brain, :276
  required: [confirm_id, approved]
  approved: boolean
computer.safety.started / .finished:   # :429
  cmd_id, risk (number|null), outcome: allow | confirm | block, reason
  target {x, y, display}: feedback only — nothing is posted until computer.commands brings the line,
                          and a blocked line never comes
  withdrawn: the line that showed a target was not sent after all
computer.input.nack:   # client → brain, :260
  scope: user-input | escape | permission
  cmd_ids: [string], released: [string]   # what was cancelled, what was let go
```

Orbiter rules over this shape:

- `approved: true` is produced **only** by the user acting in the Orbiter window on that
  `confirm_id`, before `countdown_s` runs out. Timeout, window closed, session stopped, Esc twice,
  a second request arriving: `approved: false`. (03 S14-S16, D2, D3.)
- The confirm shows `summary` and the gate's reason (03 G-table "Reason string") verbatim.
- `session.create.confirmations` is not a field Orbiter sets (03 D3).
- `drive_consent` (`SessionCreate`, `ClientState`) is set only from the window, per session.

## What the user is shown

Upstream strings, quoted so Orbiter's own text can be checked against the same promises. Orbiter
renders these in its window rather than a terminal, and changes the accept action (03 D3).

Consent question (`FF:clients/core/src/consent.rs:111-115`):

> Freefall sends your screen, the text you type and the text of the app you use to {whom}, while
> this run lasts.{changed} No screen is sent before you accept. Press Enter to accept, or type n and
> Enter to stop:

- `{whom}`: the recipients joined by `, `, or "the brain on this computer; it names no hosted
  service" when there are none (`:94-98`).
- `{changed}`: " The recipients changed since you last accepted: {names} is new." (`:102-110`).
- Orbiter keeps every promise in it — who, what, for how long, nothing before yes — and replaces the
  last sentence with two buttons, neither focused by default.

Refusals (`:122-128`): "no screen sent: Freefall needs your yes before the first frame, and no one
could answer (no terminal). …" and "no screen sent: you did not accept". Orbiter keeps "nothing was
sent" as the first words of either.

Accepted (`:90`, `:100`, `:130`): "consent: accepted on an earlier run for these recipients",
"consent: accepted with --yes for {whom}" (no Orbiter equivalent, 03 D2), "consent: accepted for
{whom}". Then the sharing line — what is shared and how to stop — and only then (03 C6).

Disclosure line (`FF:clients/core/src/disclosure.rs:194-205`):

> hosted services the brain sends screen, text or audio to: Anthropic (planner); OpenAI (safety
> check, speech-to-text)

or, when nothing leaves the computer:

> hosted services: none, the brain's planner, safety check and speech-to-text stay on this computer

Orbiter shows the same two forms, with "the brain's" replaced by Orbiter's own job names, at the
start of every session that uses any opted-in model, and the line is always visible while it runs.

Stop: Esc twice stops everything; a client that draws clears drawings on one Esc and says so
(`FF:protocol/README.md:58-60`). Orbiter's sharing line names Esc twice as the way to stop.

## Left behind from the interface

- `x-endpoint` (`ws://127.0.0.1:8765/v1/session`) and `x-media` (binary frames) — 01.
- `owner_nonce` / `owner_proof` in `session.create` / `session.created` — no port to prove.
- `input.text.append.replay` / `spoken` and `routines.*` — belong to the planner and History, not to
  this safety extract; #235 decides.

## open_decisions

- Whether Orbiter's in-process messages are validated against the upstream JSON Schema in tests
  (cheap, catches drift) or only mirrored by hand.
