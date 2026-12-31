# Agent capability record

Environment-local. Not part of the portable `00`–`04` set, and not assumed to hold for the next
agent or the next machine. It exists so whoever picks this up knows what was actually checked.

```yaml
extracting_agent:
  model: Claude Opus 5 (1M context)
  host: Claude Code CLI
  date: 2026-10-28 (earlier passes: 2026-10-19, 2026-10-23)
  working_directory: /home/anant/Projects/orbit

capabilities_used:
  shell: ran the full check suite, the dev build, and live HTTP against the running service
  file_tools: read and wrote the repository
  sqlite_via_python: read the live workspace and verified entry counts after each test
  gh_cli: read issues and the arkitype method repository
  xwd: captured the window as the user left it
  marionette: >
    drove the user's own Firefox profile headlessly to reinstall the extension and run the import
    — see the import note under verification_status

capabilities_missing:
  - gap: no GUI automation of the Tauri window
    compensation: >
      Clicking was declined on purpose — synthesising X11 input while the user is at the keyboard
      captured the wrong window once. Everything reachable only by clicking is marked unverified
      below rather than assumed.
    confidence_effect: interface behaviour in 04 is verified by build and unit test, not by use
    no_longer_applies_to: >
      The *extension* can be driven without touching the user's keyboard. Firefox runs headless on
      the real profile with -marionette -remote-allow-system-access; the popup is opened as an
      ordinary tab (moz-extension://{uuid}/popup.html), which has the same privileges as the
      browser-action popup and does not vanish. Marionette refuses to navigate content to a
      moz-extension URL, so the tab is opened from chrome context with the system principal. This
      is how the 2026-10-28 import was run. The Tauri window still has no such route.
  - gap: no second browser engine, no headless Chrome/Chromium
    compensation: Firefox only, driven by the user
    affects: the extension under Chrome's service worker versus Firefox's event page
  - gap: no access to the providers' documentation, because none exists
    compensation: >
      Endpoint shapes were learned from the trace of the user's own real import, plus public
      open-source clients. Reading the browser's cookie store to call the endpoints directly was
      declined — see the closing section of .knowledge/provider.web.endpoints.md.
    affects: the entries marked `guess` in that note
  - gap: Windows and macOS unavailable
    affects: tray, global shortcut, transparent window, folder picker, terminal launch, installers

verification_status:
  observed_running:
    - companion service: /health, CORS preflight, a save reaching SQLite and appearing live
    - rejection paths: no token (401), wrong token (401), web origin with the right token (403),
      GET /pair outside the window (403), a request with no Origin reaching the token gate
    - project import: a Claude project, a ChatGPT project and a chat in one request -> added 3,
      an unknown type rejected; re-posting the same links under new ids -> skipped 2
    - re-link: a loose chat gaining its project on a second import -> linked 1; a third run -> 0
    - refusals: a chat filed under a chat, and a project nested in a project, both dropped
    - the write-back race: reproduced by four rapid batches, then re-run clean after the fix
    - window sizing measured on a HiDPI display: 330x529 open, 20.0% of the work area
    - chat import against live accounts: 437 Claude + 618 ChatGPT conversations
    - workspace integrity after every test: 1081 entries, all probe data removed
    - a full import on 2026-10-28, driven through the extension against both live accounts:
      1081 -> 1135 entries, and 0 -> 817 of 1071 chats filed under a project (411 Claude of 448,
      406 ChatGPT of 623), with no link pointing at a project that was not also imported
    - the link-filling merge on real data: 5 added, 702 already saved, 404 filed on a second pass,
      which is the re-link path running at scale rather than in a unit test
    - Claude projects: array(43) -> 30 stored, archived_at confirmed present on the rows; 13
      skipped on both runs, which settles issue 13
    - ChatGPT projects: the cursor walk followed 7 pages to the end -> 34 stored, against 5 when
      only the first page was read
    - the multi-organization recovery in the wild: one organization answered 200 and the other 403,
      for both the project and the chat list, and the import kept what answered
    - the pairing token surviving a browser restart: the extension was reinstalled as a temporary
      add-on and reported "Connected to Orbit" with no pairing step, because Firefox keeps the
      extension's UUID, its granted origins and its storage.local against the extension id
    - model clients (#224): 24 unit tests in model_clients.rs, run on Linux. Counting fakes show a
      failed path reads no key, sends no HTTP and starts no CLI; a fake `claude` script shows the
      child gets the text on stdin, an empty working directory and no ANTHROPIC_API_KEY, and is
      killed on timeout and on cancel before it finishes
    - OpenRouter (#248): 32 model_clients tests on Linux, including fixed-host enforcement, keychain
      account `openrouter`, recipient `openrouter.ai -> provider/model`, no fallback to another
      vendor or path, tool-free bodies, timeout and cancel, rejection of `:online` variants, and
      HTTP 200 generation errors. No live OpenRouter call was made
    - Guide mode (#226): multimodal model client extension (`complete_multimodal`,
      `PermittedScreenContext`), in-memory BGRA-to-PNG encoding (`assist/frame_encode.rs`),
      multimodal planner (`assist::plan_with_screen`), and Guide client (`assist/guide.rs`)
      verified with unit and integration tests on Linux (including refusal of all 15 Freefall
      acting verbs even if a plan bypasses the planner, fail-closed capture/exclusion checks with
      zero model calls, tool-free HTTP bodies across Anthropic/OpenAI/OpenRouter/Ollama/local
      OpenAI-compatible, CLI multimodal refusal without fallback, and `GuideOverlay` click-through
      pointing + Esc-Esc dismissal). No live multimodal API or Windows WGC frame was run
    - opaque window (#366, 2026-12-23, cloud Linux container): the debug binary under Xvfb and openbox
      at 1920x1080 and 1366x768. Hidden at launch with a tray host, minimised without one; summoned
      by the real shortcut; no always-on-top state on the window; a clicked xterm covers it; Settings
      beside it at 1920 and above it at 1366; opaque over a magenta desktop. The webview against a
      mocked bridge in Chromium: voice, Drive approval, drag, move, restore, floating robot
    - the microphone hold (#366, 2026-12-24, same setup, a noise file as the ALSA default device):
      over a maximised xterm and a maximised Settings while listening, let go when the capture ends,
      microphone closed on minimise and on hide
    - docked rail (#367, 2026-12-24, same setup): both edges, a taskbar resized and moved, 2x, 1366x768,
      restart, drag, toggle, Settings beside it, and two screens faked under GDK and openbox by a preload
      library. The webview against a mocked bridge in Chrome
    - docked rail after review: a quick drag across two faked screens, the floating robot returning to its own
      screen and place, three restarts of it, and the rail resized, moved and tiled by headless sway
    - not observed for #367 (dock.rs and settings_window.rs only type-checked for the first two): Windows, macOS,
      screens with different scales, a Wayland desktop other than sway
    - edge handle and reserved space (#368, 2026-12-25, same setup): X11 strut taken and released on both edges,
      by collapse, hide, SIGTERM and SIGKILL; hover, drag, menu, click, restart, focus kept; two faked screens;
      headless sway with layer shell. The built extension in Chromium against the real app: side panel from a
      content-script click, fallback window, full screen, one handle at a time
    - not observed for #368 (type-checked for the first two): Windows, so no AppBar call has ever run, macOS,
      Firefox, Edge, KDE, GNOME on Wayland, screens with different scales
    - not observed for #366: Windows, macOS, Wayland, a second monitor, a real microphone
    - setup and the microphone (#341, 2026-12-25, same setup): one skip kept in orbit.sqlite and still there
      after a restart with the webview's localStorage deleted; no question at launch, one at the first press of the
      mic button; a saved microphone that does not exist captured from the default and said so. The picker with
      devices, the chord while hidden, and every way out of setup only against a mocked bridge in Chrome
    - not observed for #341: Windows, macOS and its permission prompt, a list of real microphones
  static_analysis_only:
    - the in-page scripting.executeScript fallback, which has never run in a browser here
    - the Firefox host-permission prompt
    - Pair a browser as clicked from the UI — the logic is unit-tested, the button is not
    - the project detail view, its Open project button, and the 3D robot toggle as rendered
    - Windows screen capture (#225, 2026-12-21, cloud Linux container, no Windows machine):
      os/windows/wgc.rs was type-checked and clippy-clean for x86_64-pc-windows-msvc only; it has
      never taken a frame. Unobserved: a real WGC frame, the yellow capture border, the dual-GPU
      adapter choice on a hybrid laptop, the all-zero-frame symptom it maps to GpuMismatch, and
      Windows 10's minimized-window behaviour. The gate, exclusion and error-mapping logic is
      unit-tested on Linux and runs in the windows-latest CI job.
    - macOS accessibility tree (#336, 2026-12-29, cloud Linux container, no Mac): os/macos/a11y_tree.rs
      was type-checked for aarch64-apple-darwin only; no AX call in it has ever run. Its role, password
      and exclusion logic is unit-tested on every OS. The Linux half did read real windows, under Xvfb
      with openbox: GTK 3.24, GTK 4.14 and a page in Chrome for Testing. Its Wayland path ran there
      too, but not on a Wayland session. Unobserved: Qt, Firefox, a scaled display
    - Drive's hands on macOS (2026-12-30, cloud Linux container, no Mac): os/macos/drive.rs was type-checked
      for aarch64-apple-darwin only; no event tap, AX hit test or Quartz event in it has ever run. What it
      decides (which input stops Drive, key codes, click counts, drags, scroll direction) is unit-tested on
      every OS. The Linux half ran the whole loop under Xvfb with openbox against GTK 3.24 and 4.14 windows.
      Unobserved: a real X11 desktop, Qt, Firefox
    - model clients against a real model: no CLI, local model, Anthropic, OpenAI or OpenRouter
      key was called; the Claude Code flags were read from `claude --help` 2.1.353, not exercised
    - the OS keychain on macOS and Windows; only compiled on Linux
  not_implemented:
    - Grok has no import scanner
    - full conversation-history search, local coding-session enumeration

test_counts:
  rust: 28
  node: 22
  note: tests/scanners.test.mjs covers multi-organization recovery, cursor paging to the end, a
        repeated cursor, chat-to-project linking, archived projects skipped, and every generated
        id and link satisfying the service's own rules

build_toolchain:
  observed: pnpm + Vite 6 + tsc, cargo, GitHub Actions, Claude Code as the implementing agent
  provenance: began as a prototype import (commit 58721e2) with a PRD v1.1 handoff

regeneration_requirements:
  - Rust stable and the Tauri 2 prerequisites for the target OS
  - Node 22+ and pnpm
  - a browser that loads an unpacked MV3 extension, for anything touching import or save
  - signed-in Claude and ChatGPT sessions to exercise the import at all
  - fallbacks: without a browser, the service can be driven directly over HTTP with the token from
    the `service` table; without provider sessions, the scanners can only be unit-tested

readme_deviations:
  - The method's extraction README targets a website with a server database. Orbit is a desktop app
    with local SQLite, so `02-database.md` specifies the local schema and the intended per-item
    schema as an open decision, rather than migrations and RLS.
  - No `.arkitype/assets/` screenshots were captured. The window could only be photographed in the
    state the user left it, and clicking was declined. `docs/screenshots/` already holds images of
    the earlier browser layout; 04 stands alone without them.
  - `.manage/` here holds one file per GitHub issue by number, rather than the method's
    ISSUES.md/PROJECT.md/TASKS.json set, because GitHub is the intake and this mirrors it. The
    naming convention is written down in `.manage/README.md`.
```
