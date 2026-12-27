# Install Orbiter

This is the prerelease a person can hand to someone else as one download. The app is still
**Orbiter** (bundle id `md.tekt.orbit`). **Orbiter** is the name of the local MCP server any
supported assistant connects to. Claude Desktop is one of them. It is also the `orbiter` command
on your PATH. That command is the same program.

A default install never asks for an API key, never reads chat messages, and never drives a browser.
It opens its own window, and it tells you how to load Orbiter Link. Optional AI and Voice features
can use a local model or your own key, stored in the OS keychain. Renames it queues are applied later
by Orbiter Link in the browser you already use. See [the rename queue](docs/rename-queue.md).

## Start here

Three steps. None of them needs a terminal. The pictures are the current dev build.

1. **Install the desktop app.** Download the file for your computer in the table below and open it.
   These builds may not be signed, so the first open can warn you. Windows: **More info → Run anyway**.
   Mac: drag Orbiter to Applications, then **System Settings → Privacy & Security → Open Anyway**.
2. **Connect Orbiter Link.** In Orbiter, open Settings → **Browser & MCP**. Download the extension there and
   load it in the browser you already use. Choose **Pair a browser**, then **Pair with Orbiter** in Orbiter
   Link. That screen is [first-run.png](docs/screenshots/first-run.png). The extension's side panel is
   [link-panel.png](docs/screenshots/link-panel.png).
3. **Import your existing chats.** In Orbiter Link's settings, choose **Import existing chats and projects**.
   It says what it reads and waits for **Agree and import**. Find then lists them.

The first screen is **Where shall we begin?** When nothing is saved it says **0 saved conversations yet**
and offers **Start a new chat** or **Import existing chats with Orbiter Link** (that opens Settings). When something is already saved, the same screen shows the count and opens Find.

![New chat with nothing saved yet](docs/screenshots/new-chat-empty.png)

![New chat when conversations are already saved](docs/screenshots/new-chat-saved.png)

In Settings → **Browser & MCP**, Check and repair copies the previous
Claude Desktop config, then adds Orbiter. Other local clients use **Copy connection JSON**.

## Download

