# Manage

What is to be done, and the state of it, kept in the repository so the project's context travels
with the source code. GitHub is where work is taken in and tracked **for other people**; this
folder is where it stays readable to whoever — or whatever — opens the checkout next.

`ROADMAP.md` is never archived. Everything else here moves to `.archive/` when it is done.

## Naming

```
issue.NNNN.slug.md              a filed GitHub issue; NNNN is its number, zero-padded to four
issue.draft.slug.md             agreed work with no GitHub issue yet; renamed once it is filed
YYYY.MM.DD.topic.plan.md        a plan or session summary that is not a single issue
ROADMAP.md                      sequence and dependencies; never archived
```

The number is the join to GitHub. `issue.0005.code-tools-in-launcher.md` is
`https://github.com/Anant/tekt.orbiter/issues/5`.

The **file is the source of truth** for work we raised ourselves; the issue carries a copy of it so
that it reads on its own for someone who only ever sees GitHub. `.manage/manage sync <number>` pushes the
file's title and body into the issue when GitHub still holds what was last synced.

`sync` reads the issue before it writes. The body it last pushed or pulled is remembered as a hash
in `.manage/.sync-state.json` (local, not committed). Compared with that record:

- GitHub matches the file: nothing is written to the issue.
- Only the file changed: the issue is updated, as before.
- Only GitHub changed: that body is pulled into the file. The GitHub edit is not overwritten.
- Both changed, or they differ and there is no record yet: a diff is printed and sync stops with
  a non-zero status. Resolve one side, then run it again.

The record belongs to the branch that wrote it. On another branch it does not count, so checking
out an older copy stops instead of being pushed over the issue. Detached HEAD is recorded by
commit, for the same reason. A note added on GitHub after the generated footer is part of the
issue body, not discarded with the footer.

`.manage/manage sync --dry-run` prints push, pull, or stop, and does not write the file, the state, or
the issue. `owner: github` files are still skipped.

An issue someone else raised is marked `owner: github`, and `sync` refuses to touch it — their
words are the report, and the file alongside it is our reading of it. Say what you have to say
there in a comment. Edit the file, sync, and let the issue's comments carry the
conversation — the ticket has a lifecycle, the file has the thinking, and the thinking outlives
the ticket.

## Front matter

Every issue file starts with the fields that mirror the GitHub issue, plus the layer it touches:

```yaml
---
issue: 5                 # number, or `draft`
title: ...
state: open              # open | in-progress | done
opened: 2026-10-19
closed:                  # filled in when it moves to .archive/
github: https://github.com/Anant/tekt.orbiter/issues/5
owner: file              # file | github — only `file` may be overwritten by `.manage/manage sync`
arkitype: [03, 04]       # which layers it changes
prerequisites: []        # other files here that must land first
---
```

Then, in prose: what is wrong or wanted, why it matters, what has been ruled out and why, and how
anyone would know it is done. **Record what a decision rules out** — otherwise the next person
helpfully puts it back.

## Lifecycle

```
intake (GitHub, or a conversation)
  -> .manage/issue.NNNN.slug.md        state: open
  -> state: in-progress                while it is being built
  -> .manage/manage done <number>     moves it to .archive/, stamps `closed:`
```

Run these commands from the repository root.

```sh
.manage/manage status              # repository health, and what is open here
.manage/manage new 7 some-slug     # start an issue file from the template (or: new draft some-slug)
.manage/manage done 4              # close it out and move it to .archive/
.manage/manage sync [n] [--dry-run]  # push a file, pull a GitHub-only edit, or stop if both changed
.manage/manage archive "message"   # snapshot Markdown except README.md and ROADMAP.md into .archive/.manage.<stamp>/
.manage/manage clean [--dry-run]   # temporary files and caches
```

## Related

- `.knowledge/` — what is true regardless of what is built
- `.arkitype/` — how Orbit is constituted, in layers
- `.archive/` — what was done
