<div align="center">

<img src="src-tauri/icons/128x128@2x.png" width="112" alt="Orbiter robot icon" />

# Orbiter

**Find every AI chat you have had. Start the next one by voice.**

Orbiter is a desktop companion for Windows, macOS and Linux. It keeps one private, searchable history of your
Claude, ChatGPT, Grok, Gemini and Copilot chats, opens any of them in a click, and can talk, point and
do simple tasks on your screen when you ask.

[![Latest release](https://img.shields.io/github/v/release/Anant/tekt.orbiter?label=download&color=2ea98f)](https://github.com/Anant/tekt.orbiter/releases/latest)
[![CI](https://github.com/Anant/tekt.orbiter/actions/workflows/ci.yml/badge.svg)](https://github.com/Anant/tekt.orbiter/actions/workflows/ci.yml)
![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D6?logo=windows&logoColor=white)
![macOS](https://img.shields.io/badge/macOS-11%2B-111111?logo=apple&logoColor=white)
![Linux](https://img.shields.io/badge/Linux-AppImage%20%7C%20deb-FCC624?logo=linux&logoColor=black)
![Built with Tauri](https://img.shields.io/badge/built%20with-Tauri%202-24C8DB?logo=tauri&logoColor=white)

<img src="docs/screenshots/hero.png" width="880" alt="Three Orbiter panels: searching saved AI chats for launch, a spoken request shown live, and Drive Preview waiting for approval before it types in Notepad" />

**[Install in one line](#install-in-one-line)** · **[Download](#download)** · **[How it compares](#orbiter-skydive-freefall-and-chat-history-apps)**

</div>

---

## Install in one line

Each line installs the app **and** downloads Orbiter Link, the browser extension. It checks every download
against the checksum GitHub publishes, and stops if they differ.

**Windows** (PowerShell):

```powershell
irm https://raw.githubusercontent.com/Anant/tekt.orbiter/main/scripts/install.ps1 | iex
```

This puts the app in `C:\Tekt\orbiter-<version>` and the extension in `C:\Tekt\orbiter-link-<version>`.

**macOS or Linux:**

```sh
curl -fsSL https://raw.githubusercontent.com/Anant/tekt.orbiter/main/scripts/install.sh | sh
```

Then [load the extension and pair it](#start-here). A browser does not let a script do that part.

### Get the newest build

Those lines install the [latest release](https://github.com/Anant/tekt.orbiter/releases/latest). Every merge to
`dev` also publishes a [dev build](https://github.com/Anant/tekt.orbiter/releases/tag/dev-latest). **Voice, Guide,
Drive, the docked panel and export arrived after v0.3.0-alpha.6**, so until a newer release is out they are
only in the dev build. The pictures on this page show the dev build.

```powershell
& ([scriptblock]::Create((irm https://raw.githubusercontent.com/Anant/tekt.orbiter/main/scripts/install.ps1))) -Dev
```

```sh
curl -fsSL https://raw.githubusercontent.com/Anant/tekt.orbiter/main/scripts/install.sh | sh -s -- --dev
```

Testing the extension? Add `-LinkOnly` (or `--link-only`) to refresh Orbiter Link alone, in the same folder each
time. Details are in [INSTALL.md](INSTALL.md#update-orbiter-link-in-place).

## What you can do with it

| | |
| --- | --- |
| **Search all your AI chats in one place** | Import your Claude, ChatGPT, Grok, Gemini and Copilot history, then search it by title, note, tool or project. Press **Ctrl/Cmd + K**. |
| **Start or resume a chat in one click** | Chats open on the official sites, signed in as you. Choose which browser each one opens in. |
| **Ask out loud** | Hold a shortcut and say "find the launch checklist in Claude" or "open my GTM chat in Firefox". Your words appear as you speak. |
| **Dictate anywhere** (Windows) | Speak into the field you were typing in. Orbiter never presses Enter, and refuses password fields. |
| **Be shown how** (Guide Preview, Windows) | Ask "where do I turn on dark mode?". Guide looks at one window, once, after you approve, then points at each step. It cannot click or type. |
| **Hand over a small task** (Drive Preview) | Say "open Notepad and type a shopping list". Drive opens the app, shows each step, and stops when you press Esc twice or touch the mouse. |
| **Keep projects together** | Folders, project links and their chats stay in one list, including Claude and ChatGPT projects, Gemini gems and Grok bots. |
| **Give your assistant the index** | A local MCP server lets Claude Desktop, Claude Code, ChatGPT desktop, Cursor and Grok Build search your saved titles and links. |
| **Take it with you** | Export to Markdown, CSV or JSON, and restore from the JSON. |

**Private by default.** The index stays on your computer. There is no Orbiter account, cloud or tracking, and a
default install asks for no API key. Orbiter keeps titles, links, dates and your notes,
[not what was said in the chats](#what-orbiter-keeps-and-what-leaves-your-computer).

## See it

<table>
  <tr>
    <td align="center" width="33%"><img src="docs/screenshots/rail-find.png" alt="Orbiter Find listing seven chats and projects that match launch, from Claude, ChatGPT, Grok and Gemini" /><br/><b>Find</b><br/>one search across every AI chat</td>
    <td align="center" width="33%"><img src="docs/screenshots/rail-voice.png" alt="Orbiter showing the words find the launch checklist in Claude while they are spoken" /><br/><b>Voice</b><br/>your words, live, before anything runs</td>
    <td align="center" width="33%"><img src="docs/screenshots/rail-project.png" alt="A project in Orbiter with its four related chats" /><br/><b>Projects</b><br/>related chats in one place</td>
  </tr>
  <tr>
    <td align="center" width="33%"><img src="docs/screenshots/rail-guide.png" alt="Guide Preview listing three steps to turn on dark mode, with the first one highlighted" /><br/><b>Guide Preview</b><br/>points and explains, never clicks</td>
    <td align="center" width="33%"><img src="docs/screenshots/rail-drive.png" alt="Drive Preview asking to approve typing milk, eggs and bread into Notepad" /><br/><b>Drive Preview</b><br/>shows the step and lets you stop it</td>
    <td align="center" width="33%"><img src="docs/screenshots/link-panel.png" alt="The Orbiter Link side panel in a browser, listing recent chats with a button to save the current tab" /><br/><b>Orbiter Link</b><br/>the same index beside any web page</td>
  </tr>
</table>

<sub>Taken from the real interface with made-up chat titles. For voice, Guide and Drive the script supplies the
words and steps, so no microphone, model or other app was running. Repeat them with
<code>node docs/screenshots/capture/rail.mjs</code>.</sub>

## Start here

Three steps. The one-line installer has already done the first, and downloaded the extension for the second.

1. **Install the desktop app** from the table below. The first open can warn you, because these builds may not be signed. Windows: **More info → Run anyway**. Mac: drag Orbiter to Applications, then **System Settings → Privacy & Security → Open Anyway**.
2. **Connect Orbiter Link** in the browser you already use. In Orbiter, open Settings → **Browser & MCP**. It has the download, the steps to load it, and **Pair a browser**. Then choose **Pair with Orbiter** in Orbiter Link. The [settings picture](docs/screenshots/first-run.png) is that screen.
3. **Import your existing chats.** In Orbiter Link's settings, choose **Import existing chats and projects**. It says what it reads and waits for you to agree, then fills Find.

The first screen asks **Where shall we begin?** When nothing is saved it says **0 saved conversations yet** and offers **Start a new chat** or **Import existing chats with Orbiter Link**. When something is already saved, the same screen shows the count and opens Find.

<table>
  <tr>
    <td align="center" width="50%"><img src="docs/screenshots/new-chat-empty.png" width="360" alt="New chat saying 0 saved conversations yet, with Start a new chat and Import existing chats with Orbiter Link" /><br/><b>Nothing saved yet</b><br/>start a chat, or import with Orbiter Link</td>
    <td align="center" width="50%"><img src="docs/screenshots/new-chat-saved.png" width="360" alt="New chat showing 23 saved conversations and a card for each of five AI tools" /><br/><b>Already saved</b><br/>the count, and a way into Find</td>
  </tr>
</table>

The longer version, including connecting an assistant, is [INSTALL.md](INSTALL.md).

## Download

Grab the file for your computer from the **[latest release](https://github.com/Anant/tekt.orbiter/releases/latest)**:

| Your computer | File to download |
| --- | --- |
| 🪟 Windows 10 or 11 | `Orbiter_…_x64-setup.exe` |
| 🍎 Mac with Apple chip (M1 or newer) | `Orbiter_…_aarch64.dmg` |
| 🍎 Mac with Intel chip | `Orbiter_…_x64.dmg` |
| 🐧 Linux (any distro) | `Orbiter_…_amd64.AppImage` |
| 🐧 Ubuntu / Debian | `Orbiter_…_amd64.deb` |
| 🔗 Browser extension (load it yourself) | `Orbiter-Link-….zip` and `Orbiter-Link-….xpi` — see [Orbiter Link](#orbiter-link-the-browser-extension) |
| Chrome / Edge store packages (not submitted) | `orbiter-link-chrome-v….zip` and `orbiter-link-edge-v….zip` |

The MSI, the Linux tarball and the local MCP server are described in [INSTALL.md](INSTALL.md).

<details>
<summary><b>Not sure which Mac you have?</b></summary>

Apple menu → **About This Mac**. "Chip: Apple M…" means Apple chip; "Processor: Intel" means Intel.
</details>

### First launch

These builds may not be code-signed, so your computer may warn you the first time:

- **Windows:** "Windows protected your PC" → **More info** → **Run anyway**.
- **Mac:** drag Orbiter into **Applications** and open it. If macOS blocks it, open **System Settings → Privacy & Security** and click **Open Anyway**.
- **Linux AppImage:** right-click → **Properties** → allow running as a program, then double-click.

### Everyday use

- Orbiter starts hidden. **Ctrl + Shift + Space** (**Cmd + Shift + Space** on Mac) shows or hides it from anywhere. It is also in the tray / menu bar.
- **Click** Voice, New chat, Find or Projects to switch view. **Esc** collapses Orbiter to a thin handle at the edge of the screen; click the handle to open it again. The header's **×** hides it completely.
- Orbiter docks to the **right** side of the screen. The button in its header moves it to the **left**, and so does dragging it across. **Ctrl + Alt + Shift + M** (**Cmd + Option + Shift + M** on Mac) brings it to the screen you are using. On Windows and most Linux desktops, other windows make room for it while it is open.
- Drag the handle up or down, or right-click it to change side or hide it. Orbiter Link can show one on chat sites too: turn on **Edge handle on chat sites** in its settings.
- Prefer a [floating robot](docs/screenshots/demo.gif) to a docked panel? Turn on **Settings → Window & Robot → Floating robot**.

## Voice, Guide and Drive

Voice is off until you allow the microphone. Speech can be recognised on your computer, or by OpenAI or
OpenRouter with your own key. Settings → **AI & Voice** says which one is in use and who receives what.

| Say or type | What happens |
| --- | --- |
| "find GTM in Claude" | Lists the matches |
| "open GTM" | Opens the one clear match, or lists them when there are several |
| "ask my Apollo project to summarise risks" | Opens the project. With **Type into an open chat** on, it fills the box and stops. You press send. |
| "new chat in Gemini" | Starts one |

**Guide** and **Drive** are previews, so expect rough edges.

| | Guide Preview | Drive Preview |
| --- | --- | --- |
| What it does | Points at the control and explains | Opens apps and does the steps |
| Works on | Windows | Windows, Linux (X11) and macOS. A Mac needs Accessibility and Input Monitoring turned on for Orbiter, and has not been tried on real hardware yet. On Wayland it only opens apps. |
| Asks first | Before it takes its one picture | Before it opens the app, and before anything that may send, delete, pay, install, close or sign in, and before every paste |
| Runs by itself | Nothing | Routine clicks and typing in the app you named, after a 3-second countdown you can cancel |
| Stop it | Stop, or Esc twice | Stop, **Stop voice, Guide and Drive** in the tray, Esc twice, or use the mouse or keyboard |
| Model | A local model that reads pictures, or your own key | A local model, a signed-in CLI, or your own key. "Open Notepad" and "switch to Slack" need none. |

In an AI chat, Drive only types. It never sends.

## Orbiter, Skydive, Freefall and chat-history apps

Several kinds of tool overlap with Orbiter. This is how they differ, as of December 2026.

| | Made for | Where Orbiter differs |
| --- | --- | --- |
| **OpenAI Skydive** | Controlling a Mac by voice or text from the ChatGPT desktop app, on some paid plans | Orbiter is not tied to one AI company, and runs on Windows, macOS and Linux. Its Drive is slower and asks more. It is a preview, not a match for Skydive's speed. |
| **[Freefall](https://github.com/walidboulanouar/freefall)** | An open-source voice and screen agent for any model, Mac first | Orbiter starts from your chat history and adds voice. If you mainly want an agent that works your screen on a Mac, Freefall goes further. |
| **Chat-history search**, such as LLMnesia and Mnemo | Searching the text of your chats from a browser extension | Orbiter is a desktop app that also launches chats, takes voice and groups projects. It searches titles and notes, **not message text**. |
| **AI memory apps**, such as Memocore and HeyBrain | Giving assistants shared facts they read and write | Orbiter does not feed facts to a model. It remembers where each conversation is. |

Orbiter's planner reuses parts of Freefall under its MIT license. Thank you to the Freefall contributors. The files and
the license text are listed in [NOTICE](NOTICE). Orbiter is not affiliated with OpenAI, Freefall or the other products named here.

## What Orbiter keeps, and what leaves your computer

- **Kept on your computer:** titles, links, dates, projects, tags and your own notes, in SQLite in your per-user app data folder.
- **Not read:** the messages in your chats. The import asks each site for its lists, not its conversations.
- **Sent by voice:** nothing, when speech is recognised locally. With OpenAI or OpenRouter, your recording goes to them.
- **Sent by Guide:** one picture of one window and your question, to the model you chose, after you approve.
- **Sent by Drive:** your request, the names of open apps, and the names, positions and text of the controls in the app it is working in, to the model you chose. When an app lists too few controls, a picture of its window goes too. Password fields are left out.
- **API keys:** none by default. One you add is kept in the operating system's keychain.

## Claude Code and Codex

The launcher currently shows web chat only. The native subscription gate and terminal adapters
below are built and tested, but are not offered in the UI while the browser extension and history
import settle; [issue #5](https://github.com/Anant/tekt.orbiter/issues/5) tracks bringing them back.
Projects saved with a coding tool keep their **Open coding tool** button.

## How Orbiter protects your subscriptions

Orbiter opens the **official** websites and the **official** local tools. It does not call a model API with a key of its own, and it does not store passwords or cookies. A default install never asks for an API key. Optional AI and Voice features can use a local Ollama model, a signed-in CLI, or your own key, which Orbiter stores in the operating system keychain and never in the workspace. The extension reads conversation and project *lists* when you ask it to import them, and never message content.

Before launching **Claude Code** or **Codex** in a project folder, Orbiter asks the tool how it is signed in (`claude auth status`, `codex login status`):

| Tool reports | Orbiter does |
| --- | --- |
| Signed in with your Claude / ChatGPT plan | Opens a terminal in the project folder and starts the tool |
| Signed in with an API key | Doesn't launch. Explains how to switch, and offers the web version |
| Signed out, or not installed | Doesn't launch. Shows how to sign in or install |
| Anything unclear | Doesn't launch. Offers the web version |

API-key environment variables (`ANTHROPIC_API_KEY`, `OPENAI_API_KEY`, …) are removed from anything Orbiter starts.

## Orbiter Link, the browser extension

Orbiter runs a small service on `127.0.0.1` while it is open, and Orbiter Link saves straight into it.
Every release has it as `Orbiter-Link-<version>.zip` (and `.xpi` for Firefox). It is not in the browser stores yet. The same release also carries `orbiter-link-chrome-v<version>.zip` and `orbiter-link-edge-v<version>.zip`, which drop the Firefox-only manifest keys for a later store upload. Load the `Orbiter-Link` zip yourself. Listing copy is in [docs/store/orbiter-link.md](docs/store/orbiter-link.md).

Unzip it into a folder you will keep — every browser here loads the **unzipped folder**, not the
zip, and deleting the folder uninstalls the extension.

| Browser | Paste in the address bar | Then |
| --- | --- | --- |
| Chrome | `chrome://extensions` | **Developer mode** → **Load unpacked** → that folder |
| Edge | `edge://extensions` | **Developer mode** → **Load unpacked** → that folder |
| Brave | `brave://extensions` | **Developer mode** → **Load unpacked** → that folder |
| Vivaldi | `vivaldi://extensions` | **Developer mode** → **Load unpacked** → that folder |
| Opera | `opera://extensions` | **Developer mode** → **Load unpacked** → that folder |
| Firefox | `about:debugging#/runtime/this-firefox` | **Load Temporary Add-on** → the folder's `manifest.json` |

Those addresses have to be **pasted into the address bar**: no web page is allowed to link to a
`chrome://` or `about:` address, so there is nothing to click.

On Firefox the extension is **dropped every time the browser restarts**, until Mozilla signs it —
that is Firefox's rule for unsigned extensions, not a bug. Load it again from the same place.

From a checkout, load the `browser-extension` folder the same way; on Firefox choose
`browser-extension/manifest.json` inside it.

Then pair the browser once:

1. In Orbiter, open **Settings → Browser & MCP → Pair a browser**. Pairing stays open for 60 seconds.
2. In the browser, open Orbiter Link. The first time, click **Allow Orbiter access** so it may reach `127.0.0.1`, then click **Pair with Orbiter**.

After that, **Save this chat** sends the title and link to Orbiter and it appears in **Find** straight away.
If Orbiter is closed, the chat waits in the extension and is sent the next time you open the popup with
Orbiter running.

### Importing the chats and projects you already have

**Import existing chats and projects** reads your Claude, ChatGPT, Grok, Gemini, and Copilot conversation lists,
Claude and ChatGPT projects, and Gemini gems, and sends every title and link to Orbiter in one pass.
A Gemini gem list can come back with a continuation cursor. No public client says how to ask for
the next page, so later gems are not indexed and the same first page is what the next import reads.
The browser asks for access to those sites the first time, and the import runs in the background,
so you can close the popup while it works. Anything Orbiter already has is skipped, so running it
again is safe and costs nothing.

**Import new chats automatically**, in the same settings, is off until you turn it on. While a chat site is
open in a tab it reads the newest page of that site's lists about every 15 minutes, and stops at the first
page with nothing new. It never removes an entry; a full import does that.

It stores titles, ids and dates. A Gemini gem list also carries a description and an instruction; those are not stored. Message bodies are not requested. It uses the
endpoints each site's own sidebar uses, through the session already in your browser, so nothing asks
for a password and no API key is involved.

Each service's **projects are read before its chats**, and a chat that belongs to a project is filed
under it, so opening a project in Orbiter shows the conversations that live there. A chat Orbiter already
had gains that link the next time you import — nothing else about it is touched, so a title you
edited or an entry you pinned stays as you left it.

The seven lists — Claude projects, Claude chats, ChatGPT projects, ChatGPT chats, Grok projects,
Grok bots, and Grok chats — are requested separately, and a failure in one is reported while the
others still run. Filing a Grok chat under its workspace uses the workspace ids from the project
scan. If that scan fails, a chat that appears only inside a workspace is left until the next import
and is not deleted. Grok workspaces are saved as projects at `https://grok.com/project/…`.
Grok bots are a separate roster and open at `https://grok.com/bot/…`. A chat is filed under a bot
when the conversation names that bot.
Three details are worth knowing, because all three have bitten a real import:

- A Claude account usually has **more than one organization** — a Console one beside the claude.ai
  one — and only some will serve a chat list; the rest answer 403. Orbiter tries every organization and
  keeps whatever answers, so a personal and a team workspace both come in.
- ChatGPT's project list is **cursor-paged**, not offset-paged. Reading only its first page is why
  an earlier import found five projects and stopped; every page is followed now.
- These endpoints are internal and can change without notice. When a list cannot be read, the import
  says which one and why, and offers **Copy import report** — a short log of each request, its
  status, and the field *names* (never values) of the first row it held. Pasting that into an issue
  is enough to fix a mapping.

Web chat only: Claude Code and Codex are launched from Orbiter itself rather than saved from a
browser. [Issue #5](https://github.com/Anant/tekt.orbiter/issues/5) tracks supporting them.

### What the service will and will not do

- It listens on loopback only, on the first free port in `41479–41483`.
- Every save needs the pairing token **and** a browser-extension origin, so a web page that finds the
  port cannot read or write anything.
- Only conversation titles and links are sent — never message content.
- Saving one chat uses the active tab alone. Importing your history needs access to `claude.ai`,
  `chatgpt.com`, `grok.com`, and, when Gemini is on, `gemini.google.com`. The browser asks for
  those sites when you start an import, not at install.
- An import reads from the extension first. If a list comes back empty it runs the same requests
  inside a tab on the provider, where they are same-origin with your signed-in session; a tab opened
  for that is opened in the background and closed again.
- It accepts conversations and projects only. A browser cannot pin entries or set local folders, and
  it can file a chat only under a project that is really there — a link naming anything else is
  dropped and the chat is saved loose.
- **Settings → Browser & MCP → Forget pairing** gives Orbiter a new token, so every browser must pair again.
- The window and the service write to the same storage. A window save keeps any entry it has not
  seen rather than overwriting it, so an import running while you work cannot lose entries.

To move a workspace between computers, use **Export JSON** and **Restore** in Settings → **Providers & Sync**.

## Good to know

- Find searches what you saved or imported. A chat you have never imported is not there.
- Orbiter never uses your webcam. It looks at your screen only when you use Guide or Drive.
- Each provider's own plan limits still apply.
- The repository is `tekt.orbiter`, formerly `Anant/orbit`. The program file is still called `orbit`.

## Project context

Orbiter keeps its own context in the repository, in the [Arkitype](https://github.com/Anant/arkitype)
layout, so the thinking travels with the source even though GitHub is where work is taken in:

| Folder | What is in it |
| --- | --- |
| `.knowledge/` | What is true regardless of what is built — principles, and hard-won reference material about the providers' own endpoints |
| `.arkitype/` | How Orbiter is constituted, in layers: `00` identity, `01` infrastructure, `02` database, `03` software, `04` interface |
| `.manage/` | What is to be done, one file per GitHub issue, plus `ROADMAP.md` |
| `.archive/` | What was done |

`./manage status` shows what is open. `CLAUDE.md` is the short version for an agent opening the
checkout.

## Build from source

You need [Node.js 22+](https://nodejs.org), [pnpm](https://pnpm.io), [Rust](https://rustup.rs) and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your OS.

```sh
pnpm install
pnpm tauri dev      # run the desktop app
pnpm tauri build    # make an installer for this computer
pnpm dev            # browser-only preview at http://127.0.0.1:1420
pnpm build && pnpm test && cargo test --manifest-path src-tauri/Cargo.toml
```

End-to-end runs against a real Chrome and, on Windows, a real desktop are separate from that
suite. See [docs/e2e.md](docs/e2e.md): `pnpm test:e2e:chrome`, `pnpm test:e2e:os`, and
`ORBITER_E2E_OS=1` for the interactive Windows path.

The browser preview keeps its own copy of the workspace. To read and save the one in a running
Orbiter, open `http://127.0.0.1:1420/#token=<pairing token>` in a new tab. The token is in the JSON that
**Settings → Browser & MCP → Copy connection JSON** copies.

Or open the repository in the devcontainer and skip installing any of it — **Reopen in Container**
in VS Code, or a GitHub Codespace. It matches what CI builds on and brings its own desktop, since
Orbiter is a window rather than a web page: the app opens at <http://localhost:6080>. See
[`.devcontainer/README.md`](.devcontainer/README.md).

Built with React, TypeScript, Three.js, Tauri 2 (Rust) and SQLite. Saved work lives in your per-user app data folder (`md.tekt.orbit`).

## Releasing

```sh
git tag v0.2.0
git push origin v0.2.0
```

The **Release** workflow builds Windows, macOS (Apple Silicon and Intel) and Linux installers and publishes them on the GitHub Release for that tag. The version number comes from the tag. Every pull request also builds unsigned installers as CI artifacts.

macOS signing and notarization switch on automatically once the repo has the `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`, `APPLE_ID`, `APPLE_PASSWORD` and `APPLE_TEAM_ID` secrets. Windows Artifact Signing switches on the same way once the six names in [`docs/windows-artifact-signing.md`](docs/windows-artifact-signing.md) exist; until then the Windows installer stays unsigned. The Tauri updater signature is a separate check and is not replaced by Authenticode.

## Roadmap

- [x] Desktop companion with the New chat / Find / Projects tabs, and an optional floating robot
- [x] Native app for Windows, macOS and Linux, with installers on every tag
- [x] Subscription check before launching Claude Code / Codex
- [x] Save straight from Chrome, Edge and Firefox into the running app
- [x] Import your existing Claude, ChatGPT, Grok, Gemini, and Copilot web chats, Claude and ChatGPT projects, and Gemini gems, in one click
- [x] Voice search, dictation, and Guide and Drive previews
- [x] Export to Markdown, CSV and JSON, and restore
- [ ] Per-item storage, so a renamed or deleted conversation can be kept in step
- [ ] Edit saved chats and re-link moved project folders
- [ ] One workspace API, and a workspace you can host and share
- [ ] A read-only phone client, paired by QR
- [ ] Signed installers (no first-launch warnings)

The sequenced version, with dependencies and the reasoning behind each item, is
[`.manage/ROADMAP.md`](.manage/ROADMAP.md).
The milestone grouping, proposed for review, is [ROADMAP.md](ROADMAP.md).

## License

Orbiter is source-available under the [Business Source License 1.1](LICENSE). It is not an
open-source license. Keep [LICENSE](LICENSE), [NOTICE](NOTICE), and
[THIRD_PARTY_LICENSES](THIRD_PARTY_LICENSES/), and display the attribution in
`NOTICE`, wherever you distribute it. You may run it for yourself and for customers as consulting
or integration work. A commercial hosted service whose main value is Orbiter needs a commercial
license from Anant Corporation. Versions convert to Apache 2.0 on 2030-10-30, or four years after
first public release, whichever comes first. Plain-English summary: [LICENSING.md](LICENSING.md).
