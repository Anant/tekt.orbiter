# Install Orbit

This is the prerelease a person can hand to someone else as one download. The app is still
**Orbit** (bundle id `md.tekt.orbit`). **Orbiter** is the name of the MCP server Claude Desktop
connects to, and of the `orbiter` command on your PATH. That command is the same program.

Orbit never asks for an API key, never reads chat messages, and never drives a browser. It opens
its own window, and it tells you how to load Orbit Link. Renames it queues are applied later by
Orbit Link in the browser you already use. See [the rename queue](docs/rename-queue.md).

## Download

From the [prerelease](https://github.com/Anant/tekt.orbiter/releases) (a tag such as
`v0.3.0-alpha.3`; prereleases are not marked Latest):

| Your computer | File |
| --- | --- |
| Mac, Apple chip | `Orbit_*_aarch64.dmg` |
| Mac, Intel | `Orbit_*_x64.dmg` |
| Windows | `Orbit_*_x64-setup.exe` or `Orbit_*_x64_en-US.msi` |
| Linux | `Orbit_*_amd64.tar.gz` (also `.AppImage` and `.deb` on the same release) |
| Orbit Link | `Orbit-Link-*.zip` and `Orbit-Link-*.xpi` |

Not sure which Mac? Apple menu → About This Mac. "Chip: Apple" is the aarch64 disk image.
"Processor: Intel" is the x64 one.

### One line

macOS or Linux, from the release you were given (the tag is baked into the copy of `install.sh`
attached to that release):

```sh
curl -fsSL https://github.com/Anant/tekt.orbiter/releases/download/v0.3.0-alpha.3/install.sh | sh
```

Windows PowerShell:

```powershell
irm https://github.com/Anant/tekt.orbiter/releases/download/v0.3.0-alpha.3/install.ps1 | iex
```

The script puts `orbit` and `orbiter` on `~/.local/bin` (macOS and Linux) or runs the NSIS
installer (Windows), starts Orbit if it is not already listening, and runs `orbiter mcp install`.
It does not install Chrome, Edge, or Firefox, and it does not load the extension.

Linux tarball needs WebKitGTK 4.1 (`libwebkit2gtk-4.1`). The `.deb` and AppImage on the same
release are the other ways to get that library bundled or declared. This prerelease's Linux
tarball is x86_64 only; the script says so and stops if you are on another architecture.

Add `~/.local/bin` to `PATH` if `orbiter` is not found in a new terminal.

## First launch (unsigned)

These builds are not signed or notarized.

- **macOS Gatekeeper.** Open the disk image and drag Orbit to Applications. If macOS says it
  cannot be opened, go to **System Settings → Privacy & Security** and choose **Open Anyway**
  next to Orbit. From a terminal, the same bypass is:

  ```sh
  xattr -dr com.apple.quarantine /Applications/Orbit.app
  ```

  Right-click Orbit in Applications and choose **Open** once if the button is not there yet.
  `install.sh` clears the quarantine flag on the copy it makes. You still confirm the first open.

- **Windows SmartScreen.** "Windows protected your PC" → **More info** → **Run anyway**.
  That applies to the `.exe`. The `.msi` is the same unsigned build for people who install with
  `msiexec`.

- **Linux.** `chmod +x` the AppImage, or use the tarball the script already marks executable.

## Orbit Link

Orbit does not install the extension. Preferences → **Install Orbit Link** opens a page on
`http://127.0.0.1:<port>/` (the port is one of 41479–41483) that names the browser you are in
and the address to paste. Those `chrome://` and `about:` addresses cannot be links.

1. Download `Orbit-Link-<version>.zip` and unzip it into a folder you keep. Deleting the folder
   uninstalls it. A git checkout can load `browser-extension/` instead.
2. **Chrome, Edge, Brave, Vivaldi, Opera:** turn on Developer mode, choose **Load unpacked**, and
   select that folder. The zip is the store-ready archive; the browser still wants the folder.
3. **Firefox:** `about:debugging#/runtime/this-firefox` → **Load Temporary Add-on** →
   `Orbit-Link-<version>.xpi`, or the folder's `manifest.json`. Firefox drops a temporary add-on
   when it quits. The xpi is unsigned, so it is not a permanent install.
4. In Orbit: Preferences → **Pair a browser**. In Orbit Link: **Allow Orbit access**, then
   **Pair with Orbit**.

**Import existing chats** reads Claude, ChatGPT, and Grok titles and links from the browser you
are signed into. The first import asks for `claude.ai`, `chatgpt.com`, and `grok.com`. Grok's
list is `https://grok.com/c/…`. x.com/i/grok is not scanned. Message content is never read.

The install page has no pairing token and no workspace in it.

## Updates

Orbit checks `https://github.com/Anant/tekt.orbiter/releases/download/updater/latest.json` when it
opens, and again every 6 hours while it stays open. That file is replaced on every release,
including prereleases. GitHub's Latest release is not used, because it skips prereleases.

When a newer version is signed with the key in the app, Orbit asks you to **Install and restart**
or **Not now**. It does not install by itself. A signature or manifest that does not verify is
shown. A missed network check stays quiet.

Orbit Link is still the zip or xpi you load yourself. When the manifest names a newer extension
than the one this app was built with (0.3.1 in this build), Orbit says so and points at
Preferences → Install Orbit Link.

The v0.3.0-alpha.2 install reports its version as 0.3.0. Semver treats that as newer than
0.3.0-alpha.3, so that install will not offer this one. Install alpha.3 once. After that, a later
prerelease is offered. The NSIS installer (`.exe`) is what the updater installs on Windows. The
MSI, deb, and tarball stay manual downloads.

## Claude Desktop

Either:

- Preferences → **Claude Desktop** → **Connect**, or
- `orbiter mcp install`

Both write an `Orbiter` entry into Claude Desktop's config and, if the file already existed,
copy it to `claude_desktop_config.json.bak-<time>` beside it. Other MCP servers in that file are
left in place. The pairing token is not written into the config. `orbiter mcp` reads it from
Orbit's own database, which is why Orbit has to have been opened once.

| System | Config |
| --- | --- |
| macOS | `~/Library/Application Support/Claude/claude_desktop_config.json` |
| Windows | `%APPDATA%\Claude\claude_desktop_config.json` |
| Linux | `~/.config/Claude/claude_desktop_config.json` |

The entry runs the Orbit program with one argument, `mcp`, which speaks MCP on stdin. Restart
Claude Desktop after connecting.

Loopback HTTP is the other transport, for a client that connects by URL. It is bound to
`127.0.0.1` only. Send `Authorization: Bearer <pairing token>` and `POST /mcp` with one JSON-RPC
body. A web page is refused even if it has the token. `GET /mcp` is not an event stream.

`orbiter mcp install --config <file>` writes a different file. That is how the installer is tested
without touching a real Claude Desktop config.

## Sample prompt

After Claude Desktop has restarted and Orbit is running, with some chats already saved:

> organize my chats and propose renames

Claude can list and search the index, tag an item, and queue renames (`itemId`, `url`,
`provider`, new title). It cannot read a transcript. A queued rename waits for Orbit Link.
The popup says how many are waiting. It does not apply them: that is
[issue #76](https://github.com/Anant/tekt.orbiter/issues/76).

## What is left for the browser

Orbit Link's current build only **reads** `GET /renames?status=queued` and shows the count.
It does not claim a rename or change a title on chatgpt.com or claude.ai. The queue, the claim,
and the result report are implemented and described in [docs/rename-queue.md](docs/rename-queue.md)
so that work can plug in. When a result comes back as `applied`, Orbit updates the saved title.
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
