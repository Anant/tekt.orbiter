# 04 — Interface

Window behaviour, views, and the extension popup. Sizes, colours and fonts come from the
`SITE PROFILE` in `00`.

## Window

By default the window is the panel: header, tabs, view. It is opaque, starts hidden, is summoned by
the shortcut or the tray, and is held above other windows only while the microphone is open. Everything below about a robot
stage, a pill, a collapsed state or an anchor applies only to the opt-in floating robot
(`floatingRobot`), which shares the same opaque window.

```yaml
default:
  shell: the rail Orbiter Link draws, from browser-extension/rail.css and rail.js. Text tabs, no icons
  header: flat robot glyph, the name, Pair when no browser is paired, dock to the other side, Settings, collapse, hide
  position: >
    SITE PROFILE.window.rail, flush with the left or right edge of the work area (dockSide). One 1px line,
    on the side facing the work. A drag ends against the nearer edge of the screen the pointer let go on. It
    follows the work area within two seconds. On Wayland the compositor places it, the line goes all
    round and the side controls are off.
  screen: >
    called from hidden, the one in use; raised from behind other windows, its own. The move shortcut
    brings it to the one in use, on the same side.
  collapsed: >
    SITE PROFILE.window.sliver, a window of its own flush with the dockSide edge and exactly as large as it
    looks. Esc, the shortcut and the collapse button leave it; X, the tray and closing do not. Click opens
    the rail, a drag moves it up and down (kept per screen), right click has the side, Hide for now and
    Always hide. It never takes the keyboard or screen space. Not shown over a full-screen window, over
    Settings, or while the browser in front shows Link's own handle.
  room: other windows stop at the open rail where the system allows it. See 03, reserved screen space.
  summon: >
    hidden, minimised or unfocused is raised; focused opens Find; focused on Find hides. An idle voice
    drawer closes for Find. One Drive is using stays.
  settings: >
    centred, and off the rail if that would cover it. Above it where the screen cannot hold
    both. The rail never moves for it. A floating Orbiter moves over instead, if that alone makes room. Maximised, it keeps its size and Orbiter comes up over it.
  voice: >
    a live microphone brings the window up without focus, as its indicator. It goes away again when
    voice ends with nothing to show; a chooser or a result voice opened is something to show. Held on
    top while the microphone is open. On Windows it is shown, held and let go without ever being
    activated (os/windows/quiet.rs). A hidden rail docks on the screen in use as it comes up, as for any
    show. Voice moves or resizes nothing that is already up, Orbiter or Settings, whatever gets the
    focus meanwhile; on a closed robot the pill lies over the robot instead of growing the window.
    Hiding or minimising the window stops the microphone, and on
    Wayland, which cannot hold a window on top, so does leaving it.
floating_robot_states:
  collapsed: robot stage, with the pill appearing on hover or keyboard focus (native only)
  expanded:  robot stage + pill + panel
sizing:
  rule: >
    The open widget stays inside SITE PROFILE.window.footprint of the monitor's work area, holding
    the design proportions until it no longer fits, then clamped to `minimum`. It scales DOWN from
    the design size, never up.
  ratio: min(1, sqrt(workArea.w * workArea.h * footprint / (design.w * design.h)))
  layouts: >
    src/footprint.mjs, one per monitor. normal; compact below SITE PROFILE.window.compact_below_width
    — a tighter layout, not a smaller font alone; tiny when also on a work area under
    SITE PROFILE.window.short_below_height, or when the open window is shorter than the design height,
    with a smaller robot and pill. Chosen from the open size, remembered or fitted, in both states, so
    opening and closing never changes it. A grip drag of the open window chooses again when it ends.
  collapsed: >
    only as wide as the pill with its labels (354, or 318 compact and tiny) — a closed window
    still takes the clicks under it. Height 270, 205 or 180, less
    the stage height given back when the robot is off, never under the window minimum.
  placement: >
    Anchored on the robot (src/placement.mjs), so opening and closing never moves it. The panel
    opens below when it fits, above when it does not and there is more room overhead — the pill then
    sits between panel and robot. Near a side edge the window stays inside the work area and the
    robot slides toward the edge within it, so in a corner the panel opens diagonally away. Where
    neither side has room the panel is shortened (it scrolls, never below `minimum`) rather than
    moving the robot. Closing returns the window to exactly where it was opened from, unless it was
    dragged while open; closed, only the robot must stay on screen, so the window's empty
    margin may overlap the Dock or an edge, and where the pill would land behind the Dock or taskbar
    it moves above the robot — re-checked after every drag of a closed robot. Chosen when the panel opens or closes, never in use.
  measured: >
    1280x680 work area: 330x430 open, 318x180 closed. 1536x824 (1080p at 125%): 330x460 and
    318x180. 1920x1040: 386x621 and 318x205. Large screens: 510x820 and 354x270. Unit-tested and
    rendered in Chromium; not yet seen in a native window at these sizes.
dragging: from the rail's header (see position), the robot or any empty part of the open panel; a click under 5px still toggles
double_click: >
  on the robot, hides Orbit to the tray — only when a tray exists, so it can never strand the
  window. A single click on a collapsed robot waits 220ms to tell the two apart; an open one
  closes at once.
chrome: no decorations, opaque, an ordinary window in the stack, absent from the taskbar when there is a tray
shortcuts:
  global: SITE PROFILE.window.shortcut toggles visibility, also in the tray menu
  move: >
    SITE PROFILE.window.move_shortcut moves the rail onto the active screen. For the floating robot the place is chosen
    in About: under the cursor (the pill's center, clamped to the work area), the center, or a
    corner with a small margin inside the work area. The pointer picks the screen; the focused
    window is the fallback when the pointer cannot be read. The chord is not rebindable — the
    summon chord is not either. It is not Ctrl/Cmd+Shift+Space, and not Cmd+Option+M.
  push_to_talk: >
    Default Ctrl + Alt + Space, hold to talk and release to send. Toggle is an explicit setting
    and the fallback where key-up is not reported. The chord cannot clash with summon, move, or
    the in-window search chords.
  in_window: >
    SITE PROFILE.window.search_shortcut focuses Find. Escape steps back one level:
    clear the search text, then hide the search (the panel closes and the pill stays),
    then hide the pill. Without the floating robot the second step hides the window. The same order applies while the caret is in the search field.
    A dialog, the row menu, or an open project closes before any of those. Hover or
    keyboard focus shows the pill again after it was hidden.
tray_menu: [Show/Hide, Preferences, Pair a browser, Quit]
tray_double_click: >
  Windows only — opens robot, pill and panel on Find, with the menu moved to the right button.
  macOS keeps its menu-on-click convention; a Linux AppIndicator tray reports no clicks at all.
```

