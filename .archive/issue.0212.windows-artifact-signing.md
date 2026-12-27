---
issue: 212
title: Artifact Signing setup for Windows
state: done
opened: 2026-12-20
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/212
owner: github
arkitype: [01]
prerequisites: []
---

# Windows Artifact Signing

GitHub issue #212 (`W7-0.8`) asks for Microsoft Artifact Signing on the Windows
installer, referencing #161. This file is the reading used while wiring the
repository. Azure identity validation and the first signed installer still need
the owner's account.

## What

The release workflow Authenticode-signs the Windows installer with Microsoft
Artifact Signing when the six repository names in
`docs/windows-artifact-signing.md` are present. Until they are, the Windows job
builds unsigned and stays green. A partial set fails and names what is missing.

Tauri's updater signature is a separate minisign check. Artifact Signing does
not replace it. Signing runs as `bundle.windows.signCommand` during
`tauri build`, so the updater `.sig` is computed over the already-signed
installer.

## Why it matters

Every unsigned Windows release is a new unknown executable to SmartScreen.
The updater still has to verify its own signature after the installer bytes
change.

## Ruled out

- Treating Artifact Signing as covering the updater signature. The app still
  checks minisign against the public key in `tauri.conf.json`.
- Signing after `tauri-action` uploads. That changes the installer after the
  `.sig` was written, and the updater then refuses the download.
- `artifact-signing-cli` as the sign command. That tool logs in with
  `AZURE_CLIENT_SECRET`. #161 asks for a federated identity and no stored
  client secret.
- Committing a certificate, a client secret, or placeholder Azure identifiers.
- Wiring SignPath in this change. It is the fallback if Anant does not qualify
  for Artifact Signing; see the docs.
- Failing pull-request CI when the Azure names are absent. Those jobs stay
  unsigned on purpose.
- A string `signCommand`. Tauri splits that form on spaces and leaves quote
  characters in the `-File` argument. The generated overlay uses the object
  form with an unquoted script path.
- Authenticode-checking `target/release/orbit.exe` after bundling. Tauri
  restores that file unsigned. Verification covers the NSIS and MSI installers.

## Done when

A signed Windows test installer comes out of CI, the signing identity is
documented, and updater signing has been verified separately. The repository
side of that is this change. The signed installer itself waits on Anant's
Azure qualification and the six names being set.
