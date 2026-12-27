# What a re-import must mean

The import is run repeatedly, by hand, against lists that change underneath it. These are the
semantics it has to honour. The mechanism lives in `.arkitype/03-software.md`; the rules are here
because they are judgements, not implementation details, and getting one wrong destroys data.

## Identity

Two entries are the same when they share an `id`, **or** they are the same kind of entry with the
same `url`.

Ids are derived from the provider's own identifier (`claude-chat-<uuid>`, `chatgpt-<gizmo>`), so a
conversation always collides with itself across runs, and `url` catches an entry saved by hand
before the import ever ran.

## A duplicate is not an error

Re-importing is the normal case and must be cheap, safe and silent. A duplicate is reported as
`skipped` and **nothing the person set on the stored entry is changed**. A newer activity time is
taken, a changed title is taken, and a missing project link is filled in.

## Newer activity moves the entry up

The list is ordered by `updated`, so an active chat has to move even when its title and project are
the same. The time only goes forward. It is still reported as `skipped`, because it was already saved.

**A list that gives no time sends none.** The time of the import is not activity. Sending it would
put that entry at the top on every run, above the chats that were really used.

## A missing link is filled in

If the stored entry is a chat with no project, and the arriving copy names a project that exists,
the link is written and reported as `linked`. Nothing else about the entry is touched.

*Why the exception exists:* without it, every chat imported before project support existed would
stay loose forever, because a duplicate was only ever counted and discarded. Re-import is the
repair path for data already saved — that is what makes it worth running twice.

*Why it is this narrow:* a link already in place is never moved. If the user filed a chat
somewhere deliberately, an import does not overrule them.

## A link is only ever kept when its target is real

A `projectId` survives only if that project is already in the workspace or arrives in the same
batch. A link to a chat, to a project inside a project, or to nothing at all is dropped and the
chat is saved loose. Hence: **each service's projects are read before its chats.**

## Upstream renames

A title changed at the provider replaces the stored one, unless `titleEditedByUser` is set. A read
older than the row does not change its title. Opening a chat from Orbiter stamps the row with that
moment, so a rename the provider does not count as activity waits until the chat is next used there.

See `.manage/issue.0008.upstream-renames.md` and `.manage/issue.0324.reimport-recency.md`.

## Upstream deletes and archives — not yet handled, and the dangerous one

A conversation deleted at the provider stays in Orbiter forever and its link 404s. The obvious fix is
the data-loss bug waiting to happen:

> **Never reconcile on a partial sweep.** A 403 from one organization, a dropped page, a 429, an
> expired token — any of these make a list look empty or short. Deleting what is "missing" from
> such a sweep removes hundreds of good entries and reports success.

So reconciliation requires the scanner to assert *this list was walked to the end, completely*, and
even then the absentees are **marked, not deleted** — a `missingSince` date, shown greyed as "no
longer at Claude", removable in bulk by the user. The same marking mechanism is what a shared or
remote workspace needs in order to propagate a delete, so it is worth building once, properly.

Tracked in `.manage/issue.0009.upstream-deletes.md`.
