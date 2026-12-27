# 00 — Arkitype: identity and profile

The only file here that is specific to Orbit. Layers `01`–`04` consume these values by reference.

```yaml
SITE PROFILE:
  name: Orbit
  product_name: Orbit
  identifier: md.tekt.orbit
  version: 0.1.0
  publisher: Tekt
  repository: https://github.com/Anant/tekt.orbiter
  tagline: A tiny robot on your desktop that starts, finds and organises your AI chats.
  purpose: >
    A floating desktop companion that launches AI chat sites signed in as the user already is, and
    keeps a local, searchable index of the conversations and projects they care about.
  audience: people with paid Claude/ChatGPT subscriptions whose conversations are scattered
  category: Productivity

  brand:
    accent: "#9be6d5"        # --cyan
    background: "#10171c"
    muted: "#8d9da6"
    hairline: "#ffffff13"
    display_font: Manrope
    body_font: DM Sans
    mark: "◉"           # the flat robot glyph
    icon: src-tauri/icons/128x128@2x.png

  providers:
    - { id: claude,      name: Claude,      mark: C,  color: "#dfaa88", url: "https://claude.ai/new",        kind: web }
    - { id: chatgpt,     name: ChatGPT,     mark: G,  color: "#8fceb7", url: "https://chatgpt.com/",         kind: web }
    - { id: grok,        name: Grok,        mark: X,  color: "#ccd4dc", url: "https://grok.com/",            kind: web }
    - { id: gemini,      name: Gemini,      mark: Ge, color: "#9bb7f0", url: "https://gemini.google.com/app", kind: web }
    - { id: copilot,     name: Copilot,     mark: Co, color: "#e7b3d1", url: "https://copilot.com/", kind: web }
    - { id: codex,       name: Codex,       mark: ">", color: "#a7bded", url: "https://chatgpt.com/codex",   kind: code }
    - { id: claude-code, name: Claude Code, mark: "/>", color: "#e2b791", url: "https://claude.ai/code",     kind: code }
  provider_hosts:
    claude: [claude.ai]
    chatgpt: [chatgpt.com, chat.openai.com]
    grok: [grok.com]
    gemini: [gemini.google.com]
    copilot: [copilot.microsoft.com, copilot.com, m365.cloud.microsoft]
    codex: [chatgpt.com]
    claude-code: [claude.ai]

  importable_providers: [claude, chatgpt, grok, gemini, copilot]
  launcher_shows: web                          # kind == web only; see open_decisions in 04

  feature_toggles:
    grok:    { default: true, effect: "mirrored from apps.grok. The old Show Grok switch is not read as an off switch" }
    apps:    { default: { claude: true, chatgpt: true, grok: true, gemini: true, copilot: true }, effect: "each launcher app can be turned off; one stays on" }
    defaultApp: { default: "", effect: "optional; that app is offered first. Cleared when the app is off" }
    robot:   { default: true,  effect: "3D robot, only while floatingRobot is on; off loads a flat mark and never fetches Three.js" }
    floatingRobot: { default: false, effect: "opt-in legacy robot and pill. Off, the window is the docked rail" }
    dockSide: { default: right, effect: "left or right screen edge the rail stands against" }
    edgeSliver: { default: true, effect: "the handle left at the screen edge when the rail collapses. Orbiter Link has its own key of the same name, off by default" }
    compact: { default: false, effect: "derived from window width, not user-set" }

  service:
    bind: 127.0.0.1
    ports: [41479, 41480, 41481, 41482, 41483]   # first free wins
    pairing_window_seconds: 60
    max_body_bytes: 262144
    workspace_limit_bytes: 2000000

  window:
    rail: { width: 400, height: the work area }   # the default window; the rest is the floating robot's
    sliver: { rest: 4 x 48, windows_rest: 8 x 48, hover: 24 x 48 }   # points; the same in the browser, always 4 at rest there
    design: { width: 510, height: 820, collapsed: 270 }
    footprint: 0.12           # share of the monitor work area the open widget may occupy
    minimum: { width: 330, height: 430 }
    compact_below_width: 480
    short_below_height: 900   # work area height that also gets the tiny robot
    robot_stage: { normal: 185, compact: 126, tiny: 100, flat: 84 }
    collapsed: { normal: [354, 270], compact: [318, 205], tiny: [318, 180] }
    shortcut: "Ctrl/Cmd + Shift + Space"
    move_shortcut: "Ctrl/Cmd + Alt/Option + Shift + M"
    push_to_talk: "Ctrl + Alt + Space"
    move_places: [cursor, center, top-left, top-right, bottom-left, bottom-right]
    move_default: cursor
    search_shortcut: "Ctrl/Cmd + K"

  storage_location:
    linux: ~/.local/share/md.tekt.orbit/orbit.sqlite
    macos: ~/Library/Application Support/md.tekt.orbit/orbit.sqlite
    windows: "%APPDATA%\\md.tekt.orbit\\orbit.sqlite"

  constellation:
    role: standalone
    planned: >
      A chosen remote server, with other people's workspaces joinable. Nothing about the current
      build assumes it. See .manage/issue.0014.shared-workspaces.md
      An optional Orbiter account and index sync to user-owned storage are later choices;
      local-only stays complete. See .knowledge/accounts.sync.md (#229)
```

## Open decisions

```yaml
open_decisions:
  - id: product-surface
    question: Is the desktop widget the product, or one client of a service?
    leaning: >
      One client. The local workspace API now exists on loopback, and the desktop uses it.
      A chosen remote server is still a different program, not a flag on this listener.
    affects: [01, 02, 03]
  - id: naming-of-a-shared-space
    question: What is a joined workspace called to the user — an orbit, a space, a workspace?
    note: "\"join my orbit\" is the phrase the product owner reaches for; the code says workspace."
```