## Views

```yaml
views:
  new:      { purpose: launch a provider, shows: importable and web providers as cards. Once the index has been read, an empty index says "0 saved conversations yet" and offers Start a new chat or Import existing chats with Orbiter Link, which opens Settings on Connect. A saved index shows the count and opens Find. The cue stays blank until the read returns. }
  find:     { purpose: search saved work, shows: one-line rows, filters by provider, order: pinned first, then most recently updated (the default) or alphabetical. The choice is kept in settings. A row whose source browser Link recorded shows that name and a small mark. A missing row shows neither. The context menu includes Open in…, the same browser list as Default browser. }
  projects: { purpose: list projects, detail: folder, actions, and the chats filed under it. By tool lists each provider row; Virtual groups rows whose canonical names match (#34), stacks the source marks, and opens a shelf whose chats are the union. Link's project list does the same grouping, and opening a combined row lists the member projects and the chats filed under them. Saving from a shelf files under the selected tool's member when that choice is unique. Inbox and .inbox stay apart. }
  settings: { purpose: preferences, see below }
row_density:
  rule: >
    One line per entry. The same screen area that shows 10 threads in Claude or ChatGPT must show
    about as many here; an early build showed four. 30px a row, 28 compact: icon, title, then service,
    browser and note. Under 480px wide the text after the title gives way to the browser mark, and the
    tooltip carries it.
project_detail_actions: [Add related chat, Open project, Open coding tool (code providers only)]
find_and_projects:
  chrome: >
    One search line (count and Collapse in it), one control bar (scope, sort, Save chat), the rows,
    then the footer. No heading. 123px in all, so the default 620×540 window and the 330×430 floor
    both open on five whole rows. The > hint is one line, only while a prompt is typed. Held by
    tests/find-layout.test.mjs.
  apps_filter: >
    The provider chips (Apps) sit under the saved list, in the panel footer beside Settings, so
    chats, projects, and bots are the first rows. The list shrinks and scrolls; the chips stay on
    screen in every open layout, including the 330×430 floor. They keep to one row: under 480px
    wide they are icons, and at a larger UI scale they scroll sideways.
resize_affordance: >
  The floating robot's window only. No decorations, and the window is resizable. Edges and corners draw a grip. The bottom-right
  corner is the clear one. A grip calls startResizeDragging. The footprint pass still owns
  open and close, and layoutOf stays on the footprint width.
setup:
  steps: [OpenRouter Key, OpenAI Key, Mic & Voice, Pair Browser]
  optional: every one, and labelled so. Nothing waits on a key, a microphone or a browser.
  dismissed_by: a skip, Continue, Finish, another Settings page, or closing Settings
  after: Settings opens on AI & Voice. The Setup Wizard entry still opens it.
voice:
  consent: >
    Asked at the first press of the chord or the mic button, or when Voice is turned on in Settings.
    Never at launch or by setup. The mic is off by default. Allow and Not now are both unfocused. Not now leaves the mic off. Screen capture is not mentioned as a request
    and is not prompted.
  indicator: while the microphone is open, a visible indicator says Listening. The overlay names
    Working or Inserting after the mic closes. Stop on the overlay cancels the session.
  dictation: >
    Typed into the field that had the caret when the key went down, read before the microphone opens.
    Never into Orbiter: started from Orbiter, it goes back to the window used before it (Windows).
    When that target is gone, or there is none, the words are copied and the message says so, with
    the paste keys. They replace what was on the clipboard and stay out of its Windows history. A
    password field gets neither, and Enter is never pressed.
  kill_switch: Esc Esc stops listening and dictation. A single Esc still steps the window and
    still reaches other applications.
pair_badge: >
  While no browser is paired, and only after the service has answered, the header carries a red
  Pair badge (the floating robot, a bubble). It stays off the pill so the actions stay clickable. It opens Settings on Pairing.
settings_frame: >
  Opening Settings borrows a slightly larger frame (src/settings-frame.mjs) and restores the
  previous size on close. outerSize is not trusted where it still matches the last setSize
  request within the GTK border. Collapsing clears the borrow. The footprint function is not
  given a new layout.
preferences_shape: >
  A tabbed accordion. Tabs are Setup, Work, and More. One section is open. The order is what
  has to be set up first.
preferences:
  - id: pairing
    tab: Setup
    title: Connect
    note: "Dismissible first-run checklist: install Orbiter Link, pair, import, optional assistant. The Pair bubble opens this section. Dismissing the checklist does not block the rest of Settings. The status line names the browser Link reported (`paired.kind`). A renamed label stays, with the reported browser in parentheses."
    controls: [Install Orbiter Link, Pair a browser, Forget pairing]
  - id: connection
    tab: Setup
    title: Connection
    note: "Check and repair writes Claude Desktop only, after a timestamped backup. Other clients are copy-only."
    controls: [Check and repair, Copy connection JSON, Copy MCP URL]
  - id: ai-models
    tab: Setup
    title: AI Models
    note: "L0 placeholder. After Agents / MCP. Separate Voice commands (default Off / keywords only) and Guide (default Off; vision only; signed-in CLI refused). API keys for Anthropic, OpenAI and OpenRouter live in the OS keychain. Lane A2 fills the controls. #284 will move this section onto the Connect tab."
    controls: []
  - id: providers
    tab: Work
    title: Providers
    controls: [Claude, ChatGPT, Grok, Gemini, Copilot]
    note: "Each can be off. One stays on. One can be the default. Icons on each row. Grok bots are not a row: they import with Grok."
  - id: sync
    tab: Work
    title: Sync
    note: "Live counts, last sync, re-sync of the local index, backup, and restore. A provider import still runs in Orbiter Link."
  - id: message-text
    tab: Providers & Sync
    title: Message text
    controls: [one switch per provider, Recall]
    note: "Off for every provider. Turning one off asks first when that deletes text. A deletion that could not finish shows Retry deletion in place of the switch. Desktop app only. Says the text is not encrypted, is left out of backups and MCP, and that nothing sends it yet. Recall lists source chats and what was searched."
  - id: appearance
    tab: More
    title: Appearance
    controls: [Floating robot, 3D robot]
    note: "What Orbiter does, and the robot."
  - id: voice
    tab: More
    title: Voice
    note: "L0 placeholder, at most 6 rows once filled. Enable voice, consent, microphone, push to talk, dictation, Guide. Under Guide, the apps Guide and Drive never touch. Everything off by default. Microphone input lists the system default first, and keeps a picked one that is not connected, marked so. Lane A2 fills the controls. #284 will place this between Window & Robot and Opening Chats on the Preferences tab."
    controls: []
  - id: behavior
    tab: More
    title: Behavior
    controls: [Move Orbiter, Push to talk, Default browser, Provider browser, Type into an open chat, Microphone]
    note: "The shortcuts, where the move shortcut puts Orbiter, the push-to-talk chord, and which browser opens web chats and links. System default, or a paired browser (its kind, shown with the rename) or an installed browser. No profile. Each provider can override that choice (Same as the default, System default, or a named browser). Precedence is the provider, then the global choice, then the system default. A choice that is unpaired, forgotten, or not installed opens in the system default, and the status says so. The microphone is off until the user allows it."
  - id: advanced
    tab: More
    title: Advanced
    note: "Current version, the channel named by that version, and Check now. The channel is not a switch."
  - id: about
    tab: More
    title: About
    note: "BSL 1.1, Anant Corporation copyright, and third-party attribution. Full texts are in NOTICE and THIRD_PARTY_LICENSES/."
  removed: ["Sync (Coming soon)", "Show Grok"]
notices: one toast, naming what happened — "Saved 3 chats from your browser",
         "Filed 7 chats under their projects"
accessibility:
  - every switch is role=switch with aria-checked
  - the robot has an aria-label; the flat mark is aria-hidden behind the labelled button
  - prefers-reduced-motion stops the robot's idle motion and all animation
  - a WebGL failure falls back to a visible mark, never a blank area
```

