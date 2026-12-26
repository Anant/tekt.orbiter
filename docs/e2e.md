# End-to-end harness

Two suites exercise the real desktop and a real Chrome. Neither is part of
**CI Gate**. Ordinary `pnpm test` and `cargo test` stay deterministic.

## Chrome and Orbiter Link

```sh
pnpm install
pnpm build:extension
pnpm test:e2e:chrome
```

This loads `build-extension` into a throwaway Chrome profile, starts Orbiter
(the debug or release binary if it is built, otherwise a loopback stand-in
that speaks the same routes), pairs through `GET /pair`, checks
`GET /proof?nonce=` against the pairing token (#373), opens `panel.html`,
saves a chat, and searches for it.

| Variable | Effect |
| --- | --- |
| `CHROME_PATH` | Chrome or Chromium binary. Defaults to Playwright's Chromium, because branded Chrome 137+ ignores `--load-extension`. |
| `ORBIT_BIN` | Desktop binary to start. Defaults to `src-tauri/target/{debug,release}/orbit`. |
| `ORBITER_E2E_MOCK=1` | Skip the desktop binary and use the loopback stand-in. |
| `ORBITER_E2E_REQUIRE_BINARY=1` | Fail if the real binary cannot start. |
| `DISPLAY` | Needed for headed Chrome. On a headless Linux host use `xvfb-run`. |

The desktop opens its pairing window at launch only when `ORBITER_E2E_PAIR=1`.
A normal launch still waits for Preferences.

The harness only ever runs against a throwaway workspace it created, on every OS.
It makes a temporary folder with an `orbiter-e2e-workspace` marker and passes
it as `ORBIT_DATA_DIR`. With `ORBITER_E2E_PAIR=1` the desktop refuses to start,
naming the path, unless that folder carries the marker and is not the live
workspace (`%APPDATA%\md.tekt.orbit`, `~/Library/Application Support/md.tekt.orbit`
or `$XDG_DATA_HOME/md.tekt.orbit`). Once both services listen it writes
`orbiter-e2e-ready.json` back into that folder, and the harness pairs only with
the ports named there. The run also stops, naming the path, when:

- an Orbiter is already answering on its ports — quit it first;
- the binary answers `/health` without writing the ready file, which is an
  older build on the live workspace — rebuild it;
- the live `orbit.sqlite` changed during the run.

None of these fall back to the loopback stand-in.

## Windows OS operations

On a Windows desktop:

```sh
# Deterministic: catalog, window list, capture stays off, PNG encode. Opens no app.
pnpm test:e2e:os

# Interactive: Notepad and Calculator, UI Automation, WGC, Drive SendInput, cleanup.
set ORBITER_E2E_OS=1
pnpm test:e2e:os
```

`cargo test --manifest-path src-tauri/Cargo.toml` on Windows runs the
deterministic check. The interactive tests return immediately unless
`ORBITER_E2E_OS=1`. Calculator is hosted by `ApplicationFrameHost.exe` on
Windows 10 and 11; the harness waits for that window when the catalog can
name Calculator.

## Both

```sh
pnpm test:e2e
```

On Linux this runs the cargo gate and the Chrome suite. The interactive
Windows suite is skipped off Windows.

## GitHub Actions

`.github/workflows/e2e.yml` runs on pull requests targeting `dev` or `main`,
pushes to `dev`, and `workflow_dispatch`. It is separate from
`.github/workflows/ci.yml`, so a flake here does not fail CI Gate.

- **Chrome Link** on `ubuntu-22.04` under `xvfb-run`.
- **Windows OS deterministic** on `windows-latest` without the interactive flag.
- **Windows OS interactive** on `windows-latest` with `ORBITER_E2E_OS=1`.
  Hosted Windows runners have a desktop session; if focus is stolen the job
  fails loudly and can be re-run from the Actions tab.
