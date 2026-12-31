# 03 — Software

Application logic: the native commands, the companion service, the import scanners, and the merge
rules. Product-specific values come from the `SITE PROFILE` in `00`.

## Native commands (Tauri IPC)

```yaml
commands:
  capabilities:     { returns: "{ os, docks, layered, shortcut, shortcut_label, move_shortcut, move_shortcut_label }", purpose: what this platform supports }
  screen_pointer:   { returns: "{ x, y, points } or null", purpose: "the cursor, in points on macOS and physical pixels on Windows. Null on Linux; the window then asks Tao, and ignores Wayland's false (0, 0)." }
  focused_point:    { returns: "{ x, y, points } or null", purpose: "center of the focused window, physical pixels, Windows only. Elsewhere null — the pointer is the active screen." }
  set_dock:         { args: { side, floating }, behaviour: "src-tauri/src/dock.rs stands the rail against that edge. The webview owns the setting and calls this when it changes; at launch Rust reads the saved one itself. With floating true the rail stands down." }
  dock_drag:        { behaviour: "called as a drag of the rail starts. Rust watches for the release and docks the rail on the screen under the pointer at that moment. Not called for the floating robot, or on Wayland." }
  reveal_pill:      { behaviour: "show and raise the window. Does not open Find. Windows and Linux ask for no keyboard focus; macOS may take it. An open Settings window stays above. The webview is not granted show or unminimize." }
  hide_window:      { args: { away }, behaviour: "put the window away. `collapse` leaves the edge handle, `hide` leaves nothing, `back` leaves the handle as it was. All three stop a live microphone, since the window is its indicator, and give back the reserved screen space." }
  set_sliver:       { args: { on }, behaviour: "the edge handle setting. The webview owns it and calls this when it changes; at launch Rust reads the saved one itself." }
  sliver_look, sliver_hover, sliver_press, sliver_open, sliver_menu, sliver_nudge, sliver_drop: "sent by sliver.html only. src-tauri/src/sliver.rs places the window; the page draws it and reports the pointer. nudge and drop are for Wayland, where Rust cannot see the pointer."
  load_data:        { returns: workspace JSON, purpose: read the whole workspace }
  save_data:
    args: { json: string, removed: "string[]" }
    behaviour: >
      Reads stored JSON inside the storage lock and keeps any entry the window neither sent nor
      names in `removed`, then re-applies the size limit. This is what stops a window save from
      overwriting a concurrent service write. See knowledge principle 7.
  open_url:         { args: { url }, behaviour: validated against provider hosts, then opened in the system default browser. The window calls this when the saved default browser is the system default, or when that choice can no longer be launched. }
  installed_browsers: { returns: "{ name }[]", purpose: browsers this computer can launch, names only }
  source_browsers:
    returns: "{ id, name, profile }[]"
    purpose: >
      Source browsers Link recorded for indexed items. Pairing keys are not included.
      A chat with no row is absent. The window does not guess. The list is empty when
      the table does not exist yet, and reading it does not create the table.
  open_in_browser:
    args: { url, browser: "a name, or { name, profile }" }
    behaviour: >
      Same URL check as open_url, then the named browser. A browser that is not installed
      opens in the system default, and the result says which one was missing. The URL is one
      argument. macOS launches the browser binary so a profile flag is not dropped.
  open_folder:      { args: { folder }, behaviour: reveal a local path }
  pick_folder:      { returns: path or null, behaviour: native folder picker }
  export_backup:    { behaviour: write the workspace to a file the user chooses }
  client_status:    { args: { provider }, returns: sign-in posture of a local coding tool }
  launch_code:      { args: { provider, folder }, behaviour: gated terminal launch, API keys scrubbed }
  service_info:     { returns: "{ port, paired[], pairing_seconds }" }
  start_pairing:    { returns: seconds, behaviour: open the pairing window }
  stop_pairing:     {}
  unpair_browsers:  { behaviour: new token, every browser must pair again }
  check_claude_desktop:
    returns: "{ status, changed, path, backup, message }"
    behaviour: >
      Reads Claude Desktop's config and does not write it. status is missing, valid, stale, or
      malformed. The pairing token is not returned.
  connect_claude_desktop:
    returns: "{ status, changed, path, backup, message }"
    behaviour: >
      Check and repair of the stdio MCP entry. A timestamped backup is written before any change.
      A valid entry is left unchanged. A malformed file is left unchanged and no backup is written.
      The pairing token is not written. Other MCP clients are not written.
  mcp_link:
    returns: "{ url, connection }"
    behaviour: >
      The loopback MCP URL (`http://127.0.0.1:<port>/mcp`, no token) and the Streamable HTTP
      connection JSON. The token is only in `connection`, and only because Preferences copies it.
      The command does not write a file.
  search_index:
    args: { query: string, provider: string, scope: string, sort: string }
    returns: "id[]"
    behaviour: >
      Find calls index::search. Folder matching stays on for the window. HTTP GET /search
      and MCP index_search use the same function.
  push_to_talk_settings:
    returns: "{ enabled, chord, mode, effective_mode, supports_release, registered, available }"
    purpose: the saved push-to-talk chord, hold/toggle mode, and whether the user opted in
  set_push_to_talk_settings:
    args: { chord: string, mode: "hold | toggle", enabled: bool }
    behaviour: >
      Validates the chord against known key names, refuses a clash with the summon, move, or
      in-window search shortcuts by name, and writes settings only after a replacement chord
      registers. The hotkey is registered only while enabled is true. A refused registration
      leaves the previous chord and the saved settings in place.
  model_recipient:
    args: { selection }
    returns: "{ id, name, destination, billing, billing_note, model }"
    behaviour: >
      Validates a model selection (path and billing must agree; Codex is refused as having no
      tool-free mode) and names who would receive the text. An OpenRouter recipient is shown as
      `openrouter.ai -> <provider/model>`. Starts nothing, sends nothing (#224, #248).
  model_route_intent:
    args: { call_id, selection, request: "{ utterance, intents[], timeout_ms? }" }
    returns: "{ intent, query, confidence, recipient }"
    behaviour: >
      One text-only call on exactly the selected path: signed-in Claude Code (answer-only, tools,
      MCP, hooks off, text on stdin), a loopback local model, or the user's own key from the OS
      keychain (Anthropic, OpenAI or OpenRouter at a fixed host). Refuses an unconfirmed recipient,
      never falls back, refuses any tool call in the reply, 0.25-20 s bound. Errors are
      "{ code, message, recipient? }".
  guide_mode_rust_seam:
    internal: true
    behaviour: >
      Phase 1B Guide mode (#226) extends `model_clients` with `complete_multimodal` and
      `PermittedScreenContext` (one in-memory PNG frame from `assist::frame_encode`, tool-free
      across Anthropic, OpenAI, OpenRouter and loopback Ollama/OpenAI-compatible HTTP paths;
      CLI multimodal is refused without fallback). `assist::plan_with_screen` feeds the permitted
      frame and bounds to the Rust assist planner (#235), and `assist::guide::run_guide_turn` /
      `apply_guide_plan` renders non-acting point/draw/explain lines via `GuideOverlay` (#236)
      while refusing every acting command at the client boundary (`bad_command: guide mode never
      acts`) with no input-posting trait imported. Phase 1A stays free of screen-capture prompts.
      `voice_host::guide` connects it (#337); see `guide_look`.
      Phase 1B Drive (#227) starts only through an explicit Drive::begin with a native window
      prompt and a live takeover monitor. Drive::run_turn rechecks planner gates, asks once per
      action and compares live target identity and parameters before each tagged event. When the
      request names an app (`stage::leading_open`, or `DriveRequest.leading_app`), Drive opens it
      without a model call, and a click, double click, key, typed text, move or scroll classified
      `Other` inside that window runs after the 3-second countdown instead of asking. Everything
      else asks, and without a named app every step but a move or scroll asks.
      `drive::safety::Classifier` (#338) decides the class, from lists in `safety/lists.rs`: `Other`
      needs a listed control with a known role and a readable name on no risk list, and anything it
      cannot vouch for is `Unknown` and asks. Text found on the screen and not in the request is
      `Copied` and asks. A paste is `Paste`: it always asks, names the window (`Scene::place`) and
      gives Cancel the keyboard. The tree is read and classified again right before a counted-down step.
      The user's exclusions (`guide_excluded`) hold for Drive and Guide; an unreadable list stops
      Drive. Stop is the panel, the tray (`voice_host::stop_everything`), double Esc, or a key,
      scroll or click outside Orbiter. A window with too
      few controls may be planned from one in-memory picture (`drive::sight::frame_if_thin`). The
      Windows, X11 and macOS adapters require a pinned foreground window and live application
      parameters. `platform::drive_ready` says whether this session has one, before consent.
      Consent, approvals and input state stay in memory and end with the session.
  guide_look:
    args: { request }
    returns: "{ id, app, disclosure }"
    behaviour: >
      Windows only. Names the front app window that is not Orbiter's and who would receive its
      picture. Takes no picture and sends nothing. Refuses unless Guide mode is on, its model is a
      confirmed recipient, and the app is not excluded. Microphone consent is not asked for: it is
      another permission (principle 8).
  guide_start:
    args: { id }
    returns: "{ id, text[], cues[], notes[], escape }"
    behaviour: >
      One approval, one picture, one model call. Refuses a used or replaced id, a changed model and
      a window that moved. Reads the excluded apps again, and once more after the picture is taken.
      A Stop during the capture closes it without waiting for a frame. The pointer stays up after the reply. No position is returned.
  guide_show: { args: { id, cue }, behaviour: move the pointer to another step of that answer; no picture and no model call }
  guide_hide: { behaviour: take the pointer down and stop a running Guide turn; a voice or Drive session goes on }
  model_cancel:     { args: { call_id }, returns: bool, behaviour: cancel an in-flight model call; the request is aborted or the CLI child killed }
  model_key_set:    { args: { vendor, key }, behaviour: "store the user's own key in the OS keychain only; never returned" }
  model_key_present: { args: { vendor }, returns: bool }
  model_key_delete: { args: { vendor } }
  voice_settings_get: { returns: "{ code: unsupported, message }", purpose: "L0 stub. Lane C1 returns VoiceSettings." }
  voice_settings_save: { returns: "{ code: unsupported, message }", purpose: "L0 stub. Lane C1 persists VoiceSettings." }
  microphones:       { returns: "[{ id, name, is_default }]", behaviour: "names and ids only. Opens no stream, so no system asks for permission. On ALSA, one row per card." }
  setup_dismiss:     { behaviour: "keeps the settings row setupDismissed, which settings_snapshot returns as setup_dismissed. A workspace save does not name it." }
  voice_consent_set: { returns: "{ code: unsupported, message }", purpose: "L0 stub. Lane C1 records voice consent." }
  model_list: { returns: "{ code: unsupported, message }", purpose: "L0 stub. Lane C1 lists model paths and key presence." }
  model_test: { returns: "{ code: unsupported, message }", purpose: "L0 stub. One short request on the chosen path; never a fallback." }
  disclosure_lines: { returns: "{ code: unsupported, message }", purpose: "L0 stub. Lane C1 returns disclosure::lines()." }
  stt_models: { returns: "{ code: unsupported, message }", purpose: "L0 stub. Lane C2 lists src-tauri/stt-models.json." }
  stt_model_download: { returns: "{ code: unsupported, message }", purpose: "L0 stub. Download only after explicit consent." }
  stt_model_cancel: { returns: "{ code: unsupported, message }", purpose: "L0 stub. Cancel an in-flight model download." }
  stt_model_remove: { returns: "{ code: unsupported, message }", purpose: "L0 stub. Remove a downloaded local model." }
  voice_status:     { returns: "consent, listening, phase, kill_switch, notice, snapshot", purpose: "what the voice session is doing" }
  voice_stop:       { behaviour: "cancels every worker of the live session and returns at once. Does not wait on STT, search or a model." }
  set_microphone_consent: { args: { granted }, behaviour: "records the user's microphone consent. The mic stays closed until granted. Turning it off stops any live session except Guide's, which does not listen." }
  voice_ptt:        { args: { pressed }, behaviour: "push-to-talk. Refused until microphone consent is granted. A missing adapter is a named error." }

# Phase 1A local STT for #216: sherpa-onnx behind cargo feature stt-local.
# Rahul's lock supersedes the earlier whisper-rs pick from #272.
# voice::Transcriber (&[i16]) stays the only STT trait. select_transcriber returns
# exactly the saved engine: none, SherpaStt for an installed local model, or
# OpenAiStt with the keychain key and a confirmed recipient. A missing model,
# a build without stt-local, a missing key, or an unconfirmed recipient fails
# loudly. No silent fallback between engines.
# Hosted STT is OpenAI gpt-transcribe with the user's own key only.
# See research/local-stt.md.

voice_settings_contract:
  defaults: "enabled false, engine none, intent none, guide none. Zero model calls on a fresh install."
  voice: "{ enabled, consent: { version, at } | null, dictation, guide, guide_excluded: string[], microphone: { id, name } | null, stt: { engine: none|local|openai, local_model, language, confirmed_recipient } }"
  consent: "for the microphone only. Refusing it leaves guide and guide_excluded as they are."
  microphone: "null is the system default. A save without the field keeps the stored one. If it is gone when a capture opens, the default is used and voice_status.notice says so. A refused permission or a busy device is an error, not a fallback."
  guide_excluded: "added to the built-in list. An entry that names no app is refused. A save without the field keeps the stored list; a stored list that cannot be read turns guide off."
  models: "{ intent: Selection | null, guide: Selection | null } using model_clients::Selection as-is"
  keys: "OS keychain service orbiter.model-key. *_API_KEY environment variables are never read."
  fallback: "none. A missing engine, provider, or key stops and says so."
  openrouter: "provider.allow_fallbacks false, require_parameters true, data_collection deny"
  disclosure: "src-tauri/src/disclosure.rs writes every <what> → <where> line. L0 lines() is empty."
  local_models: "moonshine-tiny-en default English; parakeet-tdt-0.6b larger/multilingual. Downloaded only on consent. url and sha256 pinned in Lane C2."

voice_recognition:   # src-tauri/src/voice (#334)
  endpoint.rs: "loudness against a learned noise floor. Cuts at a 600 ms pause, 200 ms once 10 s long, always by 15 s. What follows a cut at 15 s is kept however short. No model."
  live.rs: "each sample goes in once. A finished utterance is recognised once and kept; only the open one is read again. A word shows when two readings agree."
  partial.rs: the preview worker and its voice:partial-transcript events
  deadline.rs: "8 s plus the length of the recording. Also the OpenAI upload limit, there never under 21 s. OpenRouter goes through post_json and still stops at 21 s."
  final_text: "15 s or shorter is recognised whole; longer is the kept utterances plus the last. A hosted engine always gets the whole recording."

voice_intent_routing:
  default: grammar only; zero model calls
  opt_in: >
    Unresolved utterances go through model_clients on the path the user chose, after the
    recipient is confirmed. Dispatch is bound to that same recipient. Local model is the
    suggested path; CLI and own key stay explicit. Invalid model output falls back to local
    search. A failed path is a clear error, never retried on another billing source. Session
    cancel aborts inference (#234). Grammar is voice/intent.rs (#217, #331):
    parse is pure, execute takes the Host. src/voice-routing.mjs mirrors it, held to it by
    tests/fixtures/voice-grammar.json, which both suites run. "open <item> in <browser>" names a
    browser only at the end, only from the fixed list in OPEN_IN, and only when no saved title
    reads that way itself (#342). With no model chosen, speech no
    verb claims is refused with NOT_A_COMMAND rather than dropped (#363).
  host: "{ memory: Option<Arc<dyn MemoryIndex>>, drive }; memory None answers 'No saved chats yet', never Drive"
  screen_verbs: refused unless the Drive panel is open, or the words ask for an app
  os_requests: >
    voice/os_intent.rs. "open <app> [to|and|then <task>]" and "switch to <app>" start Drive through
    drive_start, before dictation, before the window and in voice_run. The app has to be installed
    or open (launcher and switcher traits, no list here), and an exact saved name wins. Other
    phrasing goes through the opt-in model, whose answer is held to the same two checks. Dictation
    on is never sent to the model unless it was addressed to Orbiter and nothing saved matches.
  intents: [search, open, focus, launch_app, drive_app, switch_app]
  urls: copied from an index hit; never taken from the utterance or the model

events_emitted:
  open-launcher: shortcut or tray asked for the finder
  dock-side:     the rail was dragged to the other edge; the window saves the side
  dock-notice:   a sentence to show, when the move shortcut could not move the rail
  sliver-off:    Always hide was chosen on the edge handle; the window saves the setting
  sliver-look:   to the handle only. Which side it is on
  move-pill:     floating robot only. The move shortcut asked the window to place the pill; the window saves the new position the same way a drag does
  chats-added:   items the service added or re-linked, so the window merges rather than re-reads
  source-browsers-changed: Link stored a source browser for at least one indexed item
  voice-status:  the voice session started, stopped or changed phase
  voice-command: speech for the window's own panels (Guide, Drive), or addressed to Orbiter
  drive:asked:   Rust started Drive on a request it heard. Carries the request, so the panel shows it running
  drive:ended:   "how that Drive ended: { ok, message }, the same text Start Drive gets back"
  guide:pointer: "the Guide pointer came down; carries the answer's id and why"
  voice-find:    show matches; carries query, provider, scope, the prompt apart from the query, and
                 ids when a bot's alias chose the rows, since no index holds an alias. browser is
                 the one that was named: the row the person chooses opens there
  voice-open:    open one saved link; carries a prompt when one was spoken, which is never sent, and
                 browser when one was named. Without it the window uses the source browser Link
                 recorded, and without that the default-browser settings
  voice-new-chat: start a chat with a provider; the prompt is placed, never sent
```

## Companion service

```yaml
bind: loopback only, first free port from SITE PROFILE.service.ports
routes:
  GET /health: { auth: none, returns: "{ orbit: true, version }" }
  GET /pair:
    auth: inside the pairing window only
    callers_allowed: [Extension, Headless]
    returns: the token
    note: >
      a web-page caller is refused even with the correct token. An optional
      `sourceBrowser` query value (a browser name, or JSON `{ name, profile }`) is
      stored for that paired browser. Absent, pairing is unchanged. An optional
      `browser` query value (`{ "name": "Brave" }`, or a plain name) is the browser
      Orbiter Link itself is running in. It is stored as `paired.kind` and shown in
      Connect. A missing `browser` is not guessed. It does not write `source_browsers`.
  GET /voice/status: { auth: token + extension-or-headless caller, returns: voice snapshot }
  POST /voice/stop:  { auth: token + extension-or-headless caller, behaviour: "Controller::stop. Returns without waiting on a worker." }
  POST /chats:
    auth: token + extension-or-headless caller
    body: "{ items: [...] } or a single item. Optional sourceBrowser on the body or on an item."
    returns: "{ added, linked, skipped, rejected }"
    note: >
      sourceBrowser is stored per item id in source_browsers, not on the item row.
      A missing field does not guess a browser. An item with no row reads as unknown.
      Link sends `sourceBrowser: { name }` on this body when it could name itself.
      That is the same name as the `browser` query, and it is not a profile.
      The query alone still does not write an item row. A write emits
      `source-browsers-changed` so the window can read the list.
      Link also sends `browser` (`{ "name" }`) on this route and on /apps, /search,
      and /renames, so a browser that paired before the report existed is named
      on its next call. `/health` does not carry it.
  POST /handle:
    auth: token + extension-or-headless caller
    body: "{ tab: number, up: bool }"
    note: >
      A tab has Orbiter Link's edge handle in sight, or no longer does. Held in memory for 45 seconds and
      said again every 20. The desktop's handle stands down while that browser is in front. It carries no
      address.
  POST /primes/claim:
    auth: token + extension-or-headless caller, loopback Host
    body: "{ id }"
    returns: "{ prime: { id, provider, url, prompt } }, once. 404 after that, or after a minute."
    note: >
      A prompt typed in desktop Find. The window opens the chat with
      `#orbiter-prime=<id>` on the link and Orbiter Link claims it from that tab. The
      prompt is in memory only (`src-tauri/src/handoff.rs`), never in the link or the
      database, and no route lists the ones that are waiting.
  POST /primes/result:
    auth: token + extension-or-headless caller, loopback Host
    body: "{ id, ok, report }"
    note: "Emits `prime-result`, which the window shows. 409 when that prompt was not claimed."
caller_classification:
  Extension: an extension origin
  Headless:  no Origin header — the shape Firefox sends once the host permission is held
  Web:       a page origin; refused on every route that matters
token: 64 hex chars in the `service` table, compared in constant time
accepts: items of type chat and project only
refuses: pinning, local folders, and anything else the window alone may set
```

## Reserved screen space

```yaml
file: src-tauri/src/reserve.rs, src-tauri/src/layer.rs
held: while the docked rail is on screen. Never for the edge handle or the floating robot
windows: SHAppBarMessage, ABM_NEW to ABM_REMOVE
x11: _NET_WM_STRUT_PARTIAL, not on an edge with another screen beyond it
wayland: zwlr_layer_shell_v1 through gtk-layer-shell, looked for at run time. Without it the compositor places a plain window
macos: none
released: on collapse, hide, minimise, floating, close, and once more as the app exits. X11 and Wayland drop it with the process
measuring: everything that places Orbiter uses reserve::free_area, which gives our own strip back
```

## Merge rules

The judgements are in `.knowledge/import.reconciliation.md`. The mechanism:

```yaml
merge_chats:
  identity: same id, OR same type and same url
  on_duplicate: skipped, nothing the person set is overwritten
  on_duplicate_newer: write updated, still reported as `skipped`; an entry with no time is not newer
  on_duplicate_renamed: write title, report as `renamed`, unless titleEditedByUser
  on_duplicate_missing_link: write projectId, report as `linked`, touch nothing else
  link_validity: projectId must name a project already stored or arriving in the same batch
  link_never_moved: a link already in place is left alone
  projectId_validation: non-empty, <= 64 chars, ASCII alphanumeric or '-'
  dedupe_scope: per kind, so a chat and a project may share a url
  default_titles: "Project" for a project, the provider name for an untitled chat
```

## Import scanners (browser extension)

```yaml
order: [claude-projects, claude-chats, chatgpt-projects, chatgpt-chats]
why_this_order: a chat can only be filed under a project that is already saved
independence: each list is read on its own; one failing never costs the others
shared_context: one { links: Map } per import, so a project that lists its own conversations can
                file them even when the chat rows carry no reference
paging:
  offset: stops when a page brings nothing new, for endpoints that ignore offset
  cursor: stops on a missing or repeated cursor, MAX_PAGES 30
row_extraction: >
  shape-agnostic — items | data | conversations | projects | results | chat_conversations, then the
  first nested array of objects. A response with no list reports the keys it did hold.
fallback: >
  when a direct fetch finds nothing, the same requests run inside a tab on the provider via
  scripting.executeScript — same-origin with the signed-in session. An existing tab is reused;
  one opened for the purpose is opened inactive and closed again.
trace: >
  every request records method, status and the FIELD NAMES of the first row (never values), exposed
  as "Copy import report". This is the only diagnostic available for an undocumented endpoint, and
  it is what made every fix so far possible.
endpoints: see .knowledge/provider.web.endpoints.md
```

## Toggles

```yaml
toggles:
  apps:  { default: { claude: true, chatgpt: true, grok: true, gemini: true, copilot: true }, effect: "Claude, ChatGPT, Grok, Gemini, and Copilot can each be turned off. One stays on. The old Show Grok flag is not an off switch." }
  grok:  { default: true, effect: "mirrored from apps.grok so an older reader still sees the flag" }
  robot: { default: true,  effect: "3D robot renders; off, Three.js is never fetched" }
  launcher_shows_web_only:
    default: true
    effect: the launcher lists kind == web providers only
    note: the subscription gate and terminal adapters for Claude Code / Codex are built and tested
          but not offered; see .manage/issue.0005.code-tools-in-launcher.md
```

## Open decisions

```yaml
open_decisions:
  - id: workspace-api
    decided: 2026-12-12
    decision: >
      One loopback HTTP API on ports 41489–41493 calls the row-store read and write. The desktop
      uses it, and falls back to the direct connection when it is not there. The browser preview
      reads the same workspace when Orbiter is running and it was given the pairing token. Every
      path but GET /health and GET /proof answers 401 without a bearer token. The window's is made at
      each launch and comes from the workspace_access command. The preview asks GET /proof?nonce= to
      show it is Orbiter, then presents a key derived from the pairing token for that port and
      launch. Other clients present the pairing token. The token is checked again under the lock that
      each write commits under (#323).
    rules_out: >
      Widening the companion service, which stays write-only for a paired extension. Sending
      Access-Control-Allow-Origin to a public page, including Origin null. Choosing the store
      again on each save. Treating a pin, a note, or a folder as unchanged because the title,
      the project, and updated did not move. Giving the window the pairing token. Handing a token
      to a page over HTTP. Sending the pairing token to a port because it answered /health. Trusting an Origin in place of a token.
    affects: [01, 03, 04]
    see: .manage/issue.0007.workspace-api.md, .manage/issue.0323.workspace-api-token.md
  - id: message-text
    decided: 2026-12-22
    decision: >
      Message text has its own routes on the workspace API and its own commands. GET /message-text
      is the state per provider. PUT /message-text { provider, on } changes one provider.
      PUT /message-text/chat { itemId, messages: [{ role, text }] } replaces one saved chat's text
      and is refused with 403 while that provider is off. GET /recall?q=&provider=&limit= returns
      sources, titlesOnly and a note saying what was searched. The commands are
      message_text_status, message_text_set and recall. Nothing sends text yet. The routes need
      the pairing token and answer 401 without it. The window uses only the commands.
    rules_out: >
      Text in GET /workspace, workspace-changed, MCP or the companion service. An error that
      quotes the text it refused. Allowing Authorization in these routes' preflight, which would let
      a page served from localhost present a token. Accepting the window's token here.
    open: A copied MCP connection holds the same token.
    affects: [02, 03, 04]
    see: .manage/issue.0329.message-text-index.md
  - id: read-endpoint
    question: May the extension read the workspace, not only write to it?
    needed_for: searching Orbit from the browser, and priming a chat from a found entry
    note: >
      The service is write-only today. A read route is the first time Orbit's contents flow outward
      to a browser, so it is a deliberate step, behind the same token-and-caller gate.
    see: .manage/issue.0010.extension-search.md
  - id: prime-only
    decided: 2026-10-23
    decision: Orbit fills a composer and never submits. See knowledge principle 5.
  - id: break-freely-until-users
    decided: 2026-10-31
    decision: >
      While nobody runs Orbit but its author, identifiers and stored shapes may be changed
      outright, with no migration path. The extension id, the workspace JSON and the service
      token are all fair game; the whole cost is a local re-pair, and nobody's data is at risk.
    rules_out: >
      Compatibility shims, id aliases and migration code written speculatively for a user who
      does not exist. It also rules out treating the pairing a rename discards as a reason not
      to rename.
    expires: >
      The first time someone else installs Orbit — and a published store listing's id never
      expires at all. So anything being renamed under this licence should be renamed to the
      form it is meant to keep, not merely to the next one. Spend the free rename once.
  - id: mirror-not-archive
    decided: 2026-11-01
    decision: >
      The index shows what is at the provider now, not what was there. A title the provider has
      changed replaces the stored one, and an entry the provider no longer lists — deleted or
      archived — is removed outright. Orbit is not a record of history; it is a current index, and
      an entry whose link 404s is worse than no entry.
    rules_out: >
      Tombstones, a `missingSince` date and the greyed "no longer at Claude" row that
      issue.0009 designed. Also rules out keeping an entry because its title was once typed by
      hand: provider truth wins, and the owner asked for exactly that.
    but_not: >
      Deleting on a *short read*. A list that pages short, or an organization that answers 403 for
      a moment, looks the same as a mass deletion. So a sweep is scoped to one provider and one
      kind, must carry at least one id, and the service refuses it outright when it would take
      more than a third of what it can see — reporting the refusal rather than applying it.
      Chat lists are not swept at all: they are walked by `offset` over a list the provider orders
      by recency, so a chat updated mid-walk shifts pages and is never seen.
    see: .manage/issue.0008.upstream-renames.md
```
