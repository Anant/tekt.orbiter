# Content indexing — #62 decision record

What Orbiter may index, in which step, and what stays forbidden until a later step is
built. Principle 2 in [orbit.principles.md](orbit.principles.md) is the rule; this note
is the decision that scopes [#62](https://github.com/Anant/tekt.orbiter/issues/62).

Written under [#206](https://github.com/Anant/tekt.orbiter/issues/206) (`W7-0.2`), after
[#205](https://github.com/Anant/tekt.orbiter/issues/205) put the stepped L0/L1/L2 plan
into principle 2 (PR #238). This record is the metadata boundary
[#211](https://github.com/Anant/tekt.orbiter/issues/211) FTS5 search depends on.

*Decided:* 2026-12-20, Rahul (#205, #206): "progressively… chat titles, names, urls,
then text of requests/replies, then compacted chat".

*Updated:* 2026-12-22, Rahul ([#329](https://github.com/Anant/tekt.orbiter/issues/329)): L1 is
pulled forward for voice recall, ahead of encryption. Its store, its per-provider switch and
recall are built. Nothing captures message text yet. L0 and L2 are unchanged.

## The decision

Phase 1 voice search and dictation index **titles, notes and tags only**, together with
the other L0 fields below. Message text is **deferred to v0.6 as opt-in L1/L2**. It is
**not permanently ruled out**.

Each step is a separate decision. Landing L0 does not open L1. Landing L1 does not
open L2.

| Step | When | What is indexed | Consent |
| --- | --- | --- | --- |
| **L0** | Phase 1 | Titles, names, URLs, notes and tags. Ranked search. | Default. This is the whole index. |
| **L1** | Pulled forward (#329) | Request and reply text | Opt-in **per provider**. Kept local. Encrypted when synced. |
| **L2** | v0.6, deferred | Model-made compacted chats | Opt-in. Also needs a model path the user turned on (principle 1). |

L1 and L2 live in their **own table and full-text index**, separate from L0, so either
layer can be deleted whole without touching L0.

## L0 — Phase 1 (the #211 boundary)

Ranked search, including voice search, may use only:

- conversation and project **titles**
- project and account **names**
- **URLs**
- the user's own **notes**
- **tags**

Ids, dates, provider, kind, parent and pin state stay index metadata. They are not
message text.

#211 (`items_fts` and `index::search`) indexes this L0 set. Today's substring search
already covers URL, provider, title, notes and tags; FTS5 must keep that coverage.
Provider conversation bodies are not columns, not FTS fields, and not fallback text.

Tiers used by the #158 parity notes map onto this plan as:

- **T0** (title, id, link, dates, kind, parent, account, names) is L0.
- **T1** (counts derived without keeping text) is still a separate ruling (D2). A count
  is not L1.
- **T2** (message bodies, artifact bodies, attachments) is L1/L2 material. In Phase 1
  it stays forbidden.

## L1 and L2 — opt-in

L1 is `src-tauri/src/message_text.rs` (#329). The rules it keeps:

- Consent is a row in `message_text_providers`, not a workspace setting. A backup or a stale
  window save cannot carry it.
- Every insert is refused by a database trigger while that provider is off.
- Turning a provider off deletes its text, rebuilds the text index, zeroes the freed pages and
  truncates the write-ahead log. If another process stops that finishing, the answer says so.
- MCP, the companion service, Find and backups never read it. Turning text on does not turn it
  on for them.
- Recall names its source chats and says how much text was searched, or that none was.

It is stored in plain SQLite. The roadmap's position is still encryption before message text;
#329 lets this start earlier and tracks encryption alongside it.

**L1** is the text of requests and replies. It is off until the user turns it on for
**one named provider**. Turning it on for ChatGPT is not turning it on for Claude.
The text stays on this machine. If a later sync path copies it, that copy is
encrypted on the client before it leaves; see [accounts.sync.md](accounts.sync.md)
(#229).

**L2** is a model-made compacted chat. It needs L2 consent **and** a model path from
principle 1. A default install still makes zero model calls.

Everywhere outside `message_text.rs`, code and tests continue to treat T2 as
forbidden: scanners keep titles, ids, links and timestamps; a message body on a list
row is ignored; MCP and the public index drop `messages`, `content` and `body`.

## What #62 still holds

[#62](https://github.com/Anant/tekt.orbiter/issues/62) asked whether, how and where
Orbiter saves full chat content and archives what the person has organised. This
record answers the **index** half:

1. May Orbiter store message content at all? **Not in Phase 1.** In v0.6, yes, as
   opt-in L1/L2, per provider for L1.
2. Consent and privacy: L1/L2 stay local; encrypted when synced. A shared workspace
   remains an L0 index (principle 2).
3. Capture mechanism, archive target and format, retention against a provider delete
   (#9), and the browsable map of what was captured: **still open on #62**, for v0.6.
   This record does not choose them.

#62 stays open. Re-scoping it to v0.6 is a comment on that issue after this record
merges, with a link here. This change does not close #62.

Move-chat (D3 under #62) is a separate, still-open question: a transient in-browser
handoff is not L1 storage.

## Ruled out

- Message text in the Phase 1 index, including voice search and dictation.
- L1 or L2 mixed into the L0 tables or the L0 FTS index.
- L1 turned on for every provider by one switch.
- Treating "deferred to v0.6" as "never".
- Treating this record as permission to store T2 outside the L1 tables, or while a provider is off.
- Consent for L1 kept in workspace settings, where a restore or a merge could turn it on.
- Closing #62 from this change.
- Persisting, logging or syncing audio, transcripts or screen frames (principle 2).

## Phase 1 enforcement (T2 still forbidden)

Verified against the tree this record landed on. These checks fail if a scanner or
the index starts keeping conversation bodies:

- `browser-extension/providers/shared.js` — scanners read titles, ids and timestamps,
  never message content.
- `tests/providers/gemini.test.mjs` — a message body on a chat row is not stored.
- `tests/providers/grok.test.mjs` — a `response` body on a conversation row is not
  stored.
- `tests/providers/copilot.test.mjs` — `messages` on a history row are dropped.
- `src-tauri/src/service.rs` `workspace_item` — a browser save copies L0 fields only.
- `src-tauri/src/index.rs` `public_item` — MCP/list/search output is an allowlist;
  `messages` and `content` are dropped (`a_public_item_keeps_the_index_and_drops_everything_else`).
- `src-tauri/src/mcp.rs` — tools refuse argument names that exist to carry a
  transcript (`messages`, `content`, `body`).

## Related

- [#62](https://github.com/Anant/tekt.orbiter/issues/62) — content capture and archive;
  this is its indexing decision. Re-scope to v0.6 after merge; do not close here.
- [#205](https://github.com/Anant/tekt.orbiter/issues/205) — principle 2 and the PRD
  L0/L1/L2 wording this record follows.
- [#206](https://github.com/Anant/tekt.orbiter/issues/206) — the work that wrote this
  record.
- [#211](https://github.com/Anant/tekt.orbiter/issues/211) — FTS5 search over the L0
  metadata boundary set here.
- [orbit.principles.md](orbit.principles.md) principle 2
- [accounts.sync.md](accounts.sync.md) — optional sync; L1/L2 copies encrypted
  on the client (#229)
- [docs/PRD.md](../docs/PRD.md) §5 P2