From the [latest release](https://github.com/Anant/tekt.orbiter/releases/latest). The in-app
updater uses a separate feed, so a prerelease can still see the next one. See [Updates](#updates).

| Your computer | File |
| --- | --- |
| Mac, Apple chip | `Orbiter_*_aarch64.dmg` |
| Mac, Intel | `Orbiter_*_x64.dmg` |
| Windows | `Orbiter_*_x64-setup.exe` or `Orbiter_*_x64_en-US.msi` |
| Linux | `Orbiter_*_amd64.tar.gz` (also `.AppImage` and `.deb` on the same release) |
| Orbiter Link | `Orbiter-Link-*.zip` and `Orbiter-Link-*.xpi` |

Not sure which Mac? Apple menu → About This Mac. "Chip: Apple" is the aarch64 disk image.
"Processor: Intel" is the x64 one.

### One line

Each line downloads the app and Orbiter Link, checks both against the SHA-256 GitHub publishes, installs and
opens the app, and adds Orbiter to Claude Desktop's config. The previous config is copied beside it first.

Windows PowerShell:

```powershell
irm https://raw.githubusercontent.com/Anant/tekt.orbiter/main/scripts/install.ps1 | iex
```

macOS or Linux:

```sh
curl -fsSL https://raw.githubusercontent.com/Anant/tekt.orbiter/main/scripts/install.sh | sh
```

| | App | Orbiter Link |
| --- | --- | --- |
| Windows | `C:\Tekt\orbiter-<version>` | `C:\Tekt\orbiter-link-<version>` |
| macOS | `/Applications/Orbiter.app` | `~/Tekt/orbiter-link-<version>` |
| Linux | `~/.local/bin` | `~/Tekt/orbiter-link-<version>` |

Those take the latest release. For the newest dev build, add the switch:

```powershell
& ([scriptblock]::Create((irm https://raw.githubusercontent.com/Anant/tekt.orbiter/main/scripts/install.ps1))) -Dev
```

```sh
curl -fsSL https://raw.githubusercontent.com/Anant/tekt.orbiter/main/scripts/install.sh | sh -s -- --dev
```

The script does not install a browser and cannot load the extension. It prints the folder to choose
under **Load unpacked**. Set `ORBIT_DIR` to use a parent folder other than `C:\Tekt` or `~/Tekt`.

An update made inside the app replaces the files where they are, so after one the folder name shows the
version you first installed. If an Orbiter from before the rename is on the computer, Windows setup updates
that copy where it is.

Every release also carries a copy of each script that installs that release and no other:
`https://github.com/Anant/tekt.orbiter/releases/latest/download/install.ps1` and
`https://github.com/Anant/tekt.orbiter/releases/latest/download/install.sh`. The copies on v0.3.0-alpha.6
and earlier are the old scripts, which install the app only.

### Update Orbiter Link in place

For testing. This fetches only the extension from the newest dev build and replaces the files in one folder
that keeps its name, `C:\Tekt\orbiter-link-dev` or `~/Tekt/orbiter-link-dev`:

```powershell
& ([scriptblock]::Create((irm https://raw.githubusercontent.com/Anant/tekt.orbiter/main/scripts/install.ps1))) -Dev -LinkOnly
```

```sh
curl -fsSL https://raw.githubusercontent.com/Anant/tekt.orbiter/main/scripts/install.sh | sh -s -- --dev --link-only
```

Load that folder once and pair it. After each later run, press the reload arrow on Orbiter Link's card in
`chrome://extensions` or `edge://extensions`. The pairing is kept. Chrome and Edge tell unpacked extensions
apart by folder, which is why a new versioned folder has to be paired again and this one does not.
The script prints a build code, because the version number can stay the same between dev builds.

Linux tarball needs WebKitGTK 4.1 (`libwebkit2gtk-4.1`). The `.deb` and AppImage on the same
release are the other ways to get that library bundled or declared. This prerelease's Linux
tarball is x86_64 only; the script says so and stops if you are on another architecture.

Add `~/.local/bin` to `PATH` if `orbiter` is not found in a new terminal.

## First launch (unsigned)

These builds may not be signed or notarized.

- **macOS Gatekeeper.** Open the disk image and drag Orbiter to Applications. If macOS says it
  cannot be opened, go to **System Settings → Privacy & Security** and choose **Open Anyway**
  next to Orbiter. From a terminal, the same bypass is:

  ```sh
  xattr -dr com.apple.quarantine /Applications/Orbiter.app
  ```

  Right-click Orbiter in Applications and choose **Open** once if the button is not there yet.
  `install.sh` clears the quarantine flag on the copy it makes. You still confirm the first open.

- **Windows SmartScreen.** "Windows protected your PC" → **More info** → **Run anyway**.
  That applies to the `.exe`. The `.msi` is the same build for people who install with
  `msiexec`.

- **Linux.** `chmod +x` the AppImage, or use the tarball the script already marks executable.
  The tray icon needs a StatusNotifier/AppIndicator host: on XFCE add the **Status Tray Plugin**
  to your panel, and on GNOME enable the **AppIndicator** extension. Without one, Orbiter keeps
  a taskbar entry instead.

## Orbiter Link

Orbiter does not load the extension for you. Settings → **Browser & MCP** → **Open steps** opens a page on
`http://127.0.0.1:<port>/` (the port is one of 41479–41483) that names the browser you are in
and the address to paste. Those `chrome://` and `about:` addresses cannot be links.

1. Download `Orbiter-Link-<version>.zip` and unzip it into a folder you keep. Deleting the folder
   uninstalls it. A git checkout can load `browser-extension/` instead.
2. **Chrome, Edge, Brave, Vivaldi, Opera:** turn on Developer mode, choose **Load unpacked**, and
   select that folder. Use `Orbiter-Link-<version>.zip` for this. The browser still wants the folder.
3. **Firefox 140 or later:** `about:debugging#/runtime/this-firefox` → **Load Temporary Add-on** →
   `Orbiter-Link-<version>.xpi`, or the folder's `manifest.json`. Firefox drops a temporary add-on
   when it quits. The xpi is unsigned, so it is not a permanent install. That zip and xpi keep the
   Firefox id `orbit@anant.us`.

`orbiter-link-chrome-v<version>.zip` and `orbiter-link-edge-v<version>.zip` are the store packages.
They are the same bytes, with the Firefox-only manifest keys removed, and each includes `LICENSE`
and `NOTICE`. Build them with `pnpm package:extension`. They are prepared for a later store upload
and are not submitted from this repository. Load `Orbiter-Link-<version>.zip` yourself until a
listing exists. The listing copy and the permission notes are in
[docs/store/orbiter-link.md](docs/store/orbiter-link.md).

Then pair it. In Orbiter: Settings → **Browser & MCP** → **Pair a browser**. In Orbiter Link: **Allow Orbiter access**, then
   **Pair with Orbiter**.

**Import existing chats** reads Claude, ChatGPT, Grok, Gemini, and Copilot titles and links from the
browser you are signed into. The first import asks for `claude.ai`, `chatgpt.com`, `grok.com`,
`gemini.google.com`, `copilot.com`, `m365.cloud.microsoft`, and `copilot.microsoft.com`. A Grok chat is `https://grok.com/c/…`, a Grok
workspace is `https://grok.com/project/…`, and a Grok bot is `https://grok.com/bot/…`. A Gemini
chat is `https://gemini.google.com/app/…` and a Gem is `https://gemini.google.com/gem/…`. A
Copilot chat is `https://copilot.com/chat/conversation/…`, or the same path on
`m365.cloud.microsoft` for a work account. x.com/i/grok is not scanned. Message
content is never read. Before the first import, Orbiter Link shows what it reads and waits for
**Agree and import**. The [privacy policy](docs/store/privacy-policy.md) says the same. A browser
that was already paired keeps that pairing when Orbiter Link is updated, and once you have agreed
the new build reads Grok again without asking you to pair a second time.

The install page has no pairing token and no workspace in it.

## Updates

Orbiter checks `https://github.com/Anant/tekt.orbiter/releases/download/updater/latest.json` when it
opens, and again every 6 hours while it stays open. That file is replaced on every tagged release.
Downloads use the [latest release](https://github.com/Anant/tekt.orbiter/releases/latest). The
updater feed stays on the `updater` release, which is never marked Latest.

Settings → **Updates** → **Release channel** chooses Stable or Dev. Dev reads
`https://github.com/Anant/tekt.orbiter/releases/download/updater-dev/latest.json`, which is replaced
on every merge to `dev`. Those installers are on the rolling
[dev-latest](https://github.com/Anant/tekt.orbiter/releases/tag/dev-latest) prerelease. That
prerelease is never Latest, and it never writes `updater/latest.json`.

When a newer version is signed with the key in the app, Orbiter asks you to **Install and restart**
or **Not now**. It does not install by itself. Install and restart downloads and installs in place
through the Tauri updater, then relaunches. It does not open a browser download. A signature or
manifest that does not verify is shown. A missed network check stays quiet.

Orbiter Link is still the zip or xpi you load yourself. When the manifest names a newer extension
than the one this app was built with, Orbiter says so and points at Settings → **Browser & MCP**.
The app does not replace the extension's files. [One line](#update-orbiter-link-in-place) does.

The v0.3.0-alpha.2 install reports its version as 0.3.0. Semver treats that as newer than
0.3.0-alpha.3, so that install will not offer this one. Install alpha.3 once. After that, a later
prerelease is offered. The NSIS installer (`.exe`) is what the updater installs on Windows, and
that install runs quietly. MSI does not support Tauri's in-place updater. The MSI, deb, and
tarball stay manual downloads. The rolling `dev` prerelease publishes NSIS, not MSI.

## Claude Desktop

Either:

- Settings → **Browser & MCP** → **Check and repair**, or
- `orbiter mcp install`

Both write an `Orbiter` entry into Claude Desktop's config and, if the file already existed,
copy it to `claude_desktop_config.json.bak-<time>` beside it. Other MCP servers in that file are
left in place. The pairing token is not written into the config. `orbiter mcp` reads it from
Orbiter's own database, which is why Orbiter has to have been opened once.

| System | Config |
| --- | --- |
| macOS | `~/Library/Application Support/Claude/claude_desktop_config.json` |
| Windows | `%APPDATA%\Claude\claude_desktop_config.json` |
| Linux | `~/.config/Claude/claude_desktop_config.json` |

The entry runs the Orbiter program with one argument, `mcp`, which speaks MCP on stdin. Restart
Claude Desktop after connecting. Do not paste the URL connection into this file: Claude Desktop
rejects a `url` entry, and a bad entry can drop the other servers.

`orbiter mcp install --config <file>` writes a different file. That is how the installer is tested
without touching a real Claude Desktop config. The pairing token is not written there.

Claude Desktop is one client. Other local MCP clients use the same loopback server at
`http://127.0.0.1:<port>/mcp`. `<port>` is the first free port of 41479–41483. The copied URL
has no pairing token. Pasting it into a URL field does not connect by itself: `POST /mcp`
without `Authorization: Bearer <pairing token>` is refused. **Copy connection JSON** from
Settings → **Browser & MCP** is the copy that includes that header. Snippets for Claude Code, ChatGPT,
Grok, Grok Bot, and Cursor are under [Local MCP by URL](#local-mcp-by-url). Grok Bot's
connectors run on another computer, so this URL does not reach them.

## Local MCP by URL

Settings → **Browser & MCP** → **Copy URL** copies `http://127.0.0.1:<port>/mcp`. `<port>` is the
first free port of **41479, 41480, 41481, 41482, 41483**. The URL has no pairing token. Pasting
it into a client's URL field does not connect by itself: the client must also send
`Authorization: Bearer <pairing token>`. `POST /mcp` without that header is **401**.

The transport is **Streamable HTTP**, loopback only. The process binds `127.0.0.1` and will not
answer on the LAN or the internet. Send one JSON-RPC object per `POST /mcp` with
`Accept: application/json, text/event-stream` and `Authorization: Bearer <pairing token>`. A
request that carries an `id` is answered with one JSON object. A notification, such as
`notifications/initialized`, is accepted with **202** and an empty body. There is no event
stream. `GET /mcp` is **405**. A web page is refused even with the token. A token in the query
string is ignored.

**Copy connection JSON** is the explicit copy that includes the pairing token, inside
`headers.Authorization`. Paste it into a client on this computer. Do not paste it into a chat,
and do not put it in a file you sync or commit. A home-directory config is the place these
clients read. A project file (`.cursor/mcp.json`, `.codex/config.toml`) is the one that gets
shared. The snippets below use `<pairing token>` as a placeholder; the button fills in the real
token. The copy action does not write that token into a client config or a project file.
Orbiter keeps it in its own database, which is what `orbiter mcp` reads.

The URL is the port Orbiter is listening on now. If a later launch uses another port in that
list, copy the URL and the connection again. A client that keeps posting to the old port sends
the pairing token to whatever process is listening there. Forget pairing replaces the token, so
a connection copied earlier stops working until it is copied again.

### Claude

Claude Desktop uses the stdio entry from **Check and repair**, described above. It does not
take the URL.

Claude Code speaks Streamable HTTP. Add `"type": "http"` to the copied connection:

```json
{
  "mcpServers": {
    "Orbiter": {
      "type": "http",
      "url": "http://127.0.0.1:<port>/mcp",
      "headers": { "Authorization": "Bearer <pairing token>" }
    }
  }
}
```

### ChatGPT

The ChatGPT desktop app, Codex CLI, and the IDE extension share `~/.codex/config.toml`.
Settings → **MCP servers** → **Add server** → **Streamable HTTP**, and paste the MCP URL.
The call still needs the bearer token, or it is refused:

```toml
[mcp_servers.Orbiter]
url = "http://127.0.0.1:<port>/mcp"
bearer_token_env_var = "ORBITER_MCP_TOKEN"
```

Set `ORBITER_MCP_TOKEN` to the token (the part after `Bearer ` in the copied connection) in the
environment the app actually sees, then restart it. A header written into that same user-level
file is the other form. Keep it out of a project `.codex/config.toml`:

```toml
[mcp_servers.Orbiter]
url = "http://127.0.0.1:<port>/mcp"
http_headers = { Authorization = "Bearer <pairing token>" }
```

ChatGPT on the web does not read this file and cannot open a loopback port.

### Grok

Grok Build reads `~/.cursor/mcp.json` (every project) or `.cursor/mcp.json` (one project).
Paste the copied connection JSON into the home file. The same JSON is what **Copy connection
JSON** puts on the clipboard:

```json
{
  "mcpServers": {
    "Orbiter": {
      "url": "http://127.0.0.1:<port>/mcp",
      "headers": { "Authorization": "Bearer <pairing token>" }
    }
  }
}
```

The `grok` terminal takes the same URL:

```sh
grok mcp add --transport http Orbiter "http://127.0.0.1:<port>/mcp" --header "Authorization: Bearer <pairing token>"
```

That puts the token in shell history. The home-directory `mcp.json` does not. Restart Grok
Build after saving the file. A project `.cursor/mcp.json` would be committed with the token in
it; use the home file.

### Grok Bot

Grok Bot's connectors run on its computer, not on this one. `http://127.0.0.1` there is not
Orbiter. Orbiter does not listen on the LAN or the internet, and this setup does not add a
tunnel. Pasting the MCP URL into a Grok Bot custom connector will not connect. There is no
connection JSON that reaches this machine from there.

### Cursor

Cursor reads the same `mcp.json` shape as Grok Build. Settings → **MCP** → add a server and
paste the MCP URL, then add the `Authorization` header from the copied connection. Or paste the
whole connection JSON into `~/.cursor/mcp.json`:

```json
{
  "mcpServers": {
    "Orbiter": {
      "url": "http://127.0.0.1:<port>/mcp",
      "headers": { "Authorization": "Bearer <pairing token>" }
    }
  }
}
```

Use the home file. A project `.cursor/mcp.json` is shared with the repository. Restart Cursor,
then ask it to search saved chats. `index_search` and `index_list` are the read-only tools.
They return titles, links, notes, and tags. They do not return a transcript.

## Sample prompt

After an assistant has connected and Orbiter is running, with some chats already saved:

> organize my chats and propose renames

The assistant can list and search the index, tag an item, and queue renames (`itemId`, `url`,
`provider`, new title). It cannot read a transcript. A queued rename waits for Orbiter Link.
The popup says how many are waiting. It does not apply them: that is
[issue #76](https://github.com/Anant/tekt.orbiter/issues/76).

## What is left for the browser

Orbiter Link's current build only **reads** `GET /renames?status=queued` and shows the count.
It does not claim a rename or change a title on claude.ai, chatgpt.com, or grok.com. The queue, the claim,
and the result report are implemented and described in [docs/rename-queue.md](docs/rename-queue.md)
so that work can plug in. When a result comes back as `applied`, Orbiter updates the saved title.
An older copy of the window does not put the previous title back.

## Checks that already ran

CI runs `scripts/test-install.sh`: the Linux tarball is unpacked into a temporary prefix, and
`orbiter mcp install` is pointed at a temporary Claude config that already has another server.
The test checks the backup, that the other server is still there, and that the Orbiter entry is
`command` plus `args: ["mcp"]` with no token. The same script checks that a Mac would ask for
the aarch64 or x64 disk image. On the macOS builder, when a DMG was just produced, the script
also attaches it under a temporary prefix. The PowerShell script is parsed on the Windows
builder. Attaching a DMG by hand is the same `install.sh` with `ORBIT_LOCAL_DMG` set, if you
want to repeat it outside CI.
