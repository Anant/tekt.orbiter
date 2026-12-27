# BYO-cloud sync and backup research dossier

Verified, code-pinned notes for the later Arkitype PRD. This folder does **not** rewrite
`.arkitype/00-arkitype.md`–`04-interface.md`, does **not** change app source, and does **not**
vendor the upstream trees. Clones lived only in `/tmp/byo-cloud-sync/` while this dossier
was written.

- Notion task: [Implement OpenDAL BYO-Cloud Sync](https://app.notion.com/p/43d02ca7ee938104be05f11552bf3f68)
- Orbiter pin: `dev` at `6ad2a500760601c8785c8db23dc41a4996bc1a72` (2026-12-21)
- Inspection date: 2026-12-21
- Companion files: [idea-queue.md](idea-queue.md), [code-map.md](code-map.md)
- Decision records this dossier must stay inside: `.knowledge/accounts.sync.md` (#229),
  `.knowledge/orbit.principles.md` principles 2, 3, 4, 6, 7, 8, `.knowledge/content.indexing.md`
  (#62), `.knowledge/third-party.licences.md`

The next pass authors one consolidated Plan + Arkitype PRD and then updates `00`–`04` so the
app stays regenerable. This pass only records what the five trees actually contain, and how
BYO-cloud sync should land on Orbiter's current Rust/Tauri store.

## Executive summary

Orbiter already keeps a local, per-item SQLite index (`items`, `tombstones`, `settings`,
`item_tags`, `items_fts`). Sync, when built, copies that **L0** index (titles, names, URLs,
notes, tags) to storage the user owns. Local SQLite stays the working copy. A missing or
unreachable remote does not empty the product (principles 3 and 6). An Orbiter account is
optional and is never required to pick a sync target.

Recommended engine:

1. One Rust `SyncBackend` trait in `src-tauri`, backed by **Apache OpenDAL** (`apache/opendal`,
   Apache-2.0).
2. **Immutable per-device change files** under `orbiter/<vault>/devices/<device-id>/`, so no
   two computers ever write the same object.
3. Merge into local SQLite by `updated` timestamp plus tombstones (`#6`, `#231`). CRDTs stay
   ruled out, as `#6` already recorded.

Rollout, in order: synced folder (`#60`) → native S3 / R2 / WebDAV (`#52`, `#73`) → direct
Google Drive (`drive.file`) and OneDrive (`Files.ReadWrite.AppFolder`) OAuth → optional hosted
Orbiter Cloud (`#59`) on the same engine.

Optional password-based encryption before upload is an adopt-or-backlog item. Full-chat
encrypted chunked S3 backup waits until L1 lands. Bundling `rclone`, Litestream, Syncthing,
or a CRDT is skipped for live sync.

## How the pins were checked

Each repository was shallow-cloned (`git clone --depth 1`) into `/tmp/byo-cloud-sync/`.
HEAD SHA, commit subject, and the root `LICENSE` file were read from that clone. Every
permalink in `code-map.md` uses that full SHA. crates.io was queried on 2026-12-21 for
OpenDAL's published versions and `rust-version`. Google Drive scope classes and the OneDrive
App Folder contract were read from the current Google and Microsoft developer pages.

Licence rule used here:

- A tree whose root grant is Apache-2.0 or MIT may be studied for code reuse, subject to
  NOTICE / `THIRD_PARTY_LICENSES/` if code is later copied.
- A second licence file, if present, is recorded even when it is not the root grant.
- AGPL-3.0 trees are **ideas only**. No code, comments, or distinctive file layouts are
  copied. `deny.toml` already refuses GPL and AGPL crates.
- PolyForm Strict (`pro/`) is not a source of reusable code.

## Licence hygiene matrix

| Repo | HEAD SHA | Verified licence | Code reuse | Ideas |
| --- | --- | --- | --- | --- |
| [apache/opendal](https://github.com/apache/opendal) | `1d5ba4cb041a0e03a2ee1cf6bd4d52bf8e6953bd` | Apache-2.0. Root `LICENSE` is the Apache 2.0 text. `core/Cargo.toml` `license = "Apache-2.0"`. Workspace version `0.60.0`, `rust-version = "1.95"`. `NOTICE`: Apache OpenDAL, Copyright 2023-2026 The Apache Software Foundation. Nested `core/LICENSE` and `core/core/LICENSE` are the same Apache-2.0 grant. Binding trees carry extra MPL / CC0 / libgcc files; Orbiter would depend on the Rust crate, not those bindings. | Yes, as a Cargo dependency, after MSRV and `cargo deny` pass. | Unified `Operator` (`read` / `write` / `list` / `stat` / `delete`); services `fs`, `s3`, `webdav`, `gdrive`, `onedrive`, `dropbox`; S3-compatible endpoint for R2. |
| [remotely-save/remotely-save](https://github.com/remotely-save/remotely-save) | `34db181af002f8d71ea0a87e7965abc57b294914` | Root `LICENSE` splits the tree: `src`, `tests`, `docs`, `assets` are Apache-2.0; `pro/` is **PolyForm Strict 1.0.0**. `src/LICENSE` is Apache-2.0. `package.json` `"license": "SEE LICENSE IN LICENSE"`, version `0.5.25`. **`assets/branding/LICENSE.txt` is CC BY-SA 4.0** — do not copy branding. | Apache-2.0 core only (`src/fsS3.ts`, `src/fsWebdav.ts`, `src/fsOnedrive.ts`, `src/encryptRClone.ts`, setup docs). **Do not copy `pro/`.** Google Drive live sync lives in `pro/src/fsGoogleDrive` and is imported from `src/fsGetter.ts`; that Drive client is PolyForm. Drive **docs** under `docs/remote_services/googledrive/` are Apache-2.0 and may be read for the `drive.file` UX. | Per-provider setup guides; OneDrive App Folder scopes `User.Read` + `Files.ReadWrite.AppFolder` + `offline_access`; rclone-crypt compatibility (base64 names); FakeFs adapter split. |
| [johannesjo/super-productivity](https://github.com/johannesjo/super-productivity) | `36fc32223f1c846729eb42eb7554aa983519c014` | MIT, Copyright (c) 2018 Johannes Millan. `package.json` `"license": "MIT"`, version `20.4.0`. `android/LICENSE` is MIT, Copyright (c) 2020 Johannes Millan. Root `NOTICE` lists docs/skill third-party material, not the sync engine. | Yes, MIT, if code is later copied with the notice. Prefer ideas: Orbiter's engine is Rust. | Password encryption before upload (Argon2id + AES-GCM); local-folder / WebDAV / Dropbox / OneDrive file providers; sync-then-reencrypt so a password change does not drop peer edits. |
| [laurent22/joplin](https://github.com/laurent22/joplin) | `baab992a9bbc8f62d12356fed5d1c7acf90d66d9` | **AGPL-3.0-or-later** unless a subdirectory has its own LICENSE. `packages/server/LICENSE.md` is the **Joplin Server Personal Use License**, not AGPL and not a reuse grant. Several `packages/fork-*` trees have their own licences. | **No. Ideas only. No code copy.** | Filesystem sync target; one synchronizer over many targets; E2EE master-key model; conflict copies rather than silent overwrite. |
| [siyuan-note/siyuan](https://github.com/siyuan-note/siyuan) | `b490d02338e40b2e3b48f92120b0db8f63d99c82` | Root `LICENSE` is **GNU AGPL v3**. Kernel files carry `SPDX-License-Identifier: AGPL-3.0-or-later`. **`app/appearance/LICENSE` is MIT**, Copyright (c) 2020-present SiYuan. This dossier still treats SiYuan as ideas / visual reference only, including the MIT appearance tree, unless a later pass explicitly copies appearance assets and adds the MIT notice. | **No. Ideas only. No code copy.** | Encrypted snapshot repo over S3 / WebDAV / local; chunked download/upload of a snapshot index; restore a named snapshot; daylight light-mode tokens as a visual reference. |

### OpenDAL MSRV (must be decided before the crate is added)

crates.io on 2026-12-21:

| Crate version | `rust-version` | Fits Orbiter `src-tauri/Cargo.toml` `rust-version = "1.90"`? |
| --- | --- | --- |
| `0.60.0` (this clone) | 1.95 | No |
| `0.59.x`, `0.58.x` | 1.91 | No |
| `0.57.0` | 1.85 | Yes |
| `0.56.0` | 1.85 | Yes |

The implementation issue must either pin an OpenDAL release whose MSRV is ≤ 1.90, or raise
Orbiter's `rust-version` in the same change. Do not add `0.60.0` against `rust-version = "1.90"`.

OpenDAL `GdriveConfig.scope` defaults to `https://www.googleapis.com/auth/drive`, which Google
classifies as **restricted**. Orbiter must set `scope` to
`https://www.googleapis.com/auth/drive.file` (non-sensitive). Leaving the default would pull
in restricted-scope verification and, if restricted data is stored or transmitted on a
server, a security assessment.

## Recommended architecture

```text
Find / save / import
        │
        ▼
 local SQLite  (orbit.sqlite)     ← working copy; FTS stays local and is rebuilt
        │
        │  merge by items.updated + tombstones.deleted_at
        ▼
 SyncBackend  (Rust trait)
        │
        ▼
 OpenDAL Operator
   fs | s3 | webdav | gdrive | onedrive
        │
        ▼
 orbiter/<vault>/
   manifest.json                  ← schemaVersion, vault id; not a live DB
   devices/<device-id>/
     <seq>-<utc>.json             ← immutable change file written only by this device
     snapshot.json                ← optional compacted L0 snapshot for a new device
   backups/l1/                    ← post-L1 encrypted chunks; separate prefix
```

Rules that keep this inside the existing decisions:

- **Local SQLite remains the working copy.** Sync never opens `orbit.sqlite` on the remote
  and never copies WAL, `-shm`, or `items_fts`.
- **One writer per object.** Device A writes only under `devices/<A>/`. Device B lists and
  reads A's files and writes only under `devices/<B>/`. Conflict is a merge in SQLite, not a
  fight over one remote JSON document.
- **Last-write-wins on `updated`, tombstones win when newer.** Same rule `store.rs` already
  uses between the window and the companion (`write_window_item`). `#6` ruled out a CRDT
  because the data is small, rarely edited, and mostly additive.
- **Phase 2 payload is L0.** Titles, names, URLs, notes, tags, ids, dates, provider, pin.
  No message text. The change-file format carries `schemaVersion` so L1/L2 can be added
  later without breaking older clients (`#231`).
- **Credentials stay on the machine** in the OS keychain (same store as model keys). They
  are never written into a change file, never sent to Anant (`#73`, `#229`).
- **Sync is the desktop app talking to the chosen store.** The companion stays on
  `127.0.0.1` (principle 4). Identity OAuth (`#230`) is a separate consent from connecting
  Drive or OneDrive.
- **Fail loudly.** A list that returns nothing, a refused `HEAD`, or a schema the client
  does not know is named in the error (principle 6). A silent empty merge is a bug.
- **`#73`'s single `orbiter/index/v1/index.json` last-write-wins object is not the live
  format.** It remains a useful first S3 *push/pull snapshot* if someone builds `#73`
  before the per-device engine. Live multi-device sync uses the per-device layout so two
  computers never overwrite one file. The PRD pass should say which of those two `#73`
  still is.

`device-id` is a stable, local, non-identifying id (as `#73` already asked). It is created
once in `settings` and is not the machine hostname.

## Rollout sequence

Adopt in this order. Each step uses the same `SyncBackend` and the same on-remote layout.

### Step 1 — Synced folder (`#60`)

The user picks an existing OneDrive, iCloud Drive, Google Drive, or Dropbox folder that the
desktop sync app already mirrors. Orbiter reads and writes files there through OpenDAL `fs`.
Zero OAuth. Works on macOS, Windows, and Linux as soon as that folder exists.

`pick_folder` already exists. The new work is the change-file writer/reader and the merge.

Caveat to record in the UI: two machines must point at the *same* cloud folder, and the
desktop sync app must be allowed to finish uploading before the other machine pulls.
iCloud Drive on Linux is whatever folder the user actually has; Orbiter does not invent an
iCloud API.

### Step 2 — Native S3 / R2 / WebDAV (`#52`, `#73`)

OpenDAL `s3` (AWS, Cloudflare R2, Backblaze B2, MinIO, and other S3-compatible endpoints)
and `webdav`. The user supplies bucket or URL, region, prefix, and credentials.

Setup UI follows Remotely Save's per-provider guides: numbered steps, a connectivity check
that names the failure, and a note that the remote may cost money. Write Orbiter's own
guides; do not paste Remotely Save's screenshots or prose.

`#73` asked for the user's own bucket and keychain credentials. `#52` is the fuller
multi-device product. Presigned URLs and Anant-mediated isolation stay out of Step 2
(`#73` already said so).

### Step 3 — Direct Google Drive and OneDrive OAuth

For Linux, or for anyone without the desktop sync apps.

- Google Drive: scope **`https://www.googleapis.com/auth/drive.file` only**. Non-sensitive.
  Avoids restricted scopes and the CASA / security-assessment path. OpenDAL's default
  `drive` scope must be overridden. The app sees files it created; a folder the user made
  by hand on the Drive website is invisible, which Remotely Save's Drive caveat already
  describes.
- OneDrive: scope **`Files.ReadWrite.AppFolder`**, folder **`/Apps/Orbiter`**
  (`/drive/special/approot`). Remotely Save's free OneDrive client already requests
  `Files.ReadWrite.AppFolder`. Full-drive OneDrive (`Files.ReadWrite`) stays out.

This consent is separate from Google / Microsoft *identity* sign-in (`#230`). Tokens live
in the OS keychain. PKCE, loopback redirect, no client secret in the desktop app — same
shape as `#230`, different scopes, different consent screen (principle 8).

Native Dropbox OAuth can reuse OpenDAL `dropbox` later; it is not required to finish Step 3.

### Step 4 — Hosted Orbiter Cloud (`#59`)

A managed S3/R2 bucket for people who do not want to create their own. Same
`SyncBackend`, same change-file layout, same optional client-side encryption. Never the
default, never required, never the only way to keep using Orbiter (`#229`).

## What Orbiter already has (so the PRD does not re-invent it)

On this `dev` pin Orbiter already:

- Stores the workspace as per-item SQLite rows (`src-tauri/src/store.rs`): `items` with
  `updated`, `tombstones`, `settings`. `#6` has landed in code even though
  `.arkitype/02-database.md` still describes the old JSON blob.
- Merges two local writers by `updated` and tombstones (`store.rs` `write_window_item`).
- Keeps L0 FTS5 in `items_fts` (`src-tauri/src/index.rs`). Search is local.
- Resolves the database path in `src-tauri/src/paths.rs` (`orbit_database`).
- Exports a JSON backup the user chooses (`export_backup` in `main.rs`) and restores from
  Preferences → Sync (`src/Preferences.tsx`). "Re-sync now" today re-reads the **local**
  index; it is not cloud sync.
- Holds user secrets in the OS keychain (`model_clients.rs` `OsKeychain`).
- Records optional accounts and user-owned sync in `.knowledge/accounts.sync.md`.

What it does **not** have: a `SyncBackend`, a `device-id`, change files, OpenDAL, cloud
credentials, or a Preferences control that names a remote target.

## Integration hooks (for the later `00`–`04` pass)

Do not edit these files in this PR. The consolidated PRD should land the following as
**intended, unbuilt** work.

| Layer | Hook |
| --- | --- |
| `00-arkitype.md` | SITE PROFILE: optional sync targets; `device-id` in settings; remote layout `orbiter/<vault>/devices/<device-id>/`. Keep `constellation.planned` pointing at user-owned storage. |
| `01-infrastructure.md` | Add `opendal` with the chosen features (`services-fs`, `services-s3`, `services-webdav`, later `services-gdrive` / `services-onedrive`). Record the MSRV pin. CSP `connect-src` stays loopback unless a later design lets the webview talk to the cloud; the recommended path is Rust-side OpenDAL, so CSP need not list S3 hosts. |
| `02-database.md` | Current schema is already rows (the file is stale). Add intended sync tables or settings keys: `device_id`, last-seen remote cursor per device, optional encryption flag. FTS remains derived and unsynced. L1 backup chunks are not L0 rows. |
| `03-software.md` | New commands: pick sync folder, connect S3/WebDAV, start Drive/OneDrive OAuth, sync now, disconnect. Merge rules extend `store.rs` LWW + tombstones to remote change files. Keychain accounts for bucket keys and OAuth tokens. Fail with a named reason. |
| `04-interface.md` | Preferences → Sync today is local re-sync, Backup, Restore. Add target picker, last cloud sync, encryption password, per-provider setup. Keep Backup/Restore as the offline path (`#229`). Light-mode polish is a separate backlog note. |

Issue map:

| Issue | Role in this dossier |
| --- | --- |
| `#6` | Per-item `updated` + tombstones. Prerequisite, already in `store.rs`. CRDT ruled out. |
| `#52` | Full user-owned S3 sync. Step 2 / live engine. |
| `#53` | Ledger of where each item was sent. Useful after the first remote exists; not required to land Step 1. |
| `#54` | Naming convention for synced files. The `orbiter/<vault>/devices/<device-id>/` layout is the proposal this dossier makes; `#54` still owns the written convention. |
| `#59` | Hosted bucket. Step 4, same engine. |
| `#60` | Shared folder. Step 1. |
| `#73` | Narrow S3 push/pull. Fold into Step 2; do not ship a second live format. |
| `#229` | Accounts optional; sync to user-owned storage; L1 encrypted on the client. |
| `#231` | Index sync, L0, versioned format, tombstones, defined conflicts. |
| `#230` | Identity OAuth. Not Drive/Files scopes. |

## Attribution if code is later copied

Orbiter is BSL 1.1. Apache-2.0 reuse needs the upstream copyright, licence text, and NOTICE
contents in `NOTICE` and `THIRD_PARTY_LICENSES/`. MIT reuse needs the copyright and
permission notice. About must name the copied work. Ideas without copied code do not need
those texts (`.knowledge/third-party.licences.md`).

Do not brand Orbiter with OpenDAL, Remotely Save, Super Productivity, Joplin, or SiYuan.

Joplin and SiYuan stay ideas only. Remotely Save `pro/` stays unused. Remotely Save
branding (CC BY-SA 4.0) stays unused.

## Out of scope for this dossier

Implementing sync; editing `00`–`04`; vendoring upstream trees; Google restricted Drive
scopes; OneDrive full-file access; syncing live SQLite or FTS; syncing L1 before v0.6
opt-in; bundling `rclone`; Litestream as a live multi-writer; Syncthing as an Orbiter
feature; CRDTs (`cr-sqlite`, Automerge).
