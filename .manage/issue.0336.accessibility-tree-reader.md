---
issue: 336
title: "[N17] Bounded accessibility-tree reader, Windows first"
state: in-progress
opened: 2026-12-22
closed:
github: https://github.com/Anant/tekt.orbiter/issues/336
owner: github
arkitype: [03]
prerequisites: []
---

# The accessibility-tree reader on macOS and Linux

GitHub issue 336 is the request. Windows UI Automation came first (#353). This file covers the other
two: AX on macOS and AT-SPI on Linux, behind the same `UiTreeReader`.

## What

- `os/macos/a11y_tree.rs` reads the window an application would type into.
- `os/linux/a11y_tree.rs` reads an X11 window by the id the switcher lists, and the focused window on
  X11 and Wayland.
- `os/tree_walk.rs`, moved out of `os/windows/`, decides the order and when to stop, for all three.
- `os/tree_rows.rs` turns a list of children into that walk. AX and AT-SPI both answer with lists. It
  also holds the rule for what is never read, so it is tested on every OS without a window.
- Roles come back under the names UI Automation uses ("button", "edit", "menu item"), because Drive's
  rules read those.

It is not connected. `platform::READS_WINDOWS` is still Windows only, so Drive on macOS and Linux
opens and switches apps and reads nothing.

## Why it matters

True North 3: Orbiter observes the accessibility tree before it falls back to a picture. A tree is
text, small, and can leave a password out. A picture cannot.

## How each acceptance line is met

- **Under 50 ms, or a timeout.** The deadline covers finding the window too. At the deadline the tree
  is returned with what was read and `truncated` set. With no window read yet it is `Timeout`.
- **Passwords and excluded apps are dropped at the source.** The exclusion list is checked before any
  control is asked about. A password field is never asked for its text or its children. A control that
  does not say what it is could be one, so it is left out and the tree is `truncated`.
- **Screenshots only when the tree is empty.** Already in `assist/drive/sight.rs`; unchanged.

## What was learned

- **GTK 4 leaks hidden entries.** Only `GtkPasswordEntry` is reported as a password field. A plain
  `GtkEntry` that hides its text says it is a text field and answers with the text in the clear, and
  nothing it reports tells the two apart (4.14.5). Editable text is therefore not read in a GTK 4 app,
  and the tree says it is incomplete.
- **GTK 4 answers zeros for screen positions.** A position counts only when it puts the window where
  X11 has it. Otherwise window positions are used from the X11 corner, and failing that there are none.
- **One question at a time is too slow.** AT-SPI needs five or more per control. They are sent a row at
  a time.

## Ruled out

- **Turning accessibility on for the desktop or an app.** Some apps describe themselves only when a
  screen reader is running (Chromium on Linux, Electron on macOS). Setting `IsEnabled`,
  `AXManualAccessibility` or `AXEnhancedUserInterface` changes another program or the user's desktop
  to suit a read. Such an app gives an error or a thin tree, which is when Drive looks at a picture.
- **Asking for the macOS Accessibility permission from a read.** It says the permission is missing.
  The prompt belongs to a feature the person turns on (principle 8).
- **Guessing which window.** AT-SPI does not name X11 windows. Title, place and "active" tell an app's
  windows apart. When they do not, the read is refused.
- **Reading a page drawn by another process.** The exclusion check answered for one process. The part
  is left out and the tree is `truncated`. WebKitGTK apps lose their page this way.
- **Positions on Wayland.** No client is told where its window is, so there are none, never wrong ones.
- **Turning on `READS_WINDOWS` for Linux here.** Drive has hands on X11, so that one line would let it
  act. Its risk rules have only been held against Windows apps, and that belongs to #338.
- **A new crate.** `dbus` and `x11rb` were already here, and macOS uses the system frameworks directly,
  as `focus.rs` does.

## Done when

- [x] macOS and Linux have readers behind `UiTreeReader`, and all three systems compile.
- [x] Real GTK 3 and GTK 4 windows are read on X11 with no hidden text in the result. An ignored test
      does this: `cargo test -- --ignored a11y_tree`, in an isolated Xvfb and D-Bus session. A Chromium
      page with a password field was read by hand the same way: 81 controls in about 55 ms, all of
      them only when given more than the default 50 ms.
- [ ] Read on a Mac, with the Accessibility permission off and then on, including a web page with a
      password field. The code has been type-checked for macOS and never run there.
- [ ] Read on a real Wayland session, and in a Qt app and Firefox.
- [ ] Connected to Drive, with #338.
