---
issue: draft
title: Cover HotkeyError::Reserved in the shared hotkey contract match
state: in-progress
opened: 2026-12-21
closed:
github:
owner: file
arkitype: [03]
prerequisites: []
---

# Cover HotkeyError::Reserved in the shared hotkey contract match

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

## Why it matters

CI cannot compile the crate's tests, so none of the four platform jobs can report a
result. Principle 6: a refusal has to name what moved. Leaving `Reserved` unmatched
hides that variant from the contract the fakes and adapters share.

## Ruled out

- A catch-all `_` arm. The next variant would compile and the contract would stay silent.
- Treating `Reserved` as a panic in this contract. The F12 chord is not reserved today,
  but the contract is about every `Hotkey` implementation, and the other typed errors
  are accepted the same way.
- Changing Linux or macOS adapters to return `Reserved`. Those backends do not yet
  refuse Orbiter's own chords; that is a separate product gap, not this compile break.
- Targeting `main`. The failure is on `dev`.

## Done when

`cargo test --manifest-path src-tauri/Cargo.toml` compiles and passes, and the PR
targets `dev`.
