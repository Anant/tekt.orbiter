---
issue: 214
title: "[W7-1.1] Windows AudioIn (fresh Rust microphone capture)"
state: done
opened: 2026-12-20
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/214
owner: github
arkitype: [03]
prerequisites: [issue.0209.os-traits-fakes-capabilities.md]
---

# Windows AudioIn

GitHub issue #214 (`W7-1.1`). This file is our reading of it, and a record of how it was built.

## What

- `src-tauri/src/os/pcm.rs` (shared, no platform code): `Converter` downmixes interleaved device
  samples to mono, resamples to 16 kHz through a Blackman-windowed sinc low-pass (cutoff at 90% of
  8 kHz when downsampling), and quantises to `i16`. State carries across callbacks, so any split
  of the input converts identically. `pipe()` hands frames to the reader through a **bounded**
  queue; when the reader falls behind, frames are dropped, `first_sample` shows the gap, and the
  audio callback never blocks. A device fault is reported after the frames already queued.
- `src-tauri/src/os/windows/audio.rs` (compiled and tested on every target): maps cpal's error
  kinds to `AudioError` by phase (opening vs. streaming), the capability rows before and after an
  `open()`, and `audio_in()`, which is `Some` only on Windows.
- `src-tauri/src/os/windows/wasapi.rs` (`#[cfg(target_os = "windows")]`): `WasapiAudioIn` opens
  the default capture endpoint in WASAPI **shared** mode, in its own mix format, via cpal 0.18.
  Dropping the stream drops the cpal stream and releases the microphone.
- The Windows capability row for `audio_in` moves from `unsupported` to `unknown` ("checked when
  listening starts"); `status_after_open` gives `available`, `missing` or `denied` once a real
  open has happened.

## Named errors

- `NoDevice`: no default capture endpoint, cpal `DeviceNotAvailable` while opening, or
  `E_NOTFOUND`.
- `PermissionDenied`: Settings › Privacy & security › Microphone blocking desktop apps makes
  WASAPI return `E_ACCESSDENIED`, which cpal 0.18 files under `BackendError`. It is recognised by
  the HRESULT (`0x80070005`, or `os error -2147024891` as cpal renders it), never by the message
  text, which Windows localises.
- `DeviceLost` for a device that goes away mid-stream; `Busy`, `Format`, and `Backend` (with
  cpal's message) for the rest. Overruns, reroutes to a new default device and a refused
  real-time priority do not end the session.
- A Windows default-microphone switch is cpal 0.18.2 WASAPI `StreamInvalidated` when a
  replacement default endpoint still exists (`DeviceNotAvailable` when none exists). cpal does
  not move the open audio client. `StreamInvalidated` during streaming raises a reopen flag;
  `WasapiStream::next_frame` drops the invalidated stream, opens the current default input
  (including `I24` mix format), rebuilds `Converter` for the new rate and channel count, and
  keeps the session `first_sample` timeline. Reopening is never done inside the cpal error
  callback. If no default input can be reopened, the session ends with `DeviceLost`.

## Ruled out

- **Any code from `opendive`** (#205, decision 2). Written fresh; cpal is a crates.io dependency,
  Apache-2.0, listed in `NOTICE`.
- **Writing audio anywhere but memory.** `os::windows::audio::tests::audio_never_leaves_memory`
  fails if the capture path mentions files, logs, prints or serde, or if any module outside
  `os/` and `voice/` handles frames; `an_audio_frame_cannot_be_serialised` fails if `AudioFrame`
  gains `Serialize`, which is how anything reaches the workspace, sync, export or import report.
- **WASAPI exclusive mode.** It would take the microphone from every other application.
- **Plain linear interpolation.** 48 kHz → 16 kHz without a low-pass folds 8–24 kHz into the
  speech band; `content_above_8_khz_does_not_fold_into_speech` guards it.
- **An unbounded queue.** A stalled reader costs dropped frames, not memory.
- **cpal on Linux and macOS for now.** On Linux it needs ALSA headers; those adapters are W7-1.x
  follow-ups and will reuse `os::pcm`.
- **Screen capture.** Nothing here touches `Capture`; no permission prompt is added.
- **Treating `StreamInvalidated` as `DeviceLost`.** That is the notification the locked WASAPI
  backend sends when the default microphone changes and another default still exists. Mapping it
  to `DeviceLost` aborted recording on a switch the issue already said should keep going.
- **Reopening inside the cpal error callback.** WASAPI is not re-entered from that thread; the
  reader reopens on `next_frame`.

## Verified

- `cargo test` on Linux: the new `os::pcm` and `os::windows::audio` tests pass, including
  `StreamInvalidated` reopen, converter retune with a monotonic `first_sample`, and `DeviceLost`
  when no replacement default can be opened.
- `cargo deny check`: advisories, bans, licences and sources ok; cpal adds duplicate-version
  warnings only (`multiple-versions = "warn"`).
- `pnpm build && pnpm test`: pass.
- `cargo fmt --check`: pass.
- `SampleFormat::I24 => build::<cpal::I24>(...)` type-checks against cpal 0.18.2
  (`f32: FromSample<cpal::I24>`), and `orbit` checks for `x86_64-pc-windows-gnu`.

## Not verified

- A real capture on Windows hardware: the Windows CI job compiles and runs the tests, but no test
  opens a microphone. To check by hand: deny microphone access in Settings and expect
  `PermissionDenied`; disable every input device and expect `NoDevice`.
