---
issue: draft
title: Live voice transcript stays in the Voice bar while speaking
state: done
opened: 2026-12-25
closed: 2026-12-26
github:
owner: file
arkitype: [03, 04]
prerequisites: []
---

# The words being spoken have to be visible before they commit

Rahul (`t587u`): while dictating or speaking a voice command, the text is not
shown anywhere until it is already committed.

## What was wrong

- Local streaming STT (#334 / #375) already emits `voice:partial-transcript`.
  The window dropped a partial that arrived before `voice-status` named the
  session, and `nextTranscript` refused every event whose session was still
  unknown.
- The Voice bar then cut the preview to the last 86 characters.
- Holding the mic for 550 ms opens the Guide drawer. The bar then showed the
  drawer status in a 32 px row, and the live words sat only in that drawer.
- Hosted engines still upload once after release (#334, N16). They have no
  interim words; the bar still has to say Listening and Transcribing, with Stop.

## What

- Keep a partial that arrives during arming, listening or transcribing, including
  before the session id is known.
- Paint the full live text in the main Voice bar, wrapping and scrolling, with
  Stop still on that row. The drawer may repeat it; it is not the only place.
- Hosted capture keeps the listening and transcribing lines in that same bar.

## Ruled out

- Streaming a hosted engine by uploading overlapping chunks. That spends the
  user's key on every pause, and #334 left hosted as one upload after release.
- Showing the first local reading. Two readings still have to agree (#334).
- Taking the keyboard or calling `set_always_on_top` to make the bar visible
  (#377 / #378). The existing quiet show and `keep_on_top` stay as they are.
- Growing the robot window for a taller transcript. The row already covers part
  of a closed robot.

## Done when

While speaking, the Voice bar shows the words heard so far (local) or the
listening / transcribing line (hosted), readable, with Stop. `pnpm test` covers
the session race, the untruncated bar line, and that Windows still does not
call `set_always_on_top` on the voice path.
