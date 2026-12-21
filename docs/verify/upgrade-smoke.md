# Upgrade smoke test: N-1 to N

Run this for every tag before telling anyone to update. The automated tests (`tests/updates.test.mjs`)
check version ordering, manifest shape, signature handling and the eight-second timeout. They do not
show that a real installed build finds, downloads, verifies, installs and relaunches the next one with
its data still there. This procedure covers that part.

Throughout, **N-1** is the build already installed (for example `v0.3.0-alpha.6`) and **N** is the
tag being released (for example `v0.3.0-alpha.7`). For prerelease to stable, N-1 is the last alpha and
N is `v0.3.0`.

## What has to be true before you start

1. The release workflow for N finished green, including the `manifest` job. That job assembles
   `latest.json`, runs `scripts/verify-update-signatures.mjs` on it, and only then publishes it.
2. The feed names N:

   ```bash
   curl -fsSL https://github.com/Anant/tekt.orbiter/releases/download/updater/latest.json | jq '{version, extensionVersion, platforms: (.platforms | keys)}'
   ```

   `version` is N without the `v`. `platforms` lists `darwin-aarch64`, `darwin-x86_64`,
   `linux-x86_64` and `windows-x86_64`. If it still says N-1, stop: an installed app will see no update.
3. Optional: check the signatures yourself from a checkout of tag N. This needs `minisign` on PATH.

   ```bash
   curl -fsSL -o latest.json https://github.com/Anant/tekt.orbiter/releases/download/updater/latest.json && node scripts/verify-update-signatures.mjs latest.json
   ```

   Every platform should print `verified against the app public key for N`. Each failure names its
   platform and what failed: a signature that does not verify, a signed version that does not match
   the manifest, or an asset missing from the release.

## Per machine

Do this on at least one Mac (Apple chip if you have one), one Windows 10 or 11 machine, and one Linux
machine using the AppImage. Each platform installs updates differently, so passing on one says
nothing about the others.

### 1. Install N-1 cleanly and give it data

1. Quit Orbiter if it is running. Install N-1 from its release page:
   `https://github.com/Anant/tekt.orbiter/releases/tag/vN-1`.
2. Launch it. Open **Preferences** and check that the version reads N-1 and the channel reads
   **Alpha** for a prerelease, or **Release** for a stable build.
3. Pair a browser with Orbiter Link and import at least a few chats, so the index has rows.
   Add one note by hand so you have something you would notice losing.
4. Write down three things:
   - the chat and project counts Preferences shows (for example "1,240 chats indexed and 18 projects")
   - which browser is paired, and when it was last seen
   - where the index file is, and its size:
     - macOS: `~/Library/Application Support/md.tekt.orbit/orbit.sqlite`
     - Windows: `%APPDATA%\md.tekt.orbit\orbit.sqlite`
     - Linux: `${XDG_DATA_HOME:-~/.local/share}/md.tekt.orbit/orbit.sqlite`
5. Copy that folder somewhere safe. If the upgrade loses data, the copy is your evidence and your way back.

### 2. Find the update

1. In Preferences → Updates, click **Check now**.
2. Expected: within a few seconds the **Install and restart** button appears, and the toast reads
   "Orbiter N is ready."
3. If Check now shows a message instead, read it before you go on. The app is meant to show it:
   - A message about a signature, a key, a signed version, or "tampered" means the manifest and the
     payload do not match. **Stop and file it.** Do not change the key or turn verification off.
   - "the platform `…` was not found in the response `platforms` object" means the manifest left
     this machine's platform out. Stop and file it.
   - "Could not reach the update source." means the request failed. Run the `curl` in the
     prerequisites from the same machine. If that works, file it.
   - "The update feed returned HTTP …" names the status and the feed URL. Use **Retry** or
     **Check now**. A non-2xx is the feed answering, not the machine being offline.
   - "The update source did not answer within 15 seconds" names the feed URL. Try **Retry** once.
     If it happens again, file it with your network details.
   - "Orbiter Link version is unknown/invalid (…)" means `extensionVersion` in the feed is not a
     version. The raw value is in the parentheses. File it. Do not hide it.
   - If it stays on **Checking…** for more than about 20 seconds, that is a bug. The app check
     gives up at 15 seconds.

### 3. Install and relaunch

1. Click **Install and restart**.
2. Expected for each platform:
   - **macOS:** the app quits and reopens by itself. Unsigned builds may show Gatekeeper again;
     write down whether that happened.
   - **Windows:** the NSIS installer runs quietly, with no wizard, and then the app reopens.
     SmartScreen may appear on unsigned builds; write it down. MSI is not the updater payload.
   - **Linux AppImage:** the AppImage file is replaced where it is and relaunched.
     `.deb` and `.tar.gz` installs do not update themselves. Upgrade those with the package or
     with `install.sh`, and check the rest of this list the same way.
3. If the app does not come back within about a minute, open it by hand and note that.

### 4. Check that N is running and nothing was lost

1. Preferences shows version N. The channel matches N: **Alpha** for a prerelease, **Release** for stable.
2. The chat and project counts match what you wrote down in step 1.4. The note you added by hand is still there.
3. The paired browser is still paired. In that browser, save a new chat with Orbiter Link and
   check that it appears in Orbiter. That shows the companion service came back on its port
   (41479 to 41483) and the pairing token survived.
4. `orbit.sqlite` is still in the same folder, and it is no smaller than before unless you deleted something.
5. Click **Check now** again. Expected: no offer, because N is already the newest version.
6. If `extensionVersion` in the feed is newer than the Orbiter Link that ships with N-1, the
   Orbiter Link notice should appear once after the check, and **Dismiss** should hide it.
   If it is the same version, no notice should appear.

### 5. Prerelease to stable, once per stable release

Run steps 1 to 4 again with N-1 set to the last alpha and N set to the stable tag. Also check that
a machine already on the stable build is **not** offered a later alpha of the same version. For example,
`0.3.0` must not be offered `0.3.0-alpha.8`. A prerelease of the next version, such as `0.3.1-alpha.1`,
will be offered, because there is only one feed.

## Recording the result

Add one line per machine to the release's notes, or to the issue for the release:

```
vN-1 → vN · macOS 15 arm64 · found ✓ · installed ✓ · relaunched ✓ · index 1,240/18 kept ✓ · pairing kept ✓ · notes: Gatekeeper prompt shown again
```

Any ✗ blocks announcing N. A failure that the app showed by name is useful. One that it hid, or
reported as "Could not reach the update source." when the feed was actually reachable, is a second
bug: file it as well, because principle 6 says failures must be loud.

## What Check now says

- The app check waits 15 seconds (`APP_CHECK_MS`) and passes that timeout to the updater plugin.
  The message names the feed URL and tells you to use Check now again. **Retry** does the same.
- A non-2xx response names the HTTP status and the feed URL, and offers **Retry**.
- A broken `extensionVersion` is shown as `unknown/invalid (raw value)`. A missing field still
  means no Orbiter Link notice. A release build still refuses to publish that manifest.
