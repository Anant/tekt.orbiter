# Orbiter — principles

The rules Orbiter is not allowed to break. Each one has a reason; an agent or a person changing
Orbiter should be able to read the reason and decide whether the rule still applies, rather than
rediscovering the constraint by breaking something.

## True North — the mission every change serves

Read this before starting any task, so every change serves Orbiter's core mission. The principles
below are the rules Orbiter is not allowed to break on the way there.

Orbiter is an **open source commercial grade local AI OS operator and universal AI workspace explorer**.

1. **User sovereignty first.** Everything starts and stays local under the user's control — their
   own machine, their own index, their own subscriptions, models, keys, and storage. No mandatory
   cloud, no vendor lock-in, no hidden API bill (principles 1 and 3).
2. **Index and explore all of your AI chats.** Continuously index chats, projects, and bots across
   every AI provider you use — across accounts and browsers — so you can search, filter, organise,
   export, and jump straight back into any conversation from one unified local explorer (principles
   2, 4 and 7).
3. **Operate the real OS and browser from natural voice or text.** Say or type a goal in plain
   words — open any app and do a task in it, or find and continue a chat — and Orbiter dynamically
   discovers installed desktop and Store apps, observes the screen and accessibility tree, and
   carries the request through end to end.
4. **Zero hardcoded app names.** Production logic never special-cases an individual app. Discovery
   is generic: Windows `AppsFolder`, Start Menu, App Paths, UI Automation, Windows Graphics Capture,
   and the equivalent on each platform. An app named in a test or example is an example, not a
   special case to code for.
5. **Live feedback, low friction, high safety.** Show recognised speech live as the user speaks,
   before it commits, without keeping transient audio or transcripts (principle 2). Low-risk
   actions inside an app the user explicitly asked Orbiter to open run automatically with a visible
   Cancel/Stop bar rather than asking for approval on every click; Approve is reserved for
   destructive or sensitive actions (sending messages, deleting, purchasing, password fields, and
   excluded apps; principles 5 and 8). Stop always wins (principle 9).
6. **Never steal focus or fight the user's layout.** Voice and overlay windows stay non-activating
   on Windows (`SWP_NOACTIVATE` / `SW_SHOWNOACTIVATE`) and preserve the bounds the user docked or
   placed.
7. **Prove it works.** Every pull request passes Linux and Windows CI (with `\r\n` normalised in
   tests), uses current 2026 model IDs only, and moves Orbiter closer to sovereign indexing,
   exploration, and real end-to-end OS operation.

*Why:* a change can satisfy every principle below and still miss the point — leaving the user
unable to explore all their chats locally or operate their OS from a spoken request. The mission
says what the work is for; the principles say what it may not break getting there.

## 1. The user's subscription, never an API bill

Orbiter makes **zero model calls by default**. A fresh install never calls a model, never asks for
an API key, and opens the official site, or the official local tool, signed in as the user already
is.

A model call is allowed only when the user has turned on an assist or intent feature that needs
one, and only through a path the user chose explicitly, with the model and the billing named:

1. the user's own signed-in official CLI (for example `claude` or `codex` on their subscription);
2. a local model running on the user's machine;
3. the user's own API key, entered by the user and stored in the operating system keychain.

Orbiter never ships a key, never stores a key outside the keychain, and **never falls back
silently** from a subscription to an API key, or from one path to another. If the chosen path is
unavailable, the feature stops and says so (principle 6). The recipient of a model call is shown
before the first call (principle 8).

*Why:* the product's whole value is that it costs nothing beyond what the user already pays. The
moment Orbiter owns a key it owns a bill and a secret, and it becomes a different product. Opt-in
paths the user selects and pays for themselves keep the bill and the secret theirs, visibly.

*Consequence:* anything Orbiter "does" inside a provider's web page must happen in the user's own
browser session. There is no headless path into a provider's site.

*Consequence:* optional LLM intent routing in Phase 1A is permitted on these terms and no others.

