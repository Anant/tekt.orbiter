---
issue: draft
title: Remove the cargo-deny exception for the zbus advisory
state: open
opened: 2026-12-27
closed:
github:
owner: file
arkitype: [01, 03]
prerequisites: []
---

# Remove the cargo-deny exception for the zbus advisory

## What

`src-tauri/deny.toml` ignores RUSTSEC-2026-0724. zbus before 6.9.0 stops reading its connection
when a message header carries a field it does not know, so one message from any peer on the bus
cuts the program off. Orbiter has zbus 5.19.0 from two places: `tauri-plugin-single-instance`
2.5.2, and `rfd` 0.15 through `ashpd` 0.11.1. On Linux that is the single-instance check and the
portal file dialogs. Windows and macOS do not use it.

## Why it was accepted

The advisory landed on 2026-12-27 and failed `cargo-deny` on every pull request that runs it.
Neither parent has a stable release on zbus 6: the plugin's 3.0 is an alpha, and moving `rfd` alone
leaves the plugin's copy. The peer has to be in the user's own desktop session already, and the
effect is that two things stop working, not that anything is read or written. The owner accepted
the exception on 2026-12-27 so the install change and the release were not held behind it.

## Ruled out

- Dropping single-instance on Linux. Two Orbiters would write one workspace, which is the second
  trap in `CLAUDE.md`.
- Patching zbus in the lockfile to 6.9. It is a major version; the parents do not build against it.

## Done when

`cargo tree -i zbus` shows no version below 6.9.0, the `ignore` entry is gone from `deny.toml`, and
`cargo deny check` passes without it.
