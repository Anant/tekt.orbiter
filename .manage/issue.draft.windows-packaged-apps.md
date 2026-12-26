---
issue: draft
title: "Windows: packaged apps can be started, found, read and clicked"
state: in-progress
opened: 2026-12-25
closed:
github:
owner: file
arkitype: [03]
prerequisites: []
---

# Packaged apps can be started, found, read and clicked

Lane 3 of the OS control work. Lanes 1 (voice and typed routing) and 2 (the Drive engine) build on it.

## What was wrong

- **Starting.** The launcher read the Start Menu and App Paths. Store, UWP and MSIX apps are mostly in neither.
- **Finding.** `ApplicationFrameHost.exe` owns the window of every UWP app, so all of them were listed as
  one app with that name, and a started app was never matched to its window.
- **Clicking.** The control under the pointer belongs to the app's process and the window to the host's.
  Drive compared the two and refused every click and key.
- **Excluding.** The tree reader checked the host against the exclusion list, not the app inside it.
- **"Google Chrome" was a tie with itself** when both the Start Menu and App Paths listed it.

## What

- The catalog also reads `shell:AppsFolder`, which lists what the Start menu can start, and starts those by
  AppUserModelID. One name is one entry: the Start Menu's, then the AppsFolder's, then App Paths'.
- `os/windows/packaged.rs` says whose a frame window is and what belongs to it. The switcher, the tree
  reader and Drive's hit test all ask it. `shell.rs` is its Win32 half.
- The reader reads the app's own window first and adds it to the frame's tree (`tree_walk.rs`).
- `assist/drive/sight.rs` gives one picture of a window whose tree has nothing to point at. Nothing calls
  it yet; Lane 2 does.
- A name in any script is matched. Windows shows app names in the user's language.

## What this rules out

- **A list of packaged apps, or of their ids.** The shell has the list, in the user's language.
- **Pinning the app's process in place of the frame's.** The app's window leaves the frame while it is
  minimised, so the pin would stop matching. The frame's process and the AppUserModelID both stay.
- **Listing a cloaked frame.** Windows keeps the frame of a closed app. Switching to it shows nothing, where
  starting the app works. An app on another virtual desktop is started too, which goes to it.
- **Accepting any process inside the frame.** Only the frame host and the app's `CoreWindow` count.
- **App Paths before the AppsFolder.** On Windows 11 it can name a packaged app's file in `WindowsApps`,
  which Windows may refuse to start directly.
- **Showing a frame's whole title.** It can hold the name of a message or a document. Only the part after
  the last ` - ` is used, and only when the shell has no name for the app.
- **A picture of a window that has a password or another sensitive control, or of a whole display.**
- **Taking the shared alias tables out here.** `os/launcher.rs` and `os/switcher.rs` still name a few classic
  apps. The exclusion list relies on them: a user who excluded "Google Chrome" would lose that. They need a
  source for a classic app's shown name first, such as its version resource.

## Before a picture is sent

Drive's consent says it sends the names, positions and text of controls. Whoever wires `frame_if_thin`
has to add the picture to that text first (principle 8).

## Done when

- Windows CI passes, with the AppsFolder read and an AppUserModelID read back from a real window.
- The manual check below passes on a Windows 11 desktop. CI has no Store app to drive.

## Manual Windows check

1. "Open" three Store apps that are not running, one of them with `&` in its name. Each opens and Drive
   lists its controls.
2. In one of them, let Drive click a named button and type into a field. The approval names the app, not
   `ApplicationFrameHost`. Put another window over the button before approving: the step is refused.
3. Minimise a Store app and "switch to" it. Close it, then "open" it: it starts again.
4. "Open" an app that has a Start Menu shortcut and an App Paths entry: no tie is reported.
5. Time "open" on a PC with a full Start menu. The AppsFolder is read again for each request.
6. Exclusions: a password manager from the Store is not listed, opened or read.

## Where it stands (2026-12-26)

Merged to `dev` in #390 with four review fixes made and run on Windows Server 2022: a title with no
app part names no app, COM is left as it was found, a name with `&` or `and` opens without a model,
and a capital dotted I matches. `leading_open` now takes the same lookup, so lanes 2 and 3 read
"open Films & TV" alike. Windows CI passes. The manual check on a Windows 11 desktop has not been
done.