*Decided:* 2026-12-20, Rahul (#205). Optional LLM intent routing is allowed in Phase 1A, opt-in
only, through the user's signed-in CLI, a local model, or the user's own key in the OS keychain.
Zero model calls by default; never fall back silently from subscription to API key.
*Rules out:* a bundled or Orbiter-owned key; any model call on a default install; a key kept in
the workspace, preferences, a config file or the environment; automatic retry on a different
path or billing source when the selected one fails.

## 2. Titles, names and links first; message text deferred, not ruled out

Orbiter stores a conversation's title, its id, its link, its dates, project and account names, and
the user's own note and tags. In Phase 1 it does not read, request or store the body of a provider
conversation.

The index is stepped, and each step is a separate decision:

- **L0 — Phase 1.** Titles, names and URLs (plus notes and tags), ranked search. This is all that
  voice search and dictation index.
- **L1 — opt-in, pulled forward by #329.** Request and reply text, off until turned on **per
  provider**, kept local, encrypted when synced. The store and recall exist; nothing captures
  text yet. It is not encrypted on disk, and Settings says so.
- **L2 — deferred to v0.6, opt-in.** Model-made compacted chats (which also needs a model path the
  user turned on, principle 1).

L1 and L2 live in their own table and full-text index so either can be deleted whole without
touching L0. See the #62 decision record in [content.indexing.md](content.indexing.md)
(#206). That record is the L0 metadata boundary [#211](https://github.com/Anant/tekt.orbiter/issues/211)
FTS5 search depends on.

Orbiter does **not persist, log or sync transient audio, transcripts or screen frames.** Audio and
frames exist in memory only for as long as the request that needs them; the recognised text of a
voice query is used and dropped, not saved as history.

*Why:* this is what keeps the blast radius of a leak, a sync bug or a shared workspace small. A
leaked L0 entry exposes the fact that a conversation exists and what it is called. A leaked
transcript exposes everything, so content enters the index only as a separate, opt-in,
deletable layer.

*Disclosure:* Orbiter can guarantee what **it** does with captured data. It cannot guarantee what
others keep. When data leaves Orbiter, Orbiter must say that an external model provider, the
destination application (for example the chat site a dictation is inserted into) or the operating
system (for example a system speech service) may retain it under its own terms.

*Consequence:* the import report records response **field names only, never values**, so the
diagnostic the user is invited to paste into an issue cannot carry their content.

*Consequence:* a shared workspace is an index of what people are working on, not shared content.
A provider link only opens for whoever owns that session, so sharing an entry grants no access.

*Decided:* 2026-12-20, Rahul (#205, #206): "progressively… chat titles, names, urls, then text of
requests/replies, then compacted chat". L0 in Phase 1; L1/L2 deferred to v0.6 as opt-in.
The written record is [content.indexing.md](content.indexing.md) (#62). 2026-12-22, Rahul (#329): L1
earlier than v0.6, for voice recall.
*Rules out:* message text in the L0 index, MCP or a backup; L1/L2 mixed into the L0 tables; L1 turned on for all
providers at once; storing audio, transcripts or screen frames; a voice-query history.

## 3. Local by default, and local stays sufficient

Everything lives in the user's own app data. A default install has no account, no cloud, and no
telemetry. A remote server, an optional Orbiter account, or index sync may be chosen later, but
Orbiter without them is a complete product, not a trial.

*Why:* it is the reason to trust it, and it is the reason it works on a plane.

*Decided:* 2026-12-21 (#229). An Orbiter account is optional and is never required for local-only
use. Sync, when built, targets storage the user owns. The written record is
[accounts.sync.md](accounts.sync.md).
*Rules out:* an account gate on launch, save, find or organise; treating local-only as a trial;
mandatory vendor cloud lock-in.

## 4. Loopback and a paired browser, nothing wider

The companion service binds `127.0.0.1` only. Every write needs the pairing token **and** a
browser-extension caller. A web page that discovers the port can do nothing.

*Why:* the service exists so an extension can reach the app. Any wider reach is unearned.

*Consequence:* this model does not survive being exposed to a network. A remote server is a
different program with per-user credentials and TLS, not a flag on this one. See
`.manage/issue.0014.shared-workspaces.md`. Optional sign-in and index sync do not widen this
listener: OAuth uses a local loopback redirect, and sync talks from the desktop app to storage
the user chose. See [accounts.sync.md](accounts.sync.md) (#229).

## 5. Orbiter does not act without being asked

Acting requires a user request. Orbiter may open a page, and may fill in a composer, because the
user asked it to. **Destructive or sensitive actions require a separate confirmation** — anything that spends
quota or money, sends a message to a third party, deletes data, installs software, touches
password fields or excluded apps, or acts outside the app the user asked to operate. Low-risk
actions inside an app the user explicitly asked Orbiter to open run automatically with a visible
Cancel/Stop bar rather than prompting for approval on every click.

**Orbiter never automatically submits a provider's chat composer.** Dictation and insertion are not
submission: text Orbiter types or pastes stays in the composer until the user sends it themselves.

*Why:* submitting spends a message from the user's quota, in a window they may not be looking at,
in a conversation they may not have chosen. And the send control is the part of a provider's page
most likely to move, so automating it is both the riskiest and the most fragile half.

*Decided:* 2026-10-23, in conversation. "lets not prime the chat directly from the widget and hit
run, maybe if it primes it and stays put that could be useful".
*Decided:* 2026-12-20, #205. Renamed from "does not act as the user without being asked"; adds
separate confirmation for sensitive actions and the never-auto-submit rule for dictation.
*Decided:* 2026-12-25, Rahul. Low-risk clicks and keystrokes inside an app the user explicitly asked
Orbiter to open auto-run with a Cancel/Stop bar instead of per-click approval; Approve stays on
destructive or sensitive actions.
*Rules out:* pressing Enter or the send control after dictation or insertion; an "auto-send"
preference; a voice command that submits; autonomous cross-service dispatch.

## 6. Degrade loudly

When Orbiter cannot do something, it says which thing and why, and leaves the user somewhere useful.
A silent zero is a bug. An import that reads nothing reports that it read nothing. A provider page
whose composer cannot be found leaves the text in the composer unsent and says so.

*Why:* these integrations are built on endpoints and DOM that the providers change without notice.
The only sustainable posture is to fail in a way that tells the user — and the next maintainer —
exactly what moved.

## 7. The window and the service share storage, so neither may overwrite blindly

Both the UI and the companion service write the same workspace. A writer keeps what it has not
seen rather than replacing the whole of it.

*Why:* learned the hard way. A full-workspace write from the window silently dropped entries the
service had just imported, and a later batch re-added one of them without its project. Nothing
errored. See `.archive/` for the fix, and principle 6 for why it was so hard to notice.

## 8. Consent per capability and per recipient

Each capability that captures or sends something — microphone, global hotkey, text insertion into
another application, screen capture, a model call — is turned on separately, by the user, and can
be turned off separately. Consent to send to one recipient (a local model, a CLI, a named API
provider) is not consent to send to another; the recipient is shown before the first call.

While a capability is live, a **visible indicator** says so. The user can **exclude applications**
(password managers, banking, anything they choose) and Orbiter does not capture from or insert
into them.

*Why:* voice, insertion and capture reach outside Orbiter's own window. Blanket consent hides who
receives what; an indicator is the only way the user can tell, at a glance, that it is happening.

*Decided:* 2026-12-20, #205. Screen capture is Phase 1B only; Phase 1A is voice, search and
dictation with **no screen-capture permission prompt**.
*Rules out:* one switch that enables every capability; consent that carries over to a new
recipient; capture with no indicator; requesting screen-capture permission in Phase 1A.

## 9. Stop always wins

A stop command — the hotkey, the indicator, a spoken "stop", the kill switch in preferences — and
physical user intervention (the user moving the mouse, typing, or taking focus) override any agent
or model in progress. Orbiter stops at once, releases the microphone and any capture, and does not
resume on its own.

*Why:* once Orbiter listens or types into other applications, the user must be able to take control
back faster than anything can go wrong, without having to find the right window first.

*Decided:* 2026-12-20, #205. The audio/STT layer (`AudioIn`, `Hotkey`, local STT) is built fresh in
`src-tauri`; no code is reused from `sourabhsinha396/opendive` (ideas only, as are `DeskDive`,
`freefall-windows` and `opensky`).
*Rules out:* a model or agent finishing its step after a stop; automatic resume; a stop that only
mutes the indicator; competing with the user's own input.
