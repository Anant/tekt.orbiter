---
issue: 377
title: "Windows: Voice shortcut moves/shrinks the placed Orbiter window and steals focus"
state: done
opened: 2026-12-24
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/377
arkitype: [03, 04]
prerequisites: []
---

# The voice shortcut takes the keyboard, and the window with it

The GitHub issue is the report. This file is the reading used while fixing it.

## What was wrong

- **Focus.** tao 0.37.1 ends every window-flag change (`WindowState::apply_diff`) in
  `ShowWindow(SW_SHOW)`, which activates. Voice changes always-on-top when the microphone opens, when
  it closes, and to raise the window.
- **Size, one: the show.** `reveal_pill` called `ShowWindow(SW_SHOWNOACTIVATE)` on a window that was
  already up. For a snapped or maximised window that is a restore, to its old size and place.
- **Size, two: the focus.** The first focus runs the sizing pass, which un-maximises and applies the
  remembered size. A focus on a window partly off its screen runs `comeBack`, which moves it.
  `tests/voice-window.test.mjs` shows both on the old code.
- **Size, three: the robot.** The closed robot's window grew by 52 px for the voice row.
- **Settings.** Raising Orbiter also ran `make_room`, which can move Orbiter over.
- **Hidden windows.** tao is not told about a window shown with a raw `ShowWindow`. Its next flag
  change hid that window again, and its own `hide` would then do nothing.
- **On top, but not.** Once the window was no longer activated, `HWND_TOPMOST` stopped working. Windows
  places a window that is behind the one in use just behind it instead, and `SetWindowPos` still
  reports success. The Windows CI runner showed it: `WM_WINDOWPOSCHANGING` arrives with the
  foreground window in place of `HWND_TOPMOST`, for any class or style, however often it is asked.
  After `HWND_NOTOPMOST`, which raises without activating, `HWND_TOPMOST` holds. Wine does not do this.
- **Minimised.** Each thread has an active window of its own, and Windows can leave Orbiter's in that
  place after another app has come to the front. While it does, a minimised Orbiter comes back in
  front of everything however it is shown: `SW_SHOWNOACTIVATE`, `WS_EX_NOACTIVATE`, disabled, by
  `SetWindowPlacement`, or with `LockSetForegroundWindow`. Hidden first, it does not. Whether Windows
  leaves it so is chance, about every other time on the CI runner; the test tries until it has.
- **Hidden while maximised.** `SW_SHOWNOACTIVATE` takes such a window out of maximised. `SW_SHOWNA`
  does not, but it leaves a minimised one minimised, so `show` uses both.

Docking (#367) landed while this was open, and its two sizing causes went with it: only the floating
robot is still sized by the webview. It brought two ways back in, closed here. A maximised rail was
docked through Tauri's `unmaximize`, which activates, and a docked Orbiter moved Settings aside
whoever raised it.

## What

- `os/windows/quiet.rs` shows, raises, holds and hides by handle. The main and Settings windows go
  through `keep_on_top` on every platform; only Windows differs.
- The window ignores a focus while the microphone is open, unless voice is what brought it up.
- The target is read before the microphone opens. `os/windows/foreground.rs` remembers the last
  window in front that was not Orbiter's; the keyboard goes back there when the words are ready.
- Voice shows the window on the main thread, where the rail is docked, so the two cannot overlap.
- A lost target puts the words on the clipboard (`os::clipboard`, all platforms but Wayland).

## Ruled out

- **`WS_EX_NOACTIVATE` while Orbiter is an indicator.** tao rewrites the extended style on its next
  flag change, and a click on Stop or into Find during a capture should still work normally.
- **Finding the last window by z-order.** A window pinned on top is first there whether or not it was
  ever used, and dictating into the wrong app is worse than not dictating.
- **Giving the keyboard back at the press.** The mic button or key held in Orbiter would lose its
  release.
- **Refusing to listen when there is nothing to type into.** The words may be a command to Orbiter.
- **Putting the user's clipboard back.** The text has to be there when they paste, and nothing says
  when that was. There was no clipboard code to build on. The message says that it was copied.
- **Copying from a password field, or after a stop.** One is a refusal, the other a cancel.
- **Growing the robot's window for the voice row.** It is a move and a resize on every press.
- **Clearing the active window** with `SetActiveWindow` or `SetFocus` of nothing. Neither does.
- **A tap of Alt to be allowed the foreground, in the test.** It opens the window's own menu, whose
  loop its thread then never leaves. A mouse input that moves nothing gives the same permission.
- **Checking the window order as soon as the other app is the foreground window, in the test.** That app
  raises itself from its own loop some milliseconds later, over Orbiter: eleven times in 300 rounds.
  The test waits for its loop to come round.
- **Trusting `SetWindowPos`.** It says yes and does something else. `set_topmost` reads the style back.

## Done when

- `quiet::tests` passes on the Windows CI job: real windows, no change of foreground or frame. It passed
  150 times in a row there.
- The manual check below passes on a real desktop.

## Manual Windows check

CI has no microphone, no real shortcut and no second app with a caret.

1. Dock Orbiter, open Settings beside it, focus Notepad. Hold the voice shortcut, speak, release. The
   text lands in Notepad, its title bar never greys, Orbiter stays in front while it listens, and
   neither window has moved or changed size.
2. The same with Orbiter behind a maximised Notepad, hidden, and minimised.
3. Click into Orbiter, then dictate with the shortcut and with the mic button: the text goes to the
   window used before it. Repeat after closing that window: the message says there was no other app.
4. While it transcribes, click another app. The message says it was copied, and Ctrl+V pastes it. It is
   not in the Win+V history.
5. Focus a password field and dictate: nothing is typed or copied.
6. The floating robot, resized by its grip and hanging partly off an edge: dictate with it closed, then double-click it to hide it.