## The robot

```yaml
robot:
  implementation: procedural Three.js geometry — a prototype stand-in, replaceable by a GLB
  loading: lazy, in its own chunk; when the toggle is off Three.js is never fetched or parsed
  prop_surface: "{ active }" only — deliberately thin
  flat_state: the SITE PROFILE mark, and the stage gives its height back to the window
  intent: >
    To become a humanoid assembled from a declarative genome — a JSON configuration of colour,
    shape and feature, with parts reacting to specific values. The thin prop surface and the lazy
    module boundary are what keep that swap cheap. Nothing else in the app should reach into it.
    See .manage/issue.0017.robot-genome.md
```

## Browser edge handle

Off until turned on in Orbiter Link's settings, and only on sites it already has access to. The desktop's
handle, drawn in a closed shadow root by `browser-extension/sliver.js`: 4 x 48, 24 x 48 under the pointer,
against the page's edge or its scrollbar. A click opens the side panel, or the quick panel in a small
window if the browser refuses. Side, height and hidden are kept per site. Gone in full screen and while
the panel is open.

## Browser extension popup

The built popup loads shared tokens from `src/ui/tokens.css` and local DM Sans and Manrope
font faces. The existing popup keeps its Segoe UI stack. New lists can use `.ui-result-row`
for transparent rows with a faint divider or add `.ui-result-row--borderless` to remove it.

