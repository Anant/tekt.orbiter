---
issue: 276
title: "[QA] Push-to-talk does not work; add listening glow indicator and mic icon UI"
state: done
opened: 2026-12-20
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/276
owner: github
arkitype: [03, 04]
prerequisites: [issue.0215.push-to-talk-hotkey.md, issue.0219.voice-ui-consent-kill-switch.md]
---

# Push-to-talk UI, mic button and listening glow

GitHub issue #276, built to the locked v3 spec in
https://github.com/Anant/tekt.orbiter/issues/276#issuecomment-7901134151. This file is our reading
of it and a record of how it was built.

## Why push-to-talk did nothing

The global chord's sink in `main.rs` only logged the edge (`eprintln!`). Nothing reached
`VoiceHost`. The chord now drives the same gesture as the mic button. Capture itself still sits
behind `os::UnavailableAudio` and `MissingStt` until #214 / #210 land, so a press today ends in
the red error state with the reason named, not in silence.

## What was built

- **One state machine for three surfaces** (`voice-ui.mjs`: `reduceVoice`, `voiceView`,
  `voiceAttrs`). Idle, arming, listening, transcribing, ready, error, denied, stopped. It is
  numbered by session: a status or level for a session the window already saw end is dropped.
- **Pill:** a fourth Mic button after New chat, Find, Projects. Selected stays the shipped fill;
  the outlined capsule is the mic's alone and only while it captures, with a second outline when
  locked. The bottom overlay is gone: its dot is now the ring on the pill and its text is the
  single line under the pill (phase, transcript, plain error, or the hotkey hint on hover).
- **Robot:** `chestLamp` rides the audio level over its shipped 1.15–5.5 range while listening
  (`voiceLamp`), pulses while transcribing (still under reduced motion), and the unlit cyan
  material takes the state colour (`voiceTint`). Halo and three echoing rings around it.
- **Circle:** the same ring, echoing rings and halo; a comet while transcribing, a check on
  ready, a shake on error, amber and still when the microphone is denied.
- **Native:** `ptt::Gesture` tells hold (release sends) from tap-to-lock (< 250 ms keeps
  listening; the next tap or Enter sends). `voice_host` streams `voice-level` at 30 Hz with the
  session id, ends a locked capture after 2.5 s of quiet or 120 s, and stops transcribing at 8 s.
  `push_to_talk_settings` returns `hint`, read from the saved chord.

## Ruled out

- The coral `#e36b5a` open-mic dot. Cyan-to-mint means listening; `#F87171` means error only
  (confirmed by Rahul, 2026-12-21).
- Registering Esc, or Esc-Esc, as a global shortcut (#219). Esc-Esc is observed in the focused
  window within 400 ms; a single Esc still closes the panel.
- Opening OS privacy settings from a denied mic. The locked requirement is that a click reopens
  Orbiter's own consent prompt.
- Re-rendering React at 30 Hz. The level is smoothed per frame into `--voice-level` and read by
  the robot through a ref.
- Partial transcripts. The line supports them, but there is no streaming STT to send them yet;
  only the final text is shown, on the ready flash, held in memory and never saved.

## Done when

The pill, robot and circle show each state in the spec's colour; hold, tap-to-lock, Enter and
Esc-Esc behave as above; and a real capture (#214, #210) ends in the mint ready flash.
