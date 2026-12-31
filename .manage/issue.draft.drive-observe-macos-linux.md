---
issue: draft
title: "Drive reads and acts in windows on Linux (X11) and macOS"
state: in-progress
opened: 2026-12-30
closed:
github:
owner: file
arkitype: [03]
prerequisites: [336, 338]
---

# Drive reads and acts in windows on Linux (X11) and macOS

The loop of #338 ran on Windows only. #336 built the readers for the other two and left them
unconnected. This connects them.

## What

- `platform::READS_WINDOWS` is gone. `platform::drive_ready()` answers for this session, now: yes on
  Windows and on X11, yes on macOS with both permissions, otherwise the reason. It is asked before
  consent and before a model is sent anything, and it opens no system prompt.
- **Linux (X11)** uses the hands it had. Their hit test now asks AT-SPI the way the tree was read.
- **macOS** had no hands at all, so observing alone would have sent the window to a model and then
  refused every step. `os/macos/drive.rs` adds them: a listen-only event tap for the user's own input,
  the live control from AX, and Quartz events.
- **The rules of #338 are the same code on all three.** Routine steps count down with Cancel, and
  risky or unknown ones ask. Two things were added to them:
  - On a Mac, Command is what Control is elsewhere: Command and S counts down, Command and W, Q, Return
    or Backspace ask. Command and O asks, because in Finder it opens whatever is selected.
  - "element" is what both new readers say for a role they do not know. It was on the list of known
    harmless roles, so a control nobody recognised could count down. It asks now.

## Why it matters

True North 3 and 4: Orbiter acts from the accessibility tree, and it does so on all three systems.

## What was learned

`assist/drive/live.rs` runs the whole loop against real GTK 3 and GTK 4 windows, with only the model
and the user scripted. It found what the fakes could not:

- **GTK 4 never says ENABLED.** It takes SENSITIVE away from a control that cannot be used. Asking for
  both refused every step in every GTK 4 app.
- **GTK 4 hit tests answer with parts it lists nowhere.** Inside a text field it names an unlisted
  piece without a role. The field it belongs to is the control.
- **The label in a greyed-out GTK 4 button looks usable.** Its parent is asked too.
- **A WebKitGTK page belongs to another process.** Looking for the focus refused the whole window over
  it, so nothing could be typed in the app around the page. The page is skipped, as the tree does.
- **X11 can only type what the keyboard has a key for.** "café" on a US layout stopped at "caf". The
  whole text is checked first, and refused whole.

## Paste always asks

Rahul, 2026-12-31, on the review of PR 440: a paste puts the clipboard on the screen, and the next look
sends it to the model. #338 let Control and V count down. Now no paste does, on any system.

- **What counts as one.** V with Control or Command, whatever else is held; a control named Paste, in
  the languages of the word lists; an icon inside such a button; a middle click in a text field, which
  on X11 pastes what was last selected.
- **The prompt** asks "Paste what is on your clipboard into the window … of …?" with the title and the
  app. Cancel has the keyboard, so Enter stops Drive. No answer in 30 seconds is a no.

## Ruled out

- **Showing what is on the clipboard in the prompt.** It would put a copied password on the screen, and
  in the log of steps, to ask whether to.
- **Asking only when the clipboard looks private.** Orbiter would have to read it, and would be wrong
  about it in silence.

- **One constant per operating system.** Whether Drive works depends on the session (Wayland) and on
  permissions (macOS), and both can change while Orbiter runs.
- **Reading on Wayland without acting.** Wayland lets nobody list or type into another app's window.
  The scene would go to a model for steps that can never run. Drive opens apps there and says why.
- **Asking for the macOS permissions from Drive.** It names the setting to turn on (principle 8).
- **Starting on macOS without Input Monitoring.** The tap can be made without it and then hears no
  keys, so Escape and typing would not stop Drive.
- **Going on while an app has secure input on.** A password field, or a terminal with Secure Keyboard
  Entry, keeps every key from the tap, permission or not. Drive does not start, and stops if it begins.
- **Key codes from a US keyboard for letters.** On a French one the code for Z types W, and Command
  and W closes the window. The key is found by what it types, or the step is refused.
- **Watching the tap time out and turning it on again.** What happened in between is unknown. Drive
  stops.
- **Pictures on Linux and macOS.** There is no capture there yet, so a window with too few controls
  stays that way, and the consent does not mention a picture.
- **Menus and pop-ups outside the front window on macOS.** They are not in the tree that was read, so
  a click on one is refused as changed.

## For Rahul to decide

- **A hidden field in GTK 4 that is not a `GtkPasswordEntry`** looks like any other (#336), so Drive can
  click and type in it unless its name says what it is. Asking there means asking for all typing in
  GTK 4 apps.

## Done when

- [x] The whole loop runs against real GTK 3 and GTK 4 windows on X11: it reads, clicks, types, counts
      down for routine steps, asks for Delete, and touches nothing after Cancel, on a greyed-out button
      or on a password field. `cargo test -- --ignored drive::live` in an isolated Xvfb and D-Bus
      session with a window manager.
- [x] macOS is type-checked for Apple silicon, and what does not need a Mac is tested on every OS.
- [ ] Run on a Mac: with each permission off and on; open Notes and type a line; Stop halfway; a click
      in Notes during a countdown, and on Now; a keyboard that is not US; Escape twice. **No line of the
      macOS hands has ever run.** Grants only last once builds are signed (#162).
- [ ] Run on a real X11 desktop, in a Qt app and Firefox.