```yaml
controls:
  - { id: status,      shows: whether Orbit is running, and on which port }
  - { id: connect,     label: Allow Orbit access, when: the host permission is not yet granted }
  - { id: pair,        label: Pair with Orbit, when: unpaired and the pairing window is open }
  - { id: title,       control: text, purpose: the name to save the current tab under }
  - { id: save,        label: Save this chat }
  - { id: import,      label: Import existing chats and projects }
  - { id: disclosure,  shows: "what import reads, before the first one. Text and answer: browser-extension/background/disclosure.js" }
  - { id: import-privacy, label: "What import reads, and turning it off", when: the person has agreed }
  - { id: auto-import, label: Import new chats automatically, control: checkbox, default: off, when: the person has agreed }
  - { id: progress,    shows: per-list progress, and "Filed N under their projects" }
  - { id: report,      label: Copy import report, with a textarea fallback when the clipboard is refused }
queueing: >
  with Orbit closed, a save waits in the extension and is sent the next time the popup opens with
  Orbit running
icons: distinct from the desktop icon, so the browser's own extension list is unambiguous

open_decisions:
  - id: launcher-scope
    question: Do Claude Code and Codex return to the launcher, and when?
    status: deliberately cut; the gate and adapters exist and are tested
    see: .manage/issue.0005.code-tools-in-launcher.md
  - id: find-in-extension
    question: Searching and starting chats from the popup
    see: .manage/issue.0010.extension-search.md
  - id: restore-position
    question: Where does the window reappear after being hidden?
    see: .manage/issue.0012.window-restore-position.md
```
