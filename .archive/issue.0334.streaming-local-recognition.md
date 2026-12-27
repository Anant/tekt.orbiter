---
issue: 334
title: "[N15] Streaming local recognition, endpointing, scaled timeouts"
state: done
opened: 2026-12-22
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/334
owner: github
arkitype: [03]
prerequisites: [331]
---

# Local recognition that keeps up with the speaker

GitHub issue #334 (`N15`). This file is our reading of it, and a record of how it was built.

## What was wrong

- The preview decoded the last eight seconds every half second. Words older than that left the
  screen, and the first could not appear before 500 ms plus a decode.
- Transcription was given up on after 8 s, whatever the recording's length, and one can last 120 s.
- A longer limit alone would not have helped. Moonshine tiny given 134 s in one piece took 120 s and
  returned one phrase in a loop. Nobody saw that, because the limit hid it.

## What was built

- `voice/endpoint.rs`: voice activity from loudness against a learned noise floor.
- `voice/live.rs`: each sample goes in once. A finished utterance is recognised once and kept; only
  the open one is read again. A word shows once two readings agree on it.
- `voice/partial.rs`: only the worker and its events. It loads the model as listening starts.
- `voice/deadline.rs`: 8 s plus the length of the recording. OpenAI's upload gets the same limit,
  and never less than the 21 s every other model request has.
- The event the window receives is unchanged.

## Done when

- [x] Recognition is incremental, with voice-activity endpointing. See the first item ruled out.
- [x] The timeout scales with recording length.
- [x] First words within 500 ms of speaking: median about 440 ms, p95 504 to 546 ms, 19 of 24
  under 500 ms, on synthesized speech. A microphone, a laptop and more speakers are still to be tried.

## Ruled out

- **A streaming model (sherpa-onnx `OnlineRecognizer`), for now.** Five were measured. None showed a
  word before 660 ms at the median, and the nearest has no licence we could confirm. Each is also a
  second download. The figures are in [local-stt.md](../.arkitype/research/local-stt.md). `Live`
  is the only place that would change if a better one appears.
- **A neural voice detector (Silero).** It needs a model file, and no weights are bundled.
- **Gating audio on voice activity.** Quiet speech would vanish. The detector only decides where to
  cut, and a recording in which it hears nothing is still recognised.
- **Cutting short recordings at pauses for the final text.** "Open my plan … in ChatGPT" would gain a
  full stop in the middle, and the grammar would read two sentences. 15 s or less goes in whole.
- **Holding what follows a forced cut to the minimum for a new utterance.** It is the end of a word
  already being spoken. Released 60 ms after a cut, a recording lost that end without an error.
- **A longer limit for every model request.** Only the caller knows how much it uploads, so the limit
  is an argument of `post_multipart`. `post_json` and `get_json` keep 21 s.
- **Showing the first reading.** It is often a guess. Two must agree.
- **Ending a recording at a pause.** Release, tap or the locked capture's own silence rule still
  decide that. Endpointing only divides the work.

## Not in this

- Hosted engines still receive one upload after release (N16). They get the longer limit.
