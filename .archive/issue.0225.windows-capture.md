---
issue: 225
title: "[W7-1.12] Windows Capture with per-app exclusions (screen capture starts here)"
state: done
opened: 2026-12-21
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/225
owner: github
arkitype: [03]
prerequisites: [issue.0207.freefall-arkitype-extract.md, issue.0208.third-party-licence-scaffolding.md, issue.0209.os-traits-fakes-capabilities.md]
---

# Windows capture with per-app exclusions

GitHub issue #225 (`W7-1.12`, Phase 1B). Our reading of it, and how it was built.

## What

- `src-tauri/src/os/capture.rs` (shared, every OS): `AssistCapture`, the only way to reach a
  platform capture backend, and `Exclusions`.
  - Assist only: the backend is opened by `enable_assist`, nothing else. Before that every capture
    is `AssistOff` and the OS capture API is never touched, so Phase 1A cannot prompt.
  - Permitted targets only: `permit` / `revoke`; anything else is `NotPermitted`.
    `disable_assist` drops the backend (ending every WGC session) and every grant.
  - Exclusions fail closed: owners are read before and after the grab and checked both times. An
    unloaded or unreadable list, an owner whose app cannot be named, an empty owner list, or a
    backend that cannot enumerate is `ExclusionUnknown`. A window that changed hands during the
    grab is `TargetGone`. The frame is dropped on every one of those paths.
  - `CaptureFrame` has no `Serialize`, its `Debug` prints only the size, and a source scan test
    keeps files that name it away from the filesystem, serde, printing and Tauri.
- `src-tauri/src/os/windows/capture.rs` (every OS): the decisions as pure functions — WGC
  availability (session 0, build < 18362, `IsSupported`), HRESULT to named error, the Windows 10
  background case, readback with the all-zero dual-GPU check, and window/display owners.
- `src-tauri/src/os/windows/wgc.rs` (Windows only): the Win32/WGC reads and one frame per session,
  with the D3D11 device made on the DXGI adapter that drives the target's monitor.
- `CaptureError` gained `AssistOff`, `NotPermitted`, `ExclusionUnknown`, `ApiUnavailable`,
  `Background`, `GpuMismatch` and `NoFrame`.
- Adapted from Freefall at `67d3757` (MIT): see NOTICE. Headers carry the copyright.

## Why it matters

Capture is the first thing Orbiter takes from outside its own window without the user typing it.
Principle 8 says it is per capability, with exclusions the user controls; issue #205's locked
decision 3 says Phase 1A shows no screen-capture prompt at all.

## Ruled out

- Probing WGC from the capability report. Windows' capture row is `unknown` until assist is on;
  checking would touch the capture API in Phase 1A.
- Blacking out an excluded window inside a display frame. A display with an excluded app on it is
  refused outright; a partial mask is a frame that can still be wrong.
- Keeping capture sessions open between frames (Freefall does, for its border). A cached last frame
  is exactly what a failure must never return.
- Falling back from a window to its monitor, or from the display's GPU to another without saying
  so. Both fail with a named error.
- Treating an all-zero BGRA buffer (alpha 0) as a black screen: the compositor never produces it;
  WGC does when the device sits on the wrong GPU.
- Writing frames anywhere: disk, logs, workspace, sync.

## Done when

- [x] A failed capture gives an error and never a wrong frame.
- [x] Dual-GPU case handled (device on the display's adapter; DXGI device errors and all-zero frames
      are `GpuMismatch` naming the adapter).
- [x] Per-app exclusions enforced, failing closed.
- [x] Screen permission asked only when the user enables assist (`enable_assist` is the only opener).
- [ ] Observed on a real Windows 10 and Windows 11 machine, including a hybrid-GPU laptop. Not done:
      see `.arkitype/agent.local.md`.
- [ ] Wired to the assist toggle in the window and the exclusion list in preferences (later W7-1.x).
