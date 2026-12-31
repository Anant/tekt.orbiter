---
issue: draft
title: Unflake empty-find FTS tests on slow macOS Intel CI
state: done
opened: 2026-12-21
closed: 2026-12-30
github:
owner: file
arkitype: [03]
prerequisites: []
---

# Unflake empty-find FTS tests on slow macOS Intel CI

## What

On `dev` commit `4980316`, GitHub Actions run `50719172594`, job `macos-15-intel`,
`cargo test` failed `index::tests::empty_find_does_not_recheck_the_fts_index`.
Empty find over 10,000 chats took 122ms against `open_ms < 100`. The panic text
already named the popup budget as 200ms, so the 100ms cap was tighter than the
product wait it claimed to protect.

The same class of flake was already fixed for
`bulk_import_does_not_scan_fts_for_each_new_row`: that test now asserts the
missing-id lookup uses `items_fts_map` and does not scan `items_fts`, then keeps
a 2000ms ceiling so a slow Intel runner can pass while an O(n²) scan still fails.

Empty find is the recent list. `search` with empty text returns `list_hits`
before `ensure_search`, so it reads `items` and never compares or rebuilds
`items_fts`. The test should prove that, not time a shared runner.

`an_empty_search_of_a_long_history_stays_within_the_popup_budget` still asserts
`open_ms < 200` on the same 10,000-row empty find. 122ms already used most of
that budget on the runner that failed the 100ms check.

Stop and cancel tests in `session.rs`, `voice_host.rs`, `voice/route.rs` and
`assist/mod.rs` assert that `stop` returns in 100ms or 200ms while workers wait
60s. Those caps can miss on a loaded Intel runner even when stop did not wait.

## Why it matters

A wall-clock miss on a correct empty find blocks every macOS Intel CI job.
Principle 6: the test has to name what moved. Timing a 10,000-row list does not
say whether FTS was rechecked.

## Ruled out

- Raising `open_ms < 100` to 200ms and leaving wall-clock as the only check. The
  same runner already took 122ms; 200ms is still a shared-runner budget.
- Dropping every timing print. The ignored FTS benchmark and the popup-path
  eprintln still record cost for a human; they are not the pass/fail.
- Changing empty-find product behaviour. The recent list already skips FTS.
- Editing vendored `freefall-gate` timing tests. `cargo test` of the `orbit`
  package does not run those crate tests.
- Targeting `main`. The failure is on `dev`.

## Done when

`empty_find_does_not_recheck_the_fts_index` fails if empty find scans, rechecks
or rebuilds `items_fts`, without a sub-200ms wall-clock cap; the sibling popup
empty-find test no longer fails a slow Intel runner for the same reason; other
tight stop/cancel caps in `src-tauri` tests are generous enough that a 60s wait
still fails; `cargo test --manifest-path src-tauri/Cargo.toml` passes; and the
PR targets `dev`.
