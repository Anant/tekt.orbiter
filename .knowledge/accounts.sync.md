# Accounts and sync — #229 decision record

What an Orbiter account is for, and how optional index sync respects local-first
principles 3 and 4. Principles 3 and 4 in [orbit.principles.md](orbit.principles.md)
are the rules; this note is the decision that scopes
[#229](https://github.com/Anant/tekt.orbiter/issues/229).

Written under #229 (`W7-2.1`). Sign-in is [#230](https://github.com/Anant/tekt.orbiter/issues/230)
and [#232](https://github.com/Anant/tekt.orbiter/issues/232). Index sync is
[#231](https://github.com/Anant/tekt.orbiter/issues/231). The L0/L1/L2 index
boundary stays in [content.indexing.md](content.indexing.md) (#62, #206).

*Decided:* 2026-12-21 (#229). An Orbiter account is optional. Local-only stays a
complete product. Sync, when built, writes to storage the user owns.

## The decision

Orbiter without an account, without a remote server, and without sync is the
product. An account exists so a later, opt-in path can name the person to a
sync target or a shared orbit. It is never a gate on launch, save, find,
projects, import, voice search, or dictation.

| Mode | Account | Storage | What the user can do |
| --- | --- | --- | --- |
| **Local-only** (default) | None | App data on this machine | The whole product. Works on a plane. |
| **Signed in, no sync** | Optional identity | Still local | Same product. Sign-in alone copies nothing off the machine. |
| **Sync** | Optional; not required for every target | User-owned store the user pointed at | Local index remains the working copy. Sync is a copy. |

A default install still has no account, no cloud, and no telemetry (principle 3).
Choosing an account later does not turn local-only into a trial.

## What an Orbiter account is for

An **Orbiter account** is an optional identity the person creates by signing in
with a provider they already have (Google, Microsoft, GitHub first; Apple,
LinkedIn and Meta only after each provider review). It names the person to
Orbiter. It does not replace, wrap, or bill the AI subscriptions Orbiter
launches.

It is **not**:

- a ChatGPT, Claude, Grok, Gemini or Copilot account. Those stay in the
  browser session the user already has. Index rows may later record which
  provider account an entry came from ([#31](https://github.com/Anant/tekt.orbiter/issues/31));
  that facet is not an Orbiter login.
- a model-billing identity (principle 1). Sign-in never supplies an API key,
  never falls back to one, and never mixes with the three opt-in model paths.
- a requirement for the companion service, Orbiter Link pairing, local MCP, or
  backup export/import. Those stay local.

Account identity is kept separate from AI billing, as
[#230](https://github.com/Anant/tekt.orbiter/issues/230) requires.

## Local-only stays complete

Principle 3: everything lives in the user's own app data. A remote server may
be chosen later, but Orbiter without one is a complete product, not a trial.

That sentence still holds after accounts and sync exist:

1. First run never asks the user to sign in, create an account, or pick a
   cloud.
2. Every core workflow — New chat, Find, Projects, save, import, backup,
   pairing, local MCP — works with the account controls unused and hidden
   until the user opens them.
3. Signing out, revoking tokens, or losing the network leaves the local index
   intact and usable.
4. Backup export/import remains a complete way to move work between machines
   (PRD R7). Sync is an additional convenience, not a replacement.

A hosted or managed target, if one is offered later
([#59](https://github.com/Anant/tekt.orbiter/issues/59)), is a choice beside
the user's own storage. It is never the default, never required, and never the
only way to keep using Orbiter.

## Sync respects principles 3 and 4

[#231](https://github.com/Anant/tekt.orbiter/issues/231) syncs the **index** to
storage the user owns, adapting
[#52](https://github.com/Anant/tekt.orbiter/issues/52),
[#53](https://github.com/Anant/tekt.orbiter/issues/53),
[#54](https://github.com/Anant/tekt.orbiter/issues/54),
[#59](https://github.com/Anant/tekt.orbiter/issues/59) and
[#73](https://github.com/Anant/tekt.orbiter/issues/73).

Rules that keep that inside principles 3 and 4:

- **The local index stays the working copy.** SQLite in app data is what Find
  reads. A missing, stale or unreachable remote does not empty the local
  product (principle 6: say that sync failed).
- **The target is user-owned storage.** The person's own S3 bucket, a folder
  they already sync (OneDrive, iCloud, Google Drive —
  [#60](https://github.com/Anant/tekt.orbiter/issues/60)), or another store
  they control. Credentials for that store stay on the machine, in the OS
  keychain or the equivalent secure store (#73). They are never sent to Anant
  and never written into the snapshot.
- **Phase 2 sync is L0.** Titles, names, URLs, notes and tags. No message
  text. The format is versioned so later L1/L2 can be added without breaking
  older clients; deletes are tombstones; conflict handling is defined (#231).
- **Future L1/L2 copies are encrypted on the client** before they leave the
  machine ([content.indexing.md](content.indexing.md), principle 2). The
  remote holds ciphertext the user's other devices can open. Orbiter does not
  keep a vendor-side key that can read those copies.
- **Zero mandatory vendor cloud lock-in.** No Anant-hosted service is required
  to sign in (#230) or to sync. A managed bucket, if built, is optional.
- **The companion service stays loopback** (principle 4). Sync is the desktop
  app talking to storage the user chose. It is not a bind-address flag on
  `127.0.0.1`, and it does not widen the pairing-token + extension-caller
  model. A remote shared-workspace server remains a different program with
  per-user credentials and TLS
  ([issue.0014](../.manage/issue.0014.shared-workspaces.md)).
- **Audio, transcripts and screen frames are never synced** (principle 2).

OAuth loopback redirect for native sign-in is a local callback on this
machine. It is not a public listener and does not change principle 4.

## OAuth sign-in scopes (#230, #232)

Sign-in is **identity only**. It is a separate consent from local-only
operation, from connecting a sync target, and from any model path
(principle 8: consent per capability and per recipient).

[#230](https://github.com/Anant/tekt.orbiter/issues/230) — Google
([#163](https://github.com/Anant/tekt.orbiter/issues/163)), Microsoft
([#164](https://github.com/Anant/tekt.orbiter/issues/164)) and GitHub:

- Native OAuth with PKCE and a loopback redirect. No client secret in the
  desktop app. Works without any Anant-hosted service.
- Scopes stay at identity: OpenID Connect `openid`, `email` and `profile`
  (or the provider's equivalent, for example GitHub `read:user` and
  `user:email`). No Drive, Files, Mail, Calendar, repo, or other data scopes
  on the sign-in consent screen.
- Tokens live in the OS keychain. Revocation works. Signing out deletes the
  local tokens.
- A refresh token, when the provider issues one, is for keeping that identity
  session. It is not permission to read the user's cloud files.

[#232](https://github.com/Anant/tekt.orbiter/issues/232) — Apple
([#167](https://github.com/Anant/tekt.orbiter/issues/167), after
[#162](https://github.com/Anant/tekt.orbiter/issues/162) notarization),
LinkedIn and Meta: same identity-only rule. Each ships only after its
provider review clears. Apple Hide My Email is accepted as the identity
address; Orbiter does not demand a personal mailbox.

Connecting Google Drive, OneDrive, or another store as a **sync target** is a
later, separate consent that names that recipient. Sign-in with Google is not
consent to read Drive. Sign-in with Microsoft is not consent to read OneDrive.

ChatGPT ([#165](https://github.com/Anant/tekt.orbiter/issues/165)) and Claude
([#166](https://github.com/Anant/tekt.orbiter/issues/166)) sign-in stay
deferred. Provider launch continues to use the browser session the user
already has.

## Separation from local-only operation

| Surface | Local-only | After optional sign-in |
| --- | --- | --- |
| Launch, Find, Projects, save, import | Works | Unchanged |
| Companion service and Orbiter Link | Loopback + pairing | Unchanged; still no account |
| Model calls | Zero by default (principle 1) | Still zero unless the user turned a model path on |
| Index location | App data | App data; sync is a copy if the user turned it on |
| Network | None required for core use | Identity provider during sign-in; sync target only if sync is on |

The first-run path never blocks on an account. Preferences may offer sign-in;
they do not require it. An unpaired, signed-out install is a finished product.

## What #229 still holds open

This record answers what an account is for and how sync stays inside
principles 3 and 4. It does **not** choose:

- the exact versioned sync schema, tombstone layout, or conflict UI (#231);
- which user-owned targets ship first among S3, a shared folder, and others
  (#52, #60, #73);
- whether a managed bucket (#59) is offered, beyond ruling it out as
  mandatory;
- shared-workspace membership, overlay vs shared notes, or a remote server
  (#14, #16);
- L1/L2 capture and archive (#62).

Those stay on their own issues. #230, #231 and #232 stay open; this change
does not close them.

## Ruled out

- Requiring an Orbiter account to launch, save, find, organise, import, pair,
  or dictate.
- Treating local-only as a trial, a demo, or a degraded mode.
- An Anant-hosted service as a requirement for sign-in or for sync.
- Mandatory vendor cloud lock-in; a managed bucket as the only target.
- Bundling Drive, Files, Mail, repo or other data scopes into identity
  sign-in.
- Using an Orbiter account as model billing, or mixing it with principle 1
  paths.
- Confusing an Orbiter account with a provider account on an index row (#31).
- Syncing message text in Phase 2; syncing L1/L2 without client-side
  encryption.
- Widening the companion service beyond loopback to make sync or sign-in work.
- Persisting, logging or syncing audio, transcripts or screen frames.
- Closing #230, #231, #232, #62 or #14 from this change.

## Related

- [#229](https://github.com/Anant/tekt.orbiter/issues/229) — this decision.
- [#230](https://github.com/Anant/tekt.orbiter/issues/230) — OAuth sign-in:
  Google, Microsoft, GitHub. Depends on this record.
- [#231](https://github.com/Anant/tekt.orbiter/issues/231) — index sync to
  user-owned storage. Depends on this record.
- [#232](https://github.com/Anant/tekt.orbiter/issues/232) — Apple, LinkedIn,
  Meta sign-in after provider review. Depends on #230.
- [#62](https://github.com/Anant/tekt.orbiter/issues/62) /
  [content.indexing.md](content.indexing.md) — L0 now; L1/L2 encrypted when
  synced.
- [#14](https://github.com/Anant/tekt.orbiter/issues/14) — shared workspaces;
  remote is a different program (principle 4).
- [orbit.principles.md](orbit.principles.md) principles 3 and 4
- [docs/PRD.md](../docs/PRD.md) §5 non-goals and P2
