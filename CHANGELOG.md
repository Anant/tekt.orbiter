# Changelog

Notable changes to Orbiter. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and the project aims at [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

Each entry names the issue it came from where there is one. The reasoning behind a change — what
was ruled out, and why — lives in `.manage/` and `.knowledge/`, not here.

## [Unreleased]

### Changed

- **Drive always asks before it pastes.** What is on the clipboard can reach the model with the next
  step, so a paste no longer runs after a countdown. The question names the window, and Enter cancels.

### Fixed

- **Drive asks about a control it does not recognise on Linux and macOS.** It used to take one for
  harmless.
- **Import stopped short of the whole chat list** ([#96](https://github.com/Anant/tekt.orbiter/issues/96)).
  An empty or all-archived page no longer ends a list early, chats only one of the two reads saw are
  saved, and a ChatGPT or Grok page that fails no longer discards the pages before it. A list that
  repeats itself is reported as unfinished.
- **cargo-deny on `tiny_http` and a yanked `field-offset`**. The companion HTTP crate is 0.12.2
  (RUSTSEC-2026-0729 and RUSTSEC-2026-0730). `field-offset` is 0.3.8.

### Added

- **Orbiter Link's full search is a resume home, and it replaces the browser new tab** ([#395](https://github.com/Anant/tekt.orbiter/issues/395)).
  An empty query shows Continue and provider tiles. Installing Link replaces the new tab.
  Open full search still opens the same page.
- **Drive asks when it is not sure** ([#338](https://github.com/Anant/tekt.orbiter/issues/338)). In the app
  you named, a step runs after the countdown only when Drive can read what the control is and
  nothing about it is risky. Sending, deleting, paying, installing, closing and signing in always
  ask, in more languages than English, and so does text copied from the screen. The apps you
  exclude in Settings now hold for Drive as well as Guide. The tray has **Stop voice, Guide and
  Drive**, and a click outside Orbiter during a countdown stops Drive.
- **Drive works in apps on Linux and macOS** ([#338](https://github.com/Anant/tekt.orbiter/issues/338)).
  On Linux with X11 and on macOS it now reads the app's controls and does the steps, with the same
  countdowns and approvals as on Windows. macOS needs Accessibility and Input Monitoring turned on
  for Orbiter, and has not been tried on a real Mac yet. On Wayland it still only opens apps.
- **Accessibility-tree readers for macOS and Linux** ([#336](https://github.com/Anant/tekt.orbiter/issues/336)).
  They read a window's controls through AX and AT-SPI as the Windows one does, without passwords or
  excluded apps.
- **Orbiter Link Settings and Advanced Search** ([#268](https://github.com/Anant/tekt.orbiter/issues/268)).
  Pairing, chat-site access, import and diagnostics sit behind the gear. Full-page search has a
  filter toggle for provider, type, pinned and tags, with a count of the filters in use.
- **Filter by account** ([#31](https://github.com/Anant/tekt.orbiter/issues/31)). When a provider has two or
  more accounts in the index, choosing it offers a chip per account, and its rows say which
  account they came from.
- **Hold-to-talk on macOS and X11** ([#332](https://github.com/Anant/tekt.orbiter/issues/332)). Each OS now
  gets its own hotkey adapter; it was asking for the Windows one everywhere. Wayland keeps
  click-to-talk and Settings says why.
- **Filters with counts on Orbiter Link's full-page search** ([#395](https://github.com/Anant/tekt.orbiter/issues/395)).
  All, Chats, Projects, Bots and a provider row, each with the number it would list, and a count
  line that says how many the page left out. `/search?facets=1` returns the counts.
- **All, Chats, Projects and Bots in Orbiter Link** ([#396](https://github.com/Anant/tekt.orbiter/issues/396)).
  The side panel and popup carry the same scope row as the window's Find, and `/search` takes
  `type=bot`.
- **All, Chats, Projects and Bots in Orbiter Link** ([#396](https://github.com/Anant/tekt.orbiter/issues/396)).
  The side panel and popup carry the same scope row as the window's Find, and `/search` takes
  `type=bot`.
- **One pasted line installs Orbiter and Orbiter Link** ([#393](https://github.com/Anant/tekt.orbiter/issues/393)).
  On Windows the app goes in `C:\Tekt\orbiter-<version>` and the extension in
  `C:\Tekt\orbiter-link-<version>`. `-Dev` (`--dev`) takes the newest dev build. `-LinkOnly`
  (`--link-only`) refreshes the extension alone, in a folder that keeps its name, so the pairing
  is kept. Every download is checked against the SHA-256 GitHub publishes. The README and
  INSTALL.md are rewritten for the current app, with new pictures.
- **Export to Markdown, CSV and JSON, and restore** ([#326](https://github.com/Anant/tekt.orbiter/issues/326)).
  Settings writes the index as Markdown, CSV or a versioned JSON backup, with titles, links,
  notes, tags, pins, accounts and timestamps. Restore reads that JSON, including an older
  backup, and merges by id and by account. A row the backup does not mention stays, and the
  same link on two accounts stays two rows. Message text is left out. The SQLite schema is
  in `docs/schema.md`.
- **End-to-end harness for Windows and Orbiter Link.** `pnpm test:e2e:chrome` loads the
  built extension in a real Chrome, pairs through `/pair`, checks `/proof`, and searches
  a chat it saved. On Windows, `ORBITER_E2E_OS=1` launches Notepad and Calculator, reads
  the live UI Automation tree, captures a WGC frame, types through Drive, and closes the
  windows. Ordinary CI stays on a deterministic check that opens no app. The E2E workflow
  is separate from CI Gate. See [docs/e2e.md](docs/e2e.md). The harness runs only against a
  throwaway workspace it created; the desktop refuses harness pairing anywhere else and names
  the path.

### Security

- **The workspace API needs a token** ([#323](https://github.com/Anant/tekt.orbiter/issues/323)).
  Any local program, or any page served from `localhost`, could read or replace the whole index on
  ports 41489–41493. Now every request but the port check is refused without one, and
  Forget pairing also refuses a write that is still arriving. The desktop window
  gets its own at each launch, so nothing changes there, and Orbiter Link and MCP are not affected.
  The `pnpm dev` preview needs the pairing token to show the real workspace; see the README. It makes
  Orbiter prove itself first and never sends that token.

### Fixed

- **Pairing works from the side panel** ([#394](https://github.com/Anant/tekt.orbiter/issues/394)).
  Settings in the panel now starts with a Connection section holding every setup step, and a
  browser that still needs access or pairing opens it for you. "Pair this browser" on the full
  search page opens the panel there instead of asking for a popup the toolbar no longer opens.
- **Stop is kept when it beats Drive.** A Stop pressed after the panel shows it and before Drive has
  started is applied as soon as Drive starts, instead of being lost.
- **A key or the wheel during a countdown pauses Drive.** Typing or scrolling while a routine step
  counts down is you taking over. A click is not seen yet, because Cancel and Now are clicks.
- **Drive looks again before a click the countdown let through.** If the button around a control
  changed while it counted down, Drive stops and says the screen changed.
- **"Switch to" an app that is not open says so.** It used to go to the model, which could start it.
- **Exports are plain text to a spreadsheet and a Markdown reader**
  ([#326](https://github.com/Anant/tekt.orbiter/issues/326)). A title that opens like a formula is
  written so a spreadsheet shows it, and Markdown no longer passes HTML through. Restore fills the
  chat with the backup's own id when two share a link, and a backup taken after a failed save holds
  the changes that did not save.
- **Linux API keys survive a reboot** ([#340](https://github.com/Anant/tekt.orbiter/issues/340)).
  Saved keys now go to the Secret Service (gnome-keyring, KWallet) instead of the kernel keyring,
  which the kernel forgets at reboot. The UI already said "Saved in OS keychain". If no Secret
  Service daemon is running, saving or reading a key fails and says so; the key is not written
  anywhere else.
- **The Voice bar shows what you are saying.** Local speech appears in that bar as it is recognised, in full, with Stop still on the row. The words used to be cut short, dropped if they arrived before the session was named, or left only in the Guide drawer. Hosted speech still finishes after you stop, and the bar keeps Listening and Transcribing in view until then.
- **The voice shortcut leaves your windows alone** ([#377](https://github.com/Anant/tekt.orbiter/issues/377)).
  On Windows it no longer takes the keyboard from the app you are dictating into, and Orbiter keeps
  the place and size you gave it, open, snapped or maximised. Dictation started from Orbiter goes to
  the window you used before it. If you switch away before the words are ready they are copied, and
  the message says how to paste them; that replaces what was on the clipboard. Dictation errors are
  now plain sentences. The floating robot no longer grows while it listens: the voice row covers
  part of the robot instead.

### Changed

- **Drive opens the app you name and works in it.** "Open Calculator and add 5 and 6" now opens the
  app without asking the model, then does the rest. In that app, ordinary clicks, keys and typing run
  after a 3-second countdown with Cancel and Now, instead of waiting for Approve each time. Opening
  the app, sending, deleting, paying, installing, closing, signing in, password fields, excluded apps
  and anything outside that app still wait for Approve. A request that names no app
  works as before.
- **Local speech keeps up with you** ([#334](https://github.com/Anant/tekt.orbiter/issues/334)).
  Orbiter hears where you start and pause, shows the first words about 0.45 s after you begin, and
  finishes each part of a long recording as you go. It used to read the last 8 seconds over and
  over. The time allowed for transcribing now grows with the recording; it was 8 seconds for all of
  them, so a long one was given up on.
- **Orbiter docks to the side of the screen** ([#367](https://github.com/Anant/tekt.orbiter/issues/367)).
  The window is a 400-pixel rail, the full height of the screen beside the taskbar, with the same
  header and tabs as the Orbiter Link side panel. It opens on the right. The button in its header,
  dragging it across, or Settings → Window & Robot → Docked side moves it to the left, and it stays
  there after a restart. The move shortcut brings it to the screen you are using. The floating robot is
  still off by default and still goes where you put it. On Wayland the desktop places the window.
- **Orbiter collapses to a thin handle at the edge** ([#368](https://github.com/Anant/tekt.orbiter/issues/368)).
  Esc, the shortcut or the new button in the header leaves a sliver on the side of the screen. Click it to
  open Orbiter, drag it up or down, or right-click to change side or hide it. It takes no space, and it
  goes away for full-screen windows. × still hides Orbiter completely. Turn it off in Settings → Window & Robot
  → Edge handle.
- **Other windows make room for the open rail** ([#368](https://github.com/Anant/tekt.orbiter/issues/368)).
  On Windows, X11 and Wayland desktops with layer shell, a maximised window stops beside Orbiter. The
  space is given back when Orbiter collapses, hides or quits. On macOS the rail still lies on top.
- **Orbiter Link can show the same handle on chat sites** ([#368](https://github.com/Anant/tekt.orbiter/issues/368)).
  It is off until you turn it on in the extension's settings, and it opens the side panel. While it shows
  in the browser you are using, the desktop's handle steps aside.
- **The floating robot comes back exactly where you left it**, after a restart and after a spell as the
  docked rail. It used to drift up and to the left at each launch on Linux.
- **Import asks first** ([#325](https://github.com/Anant/tekt.orbiter/issues/325)).
  Before the first import, Orbiter Link says what it reads, what it keeps and where it goes, and
  reads nothing until you choose Agree and import. A browser that was already paired is asked once
  too, and the Grok catch-up after an update waits for that answer. You can turn import off in the
  settings of the popup or side panel, and an import that is running stops there: nothing more is
  read, sent or removed, and what was already saved is still counted. The
  [privacy policy](docs/store/privacy-policy.md) says the same thing, the Firefox manifest declares
  the data it handles, and Orbiter Link now needs Firefox 140 or later.
- **Orbiter is an ordinary, solid window** ([#366](https://github.com/Anant/tekt.orbiter/issues/366)).
  Nothing shows through it, it is not held above other windows, and it starts hidden until the
  shortcut or the tray calls it. Settings opens beside it, or above it on a small screen. The
  shortcut now raises a window that is open behind others instead of hiding it. While the microphone
  is open the window stays on top, so its indicator cannot be covered. The floating robot
  and pill are off by default; turn them back on in Settings → Window & Robot → Floating robot.
- **Find opens on results.** At the default widget size Find and Projects show five saved entries
  without a resize; they showed none. The heading is gone, the count is in the search box, scope,
  sort and Save chat share one bar, the tool filter is in the footer, and each entry is one line.
- **One voice grammar** ([#331](https://github.com/Anant/tekt.orbiter/issues/331)).
  The verb is the action: `find` lists, `open` launches the one clear match and lists when there
  are several, `ask` tries bots first and never sends, `new chat` starts one. "Orbiter" in front
  is optional. With nothing saved the answer is "No saved chats yet. Import some?". Clicking,
  typing and switching apps by voice need the Drive panel open. A bare `search <words>` is now a
  find.
- **An alpha is the Latest download** ([#45](https://github.com/Anant/tekt.orbiter/issues/45)).
  A version tag is published as a normal release marked Latest, so
  `https://github.com/Anant/tekt.orbiter/releases/latest` and its direct downloads resolve.
  That mark waits until the installers and the extension are uploaded, and an older tag
  does not take the page back. The `updater` release is not marked Latest.
- **New chat says whether anything is saved** ([#94](https://github.com/Anant/tekt.orbiter/issues/94)).
  An empty index says "0 saved conversations yet" and offers Start a new chat or Import
  existing chats with Orbiter Link, which opens Settings → Connect. A saved index shows
  the count and opens Find. The local install page says what to download, how to load it,
  and what to click to pair and import.
- **The endpoints note says Orbiter Link** ([#99](https://github.com/Anant/tekt.orbiter/issues/99)).
  The updater release is retitled Orbiter whenever a later publish touches it, including one
  that leaves the feed version in place. The manifest description is short enough for the
  Chrome Web Store (132 characters).
- **The desktop app is Orbiter and the extension is Orbiter Link** ([#99](https://github.com/Anant/tekt.orbiter/issues/99)).
  Installers, the window and tray, and the extension package use those names. The program stays
  `orbit`. An alpha.3 install updates in place and keeps its saved index and its paired browser.
  A backup saved as `orbit-backup.json` still imports.

### Added

- **Say which browser to open a saved chat in** ([#342](https://github.com/Anant/tekt.orbiter/issues/342)).
  "Open my GTM chat in Firefox" opens it there. Without a browser name it opens in the one Orbiter
  Link recorded for that chat, then in your default. If that browser is not installed, Orbiter says
  so and uses the system default. "Ask my Apollo project to summarise risks" opens the project and,
  with "Type into an open chat" on, fills the composer and stops: you press send. Two similar titles
  are both listed and neither opens.
- **New chats can import themselves** ([#327](https://github.com/Anant/tekt.orbiter/issues/327)).
  Turn on **Import new chats automatically** in Orbiter Link's settings. While a chat site is open in
  a tab, Orbiter Link checks the newest titles on its lists about every 15 minutes, so a new chat shows
  up in Find without pressing Import. It is off by default, needs the same agreement as Import, and
  never removes anything. When a site asks it to slow down it waits longer, and the import report says
  so. A chat that a site lists only inside a project still waits for a full import.
- **Pick your microphone** ([#341](https://github.com/Anant/tekt.orbiter/issues/341)).
  Settings → AI & Voice → Microphone input lists the microphones on this computer. System default is
  the choice until you pick one. If the one you picked is unplugged, Orbiter uses the system default,
  says so, and goes back to yours when it returns.
- **Guide Preview runs on Windows** ([#337](https://github.com/Anant/tekt.orbiter/issues/337)).
  Turn on Guide mode in Settings, then ask in the Guide panel. It needs no microphone: a typed
  question works with voice off. Guide names the window behind Orbiter
  and who would receive its picture, and takes one picture only after you approve. It answers in
  words and points at each step in turn. It cannot click, type or open anything. The pointer comes
  down on Stop, on a spoken "stop", on Esc twice, when that window moves or leaves the front, and
  after two minutes. Settings has a list of apps Guide never looks at. Password managers are always
  on it.
- **Drive Preview runs** ([#338](https://github.com/Anant/tekt.orbiter/issues/338)).
  Type or say what to do and press Start Drive. It reads the app's controls, proposes
  one step, waits for your approval, runs it, and looks again. "Open Notepad" and "switch to Slack" use no model. Stop, double Esc, or
  using the mouse or keyboard ends it, and the report names the steps that ran. In an AI chat Drive
  only types: it never sends. With a hosted model the first approval says the provider may retain
  what it is sent. The risk check is a first version, so this stays labelled a preview.

- **Message text can be indexed, one provider at a time** ([#329](https://github.com/Anant/tekt.orbiter/issues/329)).
  Off for every provider. Settings → Providers & Sync has a switch for each, and turning one
  off deletes its text and keeps its saved chats. Recall answers with the saved chats it found and
  says when only titles were searched. The message-text routes need the pairing token. MCP, Find
  and backups never include the text. It is stored unencrypted on this computer. Orbiter Link does
  not send message text yet, so a provider that is on stays empty until something does.

- **Dictation inserts into the focused field** ([#218](https://github.com/Anant/tekt.orbiter/issues/218)).
  On Windows, recognised text is typed in paced Unicode into the window and control that had
  focus when dictation started. The clipboard is left untouched. Password fields are
  refused, a focus change aborts insertion, and Enter is never pressed.

- **Dev-channel prereleases and quiet in-app updates.** A merge to `dev` publishes a rolling
  GitHub prerelease tagged `dev-latest` and a signed feed at
  `updater-dev/latest.json`. Preferences → Advanced → Release channel chooses Stable or Dev.
  **Install and restart** still asks first, then installs in place. Windows NSIS updates run
  quietly. MSI is not the updater payload. Latest and `updater/latest.json` stay with tagged
  releases.

- **Rust assist planner** ([#235](https://github.com/Anant/tekt.orbiter/issues/235)).
  Phase 1B planning runs in-process: a request and permitted context become a
  proposal, never an executed action. The MIT Freefall `freefall-gate`,
  `freefall-lines` and `freefall-pycompat` crates are vendored at `67d3757`.
  Dry-run and Guide refuse acting commands; Drive marks each action as needing
  confirmation. Stop cancels an in-flight planning step.

- **Third-party licence scaffolding** ([#208](https://github.com/Anant/tekt.orbiter/issues/208)).
  `NOTICE` lists reused code, native libraries, and model-weight rules.
  `THIRD_PARTY_LICENSES/` carries the texts, including Freefall MIT for
  `freefall-gate` and `freefall-lines` if Phase 1B reuses them. Settings → About
  shows the attribution. `cargo-deny` runs in CI. Audio and speech-to-text stay
  built fresh, with no opendive attribution unless code is copied later.
  Native desktop installers (NSIS, MSI, DMG, AppImage, deb) carry `LICENSE`,
  `NOTICE`, and `THIRD_PARTY_LICENSES/` through Tauri `bundle.resources`.

- **Chrome and Edge store packages for Orbiter Link** ([#100](https://github.com/Anant/tekt.orbiter/issues/100), [#101](https://github.com/Anant/tekt.orbiter/issues/101), [#89](https://github.com/Anant/tekt.orbiter/issues/89), [#114](https://github.com/Anant/tekt.orbiter/issues/114)).
  `pnpm package:extension` writes `orbiter-link-chrome-v<version>.zip` and
  `orbiter-link-edge-v<version>.zip` with the Firefox-only manifest keys removed, and
  `LICENSE` and `NOTICE` in each archive. The archives are written in JavaScript, so the
  build does not need a `zip` command, and a shared output directory keeps every other file.
  The Firefox `Orbiter-Link-<version>.zip` and `.xpi` stay as they are. A release attaches
  all four. Nothing is submitted to a store.
- **Preferences names what a first run still has to do** ([#89](https://github.com/Anant/tekt.orbiter/issues/89), [#94](https://github.com/Anant/tekt.orbiter/issues/94)).
  Connect lists install, pair, import, and an optional assistant step from pairing and the index.
- **Grok bots import from grok.com** ([#120](https://github.com/Anant/tekt.orbiter/issues/120)).
  The sidebar's Bots section is `bot.roster` on `wss://grok.com/ws/bot/`, not a workspace.
  Orbiter Link saves each bot as a project tagged bot, opening `https://grok.com/bot/…`, and
  files chats that name that bot under it. A browser already paired from an older build
  runs that Grok import on its own. It does not have to pair again.
- **Grok projects import from grok.com** ([#120](https://github.com/Anant/tekt.orbiter/issues/120)).
  Orbiter Link reads the workspace list and files each project's chats under it. A workspace
  opens at `https://grok.com/project/…`. A workspace kind does not say which rows are bots.
- **Grok chats import from grok.com** ([#78](https://github.com/Anant/tekt.orbiter/issues/78)).
  Orbiter Link reads the conversation list and stores titles and `https://grok.com/c/…` links.
  x.com/i/grok is not scanned. Orbiter Link for this build is 0.3.1.
- **In-app updates** ([#56](https://github.com/Anant/tekt.orbiter/issues/56)). Orbiter checks a signed
  manifest when it opens and every 6 hours, then asks before installing. Prereleases update to
  newer prereleases. Orbiter Link stays a zip or xpi; the app says when a newer one is published.
- **The v0.3.0-alpha.1 install scripts rejected their own tag.** The release step replaced every
  copy of the placeholder, including the check that refuses an unbaked script, so `curl | sh`
  stopped before downloading. The tag is now written only into the default assignment. The Linux
  tarball also carries `LICENSE` and `NOTICE`. Claude Desktop's config keeps the permissions it
  had. A second open rename for the same chat is refused by the database. An import older than
  the stored row does not change it, and deleting a project clears its links in a way a later
  window save cannot undo. Tags travel with a backup. Restoring a backup is no longer stopped
  at 2 MB.
- **A local MCP server and a one-download install** ([#74](https://github.com/Anant/tekt.orbiter/issues/74),
  [#75](https://github.com/Anant/tekt.orbiter/issues/75)). Orbiter speaks MCP on stdio (`orbiter mcp`)
  and on `127.0.0.1` only, using the Orbiter Link pairing token. The tools are `index_list`,
  `index_search`, `propose_renames` / `queue_renames`, `rename_status`, and `item_tag`. None of
  them return chat content, cookies, or keys. `orbiter mcp install`, and Preferences → Claude
  Desktop, add an Orbiter entry to `claude_desktop_config.json` after copying the old file.
  Renames are queued for Orbiter Link; the contract is `docs/rename-queue.md`. The browser half is
  [#76](https://github.com/Anant/tekt.orbiter/issues/76) and is not applied by this build.
- **The index mirrors the provider, rather than remembering what used to be there**
  ([#8](https://github.com/Anant/tekt.orbiter/issues/8),
  [#9](https://github.com/Anant/tekt.orbiter/issues/9)). A title the provider has changed replaces the
  stored one, and a project the provider no longer lists — deleted or archived — is removed. On a
  real workspace the first run refreshed 498 titles, 28 of them projects, and removed 2 projects
  whose links had been 404ing for months.
- **A sweep that looks like a short read is refused whole.** Removing on absence is how an index
  gets emptied by a 403 or a dropped page, so a sweep names one provider and one kind, must carry
  at least one id, and is refused outright — with the reason surfaced in the popup — when it would
  take more than a third of what Orbiter can see. Only the project lists sweep: the chat lists are
  walked by `offset` over a list ordered by recency, where a chat updated mid-walk shifts pages and
  is never seen.
- **The extension is Orbiter Link** ([#28](https://github.com/Anant/tekt.orbiter/issues/28)), and every
  release attaches it as `Orbiter-Link-<version>.zip` beside the installers, with per-browser
  instructions for loading it.
- **The panel opens where there is room** ([#4](https://github.com/Anant/tekt.orbiter/issues/4)). Below
  the robot when it fits, above it near the bottom of the screen, and diagonally away from a corner,
  with the robot left exactly where it was put.
- **The pill shows only on hover** (or keyboard focus), so a resting Orbiter is just the robot.
- **Double-click the robot to hide it in the tray**; on Windows, double-click the tray icon to
  bring it back open.
- **Projects are imported, and chats are filed under them.** Each service's projects are read
  before its chats, a chat carries its own project reference through, and a project list that
  names its conversations files them when the chat list does not.
- **A re-import repairs what is already saved.** A chat that was imported before its project
  existed gains the link on the next run, reported separately as "filed", with nothing else about
  the entry touched.
- **The 3D robot can be turned off** (Preferences → 3D robot). Off, it leaves a flat mark, never
  fetches the renderer at all — Three.js moved into its own 482 KB chunk — and gives the window
  about 100 points of height back. Groundwork for [#17](https://github.com/Anant/tekt.orbiter/issues/17).
- **The companion service accepts projects**, with per-kind deduplication and a validated
  `projectId`, and answers with `added` / `linked` / `skipped` / `rejected`.
- **Copy import report** in the extension popup: each request, its status, and the field *names*
  of the first row it held. Never values — the report is meant to be pasted into an issue.
- **The project's own context lives in the repository**, in the [Arkitype](https://github.com/Anant/arkitype)
  layout: `.knowledge/` (what is true), `.arkitype/` (how Orbiter is constituted, in layers),
  `.manage/` (one file per GitHub issue, plus the roadmap), `.archive/` (what was done), and a
  `manage` script to move work between them.
- **Reproducible screenshots.** `docs/screenshots/capture/capture.py` runs the real build in
  Firefox on a virtual display with Tauri's bridge stubbed, drives it through Marionette, and
  assembles the README animation — from a synthetic workspace of the same shape as a real one.
- **A devcontainer** (`.devcontainer/`). Tauri's Linux prerequisites, Node 22, Rust stable, the
  GitHub CLI and Firefox, on the Ubuntu 24.04 that CI builds on — plus a real desktop over noVNC,
  because Orbiter is a window and `pnpm tauri dev` needs somewhere to open it. Xvfb, xdotool and xwd
  come with it, so a layout change can be checked without a monitor.

### Changed

- **The widget fits a small screen** ([#4](https://github.com/Anant/tekt.orbiter/issues/4)). The open
  companion stays inside a fifth of the monitor's work area, scaling down from its design size to
  a 330×430 floor, with a tighter layout below 430 points wide. Measured at 330×529 on a
  1280×680 work area, against a hard-coded 510×820 before.
- **The saved list is one line per entry**, so the same screen area shows about as many threads as
  the provider's own sidebar does. It showed four.
- The launcher offers web chat only while the extension and import settle;
  [#5](https://github.com/Anant/tekt.orbiter/issues/5) tracks bringing Claude Code and Codex back.

### Fixed

- **Setup needs no key, microphone or account, and stays away once you leave it**
  ([#341](https://github.com/Anant/tekt.orbiter/issues/341)). Every step says it is optional. Skip it,
  finish it, open another page or close Settings, and Settings opens on its normal pages from then on.
  It used to come back at step 1 of 4. Setup Wizard in the Settings list still opens it.
- **Orbiter asks for the microphone the first time you use voice**, not when it first starts
  ([#341](https://github.com/Anant/tekt.orbiter/issues/341)). On a Mac, the system's own question now
  says what the microphone is for.
- **Import moves an active chat up, and shows its new name** ([#324](https://github.com/Anant/tekt.orbiter/issues/324)).
  A chat you used since the last import kept its old place unless its title or project had changed.
  Now it moves up by the provider's own time, and an older read never moves it back. A chat renamed
  at the provider is found by its new name. Lists that give no time, such as Gemini gems, keep
  their place; they are no longer dated to the moment of the import. Orbiter also no longer says
  chats were filed under a project when they were only renamed or moved.
- **Gemini and Copilot import again** ([#170](https://github.com/Anant/tekt.orbiter/issues/170)).
  One dash, accent or emoji in a chat title made the whole Gemini list unreadable. Copilot is read
  from copilot.com, where copilot.microsoft.com now redirects, and the retry in a tab reads the site
  that tab landed on. A signed-out Gemini or Copilot says to sign in instead of "did not return
  JSON" or "came back as 411". Copilot agents are looked for on copilot.com and Microsoft 365 too,
  and a sign-in the background read missed is retried in its own tab without losing the other,
  and **Save current tab** works on both.

- **Apps opened by Orbiter stay open** ([#338](https://github.com/Anant/tekt.orbiter/issues/338)).
  The launcher ended the app after five seconds. Drive's Backspace, Enter, Alt and Windows scroll
  direction are also corrected.

- **"Open dot projects in ChatGPT." opens it** ([#358](https://github.com/Anant/tekt.orbiter/issues/358)).
  A spoken leading "dot" is read as `.`, the recogniser's closing punctuation is dropped before
  the provider is read, and `open` looks at projects and bots as well as chats.
- **A prompt typed in Find opens the chat** ([#354](https://github.com/Anant/tekt.orbiter/issues/354)).
  With **Type into an open chat** on, `<query> > <prompt>` in the desktop app stopped at a notice
  asking for the same search again in Orbiter Link. It now opens the chat in the browser, and
  Orbiter Link types the prompt into the composer. It is not sent. New chats that cannot take a
  prompt in the link work the same way. If Orbiter Link does not answer, Orbiter says so.
- **The robot walked up the screen after it was moved.** One move and it climbed 64px about twice
  a second until it reached the top. The collapsed window worked out shorter than the `minHeight`
  in `tauri.conf.json`, so the size it asked for could never be granted; GTK's invisible resize
  border is counted by `outerSize()` but not by `setSize()`, so the window reported a height it did
  not have; and the placement pass compared the two, never came out equal, resized again, and was
  nudged — which fired `onMoved` and started the next pass. The pass now settles on the size it
  asked for rather than the one the window reports, never asks for less than the window allows, and
  touches nothing when nothing has changed.
- **The robot can be parked against the bottom edge.** The sides always let it slide to the
  window's edge and hang past the screen's; the bottom demanded that its whole stage fit inside the
  work area, so a robot dropped over the taskbar sprang back by as much as 200px.
- **Claude accounts with more than one organization.** Only some organizations serve a chat list
  and the rest answer 403, so using the first one reported "signed-out" and imported nothing.
  Every organization is tried, chat-capable first, and whatever answers is kept.
- **ChatGPT's project list stopping at the first page.** It is cursor-paged, not offset-paged, and
  was being called exactly once. Every page is followed now, ending on a missing or repeated
  cursor rather than looping.
- **A write-back race that lost entries silently.** The window saves the whole workspace and built
  its JSON before taking the storage lock, while the companion service reads, merges and writes
  under it — so a service write landing in between was overwritten, and a later batch could re-add
  a chat without its project. Nothing errored. A window save now keeps any stored entry it has
  neither sent nor deleted, deletions are explicit, and a queued save writes the freshest state.
- An import that read nothing now says so, naming the keys the response did hold, instead of
  reporting a silent zero.

## [0.1.0]

The first working build: the floating robot widget with its New chat / Find / Projects pill, a
native shell for Windows, macOS and Linux with installers on every tag, the subscription check in
front of Claude Code and Codex, the loopback companion service with token pairing, and a browser
extension that saves the current chat into the running app.
