---
issue: draft
title: Cover HotkeyError::Reserved, unflake the FTS drop test, and skip docs-only CI
state: done
opened: 2026-12-21
closed: 2026-12-30
github:
owner: file
arkitype: [01, 03]
prerequisites: []
---

# Cover HotkeyError::Reserved, unflake the FTS drop test, and skip docs-only CI

## What

`HotkeyError` gained a `Reserved { with }` variant when push-to-talk learned to refuse
Orbiter's own shortcuts (#215). The Linux and macOS backends (#259) then compiled on
`dev`, and `cargo test` failed on every CI platform:

```
error[E0004]: non-exhaustive patterns: `Err(os::HotkeyError::Reserved { .. })` not covered
  --> src/os/mod.rs:742
```

The match is `assert_hotkey_contract` in `src-tauri/src/os/mod.rs`. It already accepts
`Unsupported`, `PermissionDenied`, `Conflict`, `Invalid` and `Backend`. `Reserved` belongs
in that same arm: registering Ctrl+Alt+Shift+F12 may fail for a platform reason, and a
named Orbiter-shortcut clash is one of the typed refusals the trait can return.

No other exhaustive match on `HotkeyError` exists in the workspace.

Once that match compiled, `macos-15-intel` failed
`index::tests::bulk_import_does_not_scan_fts_for_each_new_row`: dropping 2000 missing
ids took 256–412ms against a 200ms wall-clock cap. The test now seeds the FTS table,
asserts the missing-id lookup uses `items_fts_map` and does not scan `items_fts`,
checks the FTS and map row counts, and keeps a 2000ms ceiling so a slow shared Intel
runner can pass while an O(n²) scan still fails.

CI always starts, then a `changes` job decides whether Rust/Tauri work is needed.
A `CI Gate` check succeeds on docs, planning, and landing-site-only diffs so a
required status on `dev` or `main` cannot stick waiting for a skipped workflow.
`workflow_dispatch` still runs the full build.

## Why it matters

CI cannot compile the crate's tests, so none of the four platform jobs can report a
result. Principle 6: a refusal has to name what moved. Leaving `Reserved` unmatched
hides that variant from the contract the fakes and adapters share.

A 200ms cap on a shared Intel runner fails a lookup that is already O(1). Docs-only
pushes should not occupy four platform installers.

## Ruled out

- A catch-all `_` arm. The next variant would compile and the contract would stay silent.
- Treating `Reserved` as a panic in this contract. The F12 chord is not reserved today,
  but the contract is about every `Hotkey` implementation, and the other typed errors
  are accepted the same way.
- Changing Linux or macOS adapters to return `Reserved`. Those backends do not yet
  refuse Orbiter's own chords; that is a separate product gap, not this compile break.
- Keeping the 200ms wall-clock as the only check. Shared Intel CI has already missed it
  twice while the map lookup itself stayed a primary-key search.
- Dropping the wall-clock entirely. A regression that scanned FTS for every missing id
  would still be slow enough to miss 2000ms.
- Top-level `paths-ignore`. With a required status check, a docs-only PR never
  starts CI and waits forever for that check.
- Ignoring Markdown under `workflow_dispatch`. A manual run still builds whatever is
  on the branch.
- Targeting `main`. The failure is on `dev`.

## Done when

`cargo test --manifest-path src-tauri/Cargo.toml` compiles and passes on all four CI
platforms, docs-only changes pass `CI Gate` without Rust/Tauri builds, and the PR
targets `dev`.
