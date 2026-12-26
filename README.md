<div align="center">

<img src="src-tauri/icons/128x128@2x.png" width="112" alt="Orbiter robot icon" />

# Orbiter

Repository: tekt.orbiter (formerly Anant/orbit). The app is still called Orbiter.

**A tiny robot on your desktop that starts, finds and organises your AI chats.**

Claude · ChatGPT · Grok · Gemini · Copilot · Grok Bot · Codex · Claude Code. Bring your own subscription. Optional AI and Voice features can use a local model or your own API key.

[![Latest release](https://img.shields.io/github/v/release/Anant/tekt.orbiter?label=download&color=2ea98f)](https://github.com/Anant/tekt.orbiter/releases/latest)
[![CI](https://github.com/Anant/tekt.orbiter/actions/workflows/ci.yml/badge.svg)](https://github.com/Anant/tekt.orbiter/actions/workflows/ci.yml)
![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D6?logo=windows&logoColor=white)
![macOS](https://img.shields.io/badge/macOS-11%2B-111111?logo=apple&logoColor=white)
![Linux](https://img.shields.io/badge/Linux-AppImage%20%7C%20deb-FCC624?logo=linux&logoColor=black)
![Built with Tauri](https://img.shields.io/badge/built%20with-Tauri%202-24C8DB?logo=tauri&logoColor=white)

<img src="docs/screenshots/demo.gif" width="360" alt="Orbiter: resting, finding and filtering 1081 saved chats, a project and its chats, and the robot turned off" />

**[⬇ Download Orbiter](https://github.com/Anant/tekt.orbiter/releases/latest)**

</div>

---

## Why Orbiter?

Your AI conversations are scattered across browser tabs, apps and terminals. Orbiter sits quietly in a corner of your screen and keeps them one click away.

| | |
| --- | --- |
| 💬 **New chat in one click** | Open Claude, ChatGPT, Grok, Gemini, or Copilot on their official sites, already signed in as you. |
| 🔎 **Find anything you saved** | Save a conversation link once, then search it by title, note, tool or project. Press **Ctrl/Cmd + K** to search. |
| 📁 **Projects that remember** | Keep a folder and its related chats together. Open the folder or launch your coding tool right there. |
| 🛡 **Your subscription, stored locally** | A default install asks for no API key. Claude Code and Codex launch when they are signed in with your plan. Optional AI and Voice can use a local model, a signed-in CLI, or a key you enter, kept in the OS keychain. |
| 🖥 **Everywhere you work** | Native app for Windows, macOS and Linux. Small, one shortcut away, and out of the way. |
| 🔒 **Local and private** | Everything is stored on your computer. No account, no cloud, no tracking. |

## See it

The desktop widget at its real size — 330&nbsp;×&nbsp;529&nbsp;points, a fifth of a 13-inch screen —
holding 1081 saved chats and projects.

<table>
  <tr>
    <td align="center" width="25%"><img src="docs/screenshots/resting.png" alt="Resting: the robot and a small pill" /><br/><b>Resting</b><br/>the robot and its pill</td>
    <td align="center" width="25%"><img src="docs/screenshots/find.png" alt="Find: searching and filtering saved chats" /><br/><b>Find</b><br/>search, filter by tool</td>
    <td align="center" width="25%"><img src="docs/screenshots/project.png" alt="A project and the chats filed under it" /><br/><b>Project</b><br/>the chats filed under it</td>
    <td align="center" width="25%"><img src="docs/screenshots/flat-resting.png" alt="The robot turned off, leaving a flat mark" /><br/><b>Robot off</b><br/>a flat mark, no renderer</td>
  </tr>
</table>

<sub>These are captured from the real build, not mocked up:
<code>docs/screenshots/capture/capture.py</code> runs it in Firefox on a virtual display with Tauri's
bridge stubbed, and drives it through Marionette. The workspace in the pictures is synthetic — it
has the same shape as a real one (1081 entries, the same split between tools) and none of its
content, because what Orbiter stores is the titles of someone's conversations.</sub>

### Setup, import, and Orbiter Link

The same capture script, with `--readme`, takes the screens below from the current build. The
titles are synthetic. Where a row names a provider, Claude, ChatGPT, and Grok are all in the list.

The preferences picture is a taller window than the compact one, so Install Orbiter Link, Pair a
browser, and the MCP connection fit in one frame. Rename approval is not built yet
([#76](https://github.com/Anant/tekt.orbiter/issues/76)). Orbiter Link only counts the queue and
says nothing has been renamed.

<table>
  <tr>
    <td align="center" width="50%"><img src="docs/screenshots/first-run.png" width="420" alt="Preferences with Install Orbiter Link, Pair a browser, and Copy MCP URL" /><br/><b>First run</b><br/>Install Orbiter Link, pair a browser, copy the MCP connection</td>
    <td align="center" width="50%"><img src="docs/screenshots/search.png" width="420" alt="Find results for index from Claude, ChatGPT, and Grok" /><br/><b>Find</b><br/>search across Claude, ChatGPT, and Grok</td>
  </tr>
</table>

<img src="docs/screenshots/import.png" width="880" alt="Orbiter Link reading a Grok import beside Find showing Claude, ChatGPT, and Grok chats" />

**Import.** On the left, Orbiter Link is running **Import existing chats and projects** and is reading Grok. On the right, Find shows the synthetic titles that import saved, from Claude, ChatGPT, and Grok.

<table>
  <tr>
    <td align="center" width="50%"><img src="docs/screenshots/orbiter-link-popup.png" width="320" alt="Orbiter Link popup with search, Save this chat, and Import existing chats and projects" /><br/><b>Orbiter Link</b><br/>Save this chat, search, and import</td>
    <td align="center" width="50%"><img src="docs/screenshots/rename-approval.png" width="320" alt="Orbiter Link popup saying 3 renames are queued and nothing has been renamed yet" /><br/><b>Queued renames</b><br/>the count only — approval is [#76](https://github.com/Anant/tekt.orbiter/issues/76)</td>
  </tr>
</table>

## Start here

Three steps. None of them needs a terminal.

1. **Install the desktop app** from the table below. The first open can warn you, because these builds are not signed yet. Windows: **More info → Run anyway**. Mac: drag Orbiter to Applications, then **System Settings → Privacy & Security → Open Anyway**.
2. **Connect Orbiter Link** in the browser you already use. Settings → **Connect** → **Install Orbiter Link**, load the extension, then **Pair with Orbiter**. The [first-run picture](docs/screenshots/first-run.png) is that screen, and the [popup](docs/screenshots/orbiter-link-popup.png) is the extension.
3. **Import your existing chats.** In Orbiter Link, **Import existing chats and projects** fills Find ([import](docs/screenshots/import.png)).

The first screen asks **Where shall we begin?** When nothing is saved it says **0 saved conversations yet** and offers **Start a new chat** or **Import existing chats with Orbiter Link**, which opens Settings → Connect. When something is already saved, the same screen shows the count and opens Find.

<table>
  <tr>
    <td align="center" width="50%"><img src="docs/screenshots/new-chat-empty.png" width="420" alt="New chat saying 0 saved conversations yet, with Start a new chat and Import existing chats with Orbiter Link" /><br/><b>Nothing saved yet</b><br/>Start a new chat, or import with Orbiter Link</td>
    <td align="center" width="50%"><img src="docs/screenshots/new-chat-saved.png" width="420" alt="New chat showing a saved count that opens Find" /><br/><b>Already saved</b><br/>the count, and a way into Find</td>
  </tr>
</table>

The longer version, including the one-line installer and connecting an assistant, is [INSTALL.md](INSTALL.md).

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

The installable prerelease (DMG, EXE, MSI, Linux tarball, and a one-line installer, plus the local MCP server) is described in [INSTALL.md](INSTALL.md).

<details>
<summary><b>Not sure which Mac you have?</b></summary>

Apple menu → **About This Mac**. "Chip: Apple M…" means Apple chip; "Processor: Intel" means Intel.
</details>

### First launch

The builds aren't code-signed yet, so your computer may warn you the first time:

- **Windows:** "Windows protected your PC" → **More info** → **Run anyway**.
- **Mac:** drag Orbiter into **Applications** and open it. If macOS blocks it, open **System Settings → Privacy & Security** and click **Open Anyway**.
- **Linux AppImage:** right-click → **Properties** → allow running as a program, then double-click.

### Everyday use

- Orbiter starts hidden. **Ctrl + Shift + Space** (**Cmd + Shift + Space** on Mac) shows or hides it from anywhere. It is also in the tray / menu bar.
- **Click** Voice, New chat, Find or Projects to switch view. **Esc** collapses Orbiter to a thin handle at the edge of the screen; click the handle to open it again. The header's **×** hides it completely.
- Orbiter docks to the **right** side of the screen. The button in its header moves it to the **left**, and so does dragging it across. **Ctrl + Alt + Shift + M** (**Cmd + Option + Shift + M** on Mac) brings it to the screen you are using. On Windows and most Linux desktops, other windows make room for it while it is open.
- Drag the handle up or down, or right-click it to change side or hide it. Orbiter Link can show one on chat sites too: turn on **Edge handle on chat sites** in its settings.
- Prefer the floating robot and pill, as in the pictures above? Turn on **Settings → Window & Robot → Floating robot**.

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
- [ ] Per-item storage, so a renamed or deleted conversation can be kept in step
- [ ] Edit saved chats and re-link moved project folders
- [ ] One workspace API, and a workspace you can host and share
- [ ] A read-only phone client, paired by QR
- [ ] Signed installers (no first-launch warnings)

The sequenced version, with dependencies and the reasoning behind each item, is
[`.manage/ROADMAP.md`](.manage/ROADMAP.md).
The milestone grouping, proposed for review, is [ROADMAP.md](ROADMAP.md).

## Good to know

- Find searches the links you saved in Orbiter, not every past conversation in each service.
- The robot's "camera" is decoration. Orbiter never uses your webcam or screen.
- Each provider's own plan limits still apply.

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

1. In Orbiter, open **Preferences → Browser extension → Pair a browser**. Pairing stays open for 60 seconds.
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
- **Preferences → Forget paired browsers** gives Orbiter a new token, so every browser must pair again.
- The window and the service write to the same storage. A window save keeps any entry it has not
  seen rather than overwriting it, so an import running while you work cannot lose entries.

Orbiter's own **Workspace backup** export and **Import saved work** are unchanged, for moving a
workspace between computers.

## License

Orbiter is source-available under the [Business Source License 1.1](LICENSE). It is not an
open-source license. Keep [LICENSE](LICENSE), [NOTICE](NOTICE), and
[THIRD_PARTY_LICENSES](THIRD_PARTY_LICENSES/), and display the attribution in
`NOTICE`, wherever you distribute it. You may run it for yourself and for customers as consulting
or integration work. A commercial hosted service whose main value is Orbiter needs a commercial
license from Anant Corporation. Versions convert to Apache 2.0 on 2030-10-30, or four years after
first public release, whichever comes first. Plain-English summary: [LICENSING.md](LICENSING.md).
