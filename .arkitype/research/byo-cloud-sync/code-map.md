# Code map — BYO-cloud sync and backup

Permalinks are pinned to the clone HEADs in [README.md](README.md). Line ranges were read
from those clones on 2026-12-21. Idea ids match [idea-queue.md](idea-queue.md).

Orbiter paths are relative to this repository at `dev` `6ad2a500760601c8785c8db23dc41a4996bc1a72`.

Joplin and SiYuan entries are **ideas only — no code copy**. Remotely Save `pro/` is
PolyForm Strict and is not a source of reusable code.

---

## Attribution / NOTICE

If a later change **copies** code (not merely an idea):

1. Add the upstream copyright + licence text to `NOTICE` and a file under
   `THIRD_PARTY_LICENSES/`. Apache-2.0 also needs the NOTICE contents.
2. Name the work in Settings → About.
3. Keep the upstream `LICENSE` text with the copied portion.

| Upstream | LICENSE permalink | NOTICE line if code is copied |
| --- | --- | --- |
| Apache OpenDAL | https://github.com/apache/opendal/blob/1d5ba4cb041a0e03a2ee1cf6bd4d52bf8e6953bd/LICENSE · NOTICE: https://github.com/apache/opendal/blob/1d5ba4cb041a0e03a2ee1cf6bd4d52bf8e6953bd/NOTICE | `Apache OpenDAL` — Copyright 2023-2026 The Apache Software Foundation — Apache-2.0. A Cargo dependency still needs the licence and NOTICE in the third-party set. |
| Remotely Save (core) | Root split: https://github.com/remotely-save/remotely-save/blob/34db181af002f8d71ea0a87e7965abc57b294914/LICENSE · `src/LICENSE`: https://github.com/remotely-save/remotely-save/blob/34db181af002f8d71ea0a87e7965abc57b294914/src/LICENSE | `Remotely Save` — Apache-2.0 for `src`/`tests`/`docs`/`assets`. Do **not** copy `pro/` (https://github.com/remotely-save/remotely-save/blob/34db181af002f8d71ea0a87e7965abc57b294914/pro/LICENSE PolyForm Strict 1.0.0). Do **not** copy `assets/branding/` (CC BY-SA 4.0). |
| Super Productivity | https://github.com/johannesjo/super-productivity/blob/36fc32223f1c846729eb42eb7554aa983519c014/LICENSE | `Super Productivity` — Copyright (c) 2018 Johannes Millan — MIT |
| Joplin | https://github.com/laurent22/joplin/blob/baab992a9bbc8f62d12356fed5d1c7acf90d66d9/LICENSE | **Ideas only. No NOTICE, because no code is copied.** AGPL-3.0-or-later. `packages/server/LICENSE.md` is a Personal Use licence. |
| SiYuan | https://github.com/siyuan-note/siyuan/blob/b490d02338e40b2e3b48f92120b0db8f63d99c82/LICENSE · appearance MIT: https://github.com/siyuan-note/siyuan/blob/b490d02338e40b2e3b48f92120b0db8f63d99c82/app/appearance/LICENSE | **Ideas only. No NOTICE, because no code is copied.** Kernel is AGPL-3.0. Appearance is MIT but this dossier still does not copy it. |

Ideas without copied code need no NOTICE entry (`.knowledge/third-party.licences.md`).
`deny.toml` allows Apache-2.0 and MIT and refuses GPL/AGPL.

---

## Idea → upstream permalinks → Orbiter landing

### 1. Core architecture

| Idea | Upstream (pinned) | Orbiter today | Arkitype layer |
| --- | --- | --- | --- |
| 1.1 OpenDAL Operator | `Operator` struct: https://github.com/apache/opendal/blob/1d5ba4cb041a0e03a2ee1cf6bd4d52bf8e6953bd/core/core/src/types/operator/operator.rs#L199-L211 · `read`: https://github.com/apache/opendal/blob/1d5ba4cb041a0e03a2ee1cf6bd4d52bf8e6953bd/core/core/src/types/operator/operator.rs#L663-L666 · `write`: https://github.com/apache/opendal/blob/1d5ba4cb041a0e03a2ee1cf6bd4d52bf8e6953bd/core/core/src/types/operator/operator.rs#L930-L933 · `list`: https://github.com/apache/opendal/blob/1d5ba4cb041a0e03a2ee1cf6bd4d52bf8e6953bd/core/core/src/types/operator/operator.rs#L2217-L2219 · crate features `services-fs` / `s3` / `webdav` / `gdrive` / `onedrive` / `r2`: https://github.com/apache/opendal/blob/1d5ba4cb041a0e03a2ee1cf6bd4d52bf8e6953bd/core/Cargo.toml#L180-L244 · workspace MSRV 1.95: https://github.com/apache/opendal/blob/1d5ba4cb041a0e03a2ee1cf6bd4d52bf8e6953bd/core/Cargo.toml#L40-L43 · service table: https://github.com/apache/opendal/blob/1d5ba4cb041a0e03a2ee1cf6bd4d52bf8e6953bd/README.md#L133-L144 | No OpenDAL. `src-tauri/Cargo.toml` has `reqwest`, `rusqlite`, `keyring`. `rust-version = "1.90"`. | `01` crates |
| 1.1b `fs` backend | https://github.com/apache/opendal/blob/1d5ba4cb041a0e03a2ee1cf6bd4d52bf8e6953bd/core/services/fs/src/backend.rs#L34-L39 · `FsConfig.root` / `atomic_write_dir`: https://github.com/apache/opendal/blob/1d5ba4cb041a0e03a2ee1cf6bd4d52bf8e6953bd/core/services/fs/src/config.rs#L24-L35 | `pick_folder` in `main.rs` L533–537; `paths.rs` `project_folder` | `03` |
| 1.2 Per-device files | (Orbiter layout proposal; Super Productivity writes provider files rather than sharing SQLite: https://github.com/johannesjo/super-productivity/blob/36fc32223f1c846729eb42eb7554aa983519c014/src/app/op-log/sync-providers/file-based/file-based-sync-adapter.service.ts) | No `device-id`. `#73` proposed a single `index.json`. | `02` settings, `03` |
| 1.3 LWW + tombstones | (Orbiter) `store.rs` schema `updated` / `tombstones`; `write_window_item` leaves a newer row or tombstone alone | `src-tauri/src/store.rs` L16–44, L269–323 | `02`, `03` merge rules |
| 1.4 Versioned L0 payload | `#73` issue body; `#231` | `index.rs` `PUBLIC_KEYS` L22–33 already an L0 allowlist | `02`, `03` |
| 1.5 Keychain | (Orbiter) | `model_clients.rs` `OsKeychain` L1277–1288 | `03` |

### 2. Rollout

| Idea | Upstream (pinned) | Orbiter today | Arkitype layer |
| --- | --- | --- | --- |
| 2.1 Synced folder | OpenDAL `fs` as above. Super Productivity Electron folder pick: https://github.com/johannesjo/super-productivity/blob/36fc32223f1c846729eb42eb7554aa983519c014/src/app/op-log/sync-providers/file-based/local-file/local-file-sync-electron.ts#L20-L38. Joplin filesystem target (**ideas only**): https://github.com/laurent22/joplin/blob/baab992a9bbc8f62d12356fed5d1c7acf90d66d9/packages/lib/SyncTargetFilesystem.ts#L8-L40 | Preferences Sync is local re-sync / Backup / Restore: `src/Preferences.tsx` L310–318. `export_backup` `main.rs` L539–556 | `04` Sync, `03` |
| 2.2 S3 / R2 | `S3Config` bucket + R2 endpoint comment: https://github.com/apache/opendal/blob/1d5ba4cb041a0e03a2ee1cf6bd4d52bf8e6953bd/core/services/s3/src/config.rs#L34-L68 · `services-r2` aliases `s3`: https://github.com/apache/opendal/blob/1d5ba4cb041a0e03a2ee1cf6bd4d52bf8e6953bd/core/Cargo.toml#L234 · Remotely Save S3 client: https://github.com/remotely-save/remotely-save/blob/34db181af002f8d71ea0a87e7965abc57b294914/src/fsS3.ts#L1-L36 · R2 guide: https://github.com/remotely-save/remotely-save/blob/34db181af002f8d71ea0a87e7965abc57b294914/docs/remote_services/s3_cloudflare_r2/README.md#L1-L27 · B2 guide: https://github.com/remotely-save/remotely-save/blob/34db181af002f8d71ea0a87e7965abc57b294914/docs/remote_services/s3_backblaze_b2/README.md#L1-L20 | No S3 client | `03`, `04` |
| 2.2 WebDAV | `WebdavConfig`: https://github.com/apache/opendal/blob/1d5ba4cb041a0e03a2ee1cf6bd4d52bf8e6953bd/core/services/webdav/src/config.rs#L26-L39 · Remotely Save: https://github.com/remotely-save/remotely-save/blob/34db181af002f8d71ea0a87e7965abc57b294914/src/fsWebdav.ts#L1-L18 · Super Productivity WebDAV factory: https://github.com/johannesjo/super-productivity/blob/36fc32223f1c846729eb42eb7554aa983519c014/src/app/op-log/sync-providers/file-based/webdav/webdav.ts#L1-L31 | none | `03`, `04` |
| 2.2 FakeFs split (idea) | Remotely Save `getClient`: https://github.com/remotely-save/remotely-save/blob/34db181af002f8d71ea0a87e7965abc57b294914/src/fsGetter.ts#L19-L40. Note L1–L7 import **pro** Drive / full OneDrive — those imports are PolyForm; do not copy that file wholesale. | none | `03` |
| 2.3 Drive `drive.file` | OpenDAL default scope is restricted `drive`: https://github.com/apache/opendal/blob/1d5ba4cb041a0e03a2ee1cf6bd4d52bf8e6953bd/core/services/gdrive/src/config.rs#L45-L47 · Remotely Save Drive docs (`drive.file`, not-sensitive): https://github.com/remotely-save/remotely-save/blob/34db181af002f8d71ea0a87e7965abc57b294914/docs/remote_services/googledrive/README.md#L45-L57. The live Drive client is `pro/` — do not copy. Google scope table: https://developers.google.com/drive/api/guides/api-specific-auth | Identity OAuth is specified in `.knowledge/accounts.sync.md` and is **not** built. No Drive client. | `03`, `00` consent |
| 2.3 OneDrive App Folder | Remotely Save scopes: https://github.com/remotely-save/remotely-save/blob/34db181af002f8d71ea0a87e7965abc57b294914/src/fsOnedrive.ts#L24-L25 · App Folder guide: https://github.com/remotely-save/remotely-save/blob/34db181af002f8d71ea0a87e7965abc57b294914/docs/remote_services/onedrive/README.md#L1-L8 · OpenDAL `OnedriveConfig`: https://github.com/apache/opendal/blob/1d5ba4cb041a0e03a2ee1cf6bd4d52bf8e6953bd/core/services/onedrive/src/config.rs#L27-L40 · Microsoft App Folder: https://learn.microsoft.com/en-us/onedrive/developer/rest-api/concepts/special-folders-appfolder | none | `03` |
| 2.4 Hosted bucket | (Orbiter issues `#59`, `#229`) | none | `00` constellation, `03` |

### 3. Optional E2EE

| Idea | Upstream (pinned) | Orbiter today | Arkitype layer |
| --- | --- | --- | --- |
| 3.1 Super Productivity encrypt | Facade + Argon2id wire format: https://github.com/johannesjo/super-productivity/blob/36fc32223f1c846729eb42eb7554aa983519c014/packages/sync-core/src/encryption.ts#L1-L43 · enable/change password syncs first: https://github.com/johannesjo/super-productivity/blob/36fc32223f1c846729eb42eb7554aa983519c014/src/app/imex/sync/file-based-encryption.service.ts#L43-L80 | SQLite file is plaintext. Keychain exists for model keys. | `02` when sync lands |
| 3.1 Remotely Save rclone-crypt | Cipher wrapper: https://github.com/remotely-save/remotely-save/blob/34db181af002f8d71ea0a87e7965abc57b294914/src/encryptRClone.ts#L1-L31 · format notes (base64 names): https://github.com/remotely-save/remotely-save/blob/34db181af002f8d71ea0a87e7965abc57b294914/docs/encryption/rclone.md#L1-L22 · two formats: https://github.com/remotely-save/remotely-save/blob/34db181af002f8d71ea0a87e7965abc57b294914/docs/encryption/README.md#L1-L8 | none | `03` |
| 3.1 Joplin E2EE (**ideas only**) | https://github.com/laurent22/joplin/blob/baab992a9bbc8f62d12356fed5d1c7acf90d66d9/packages/lib/services/e2ee/EncryptionService.ts#L1-L27 | none | — |
| 3.2 Offline-first | Principle 3; local save path `save_data` `main.rs` L347–355 | Save does not need the network | `03` |

### 4. Post-L1 chunked backup (**SiYuan ideas only — no code copy**)

| Idea | Upstream (pinned) | Orbiter today | Arkitype layer |
| --- | --- | --- | --- |
| Snapshot index | `IndexRepo` / `CreateRepoSnapshot`: https://github.com/siyuan-note/siyuan/blob/b490d02338e40b2e3b48f92120b0db8f63d99c82/kernel/model/repository.go#L1890-L1913 | `export_backup` writes one JSON file the user chooses | `03` after L1 |
| S3 / WebDAV / local providers | Checkout switches on provider: https://github.com/siyuan-note/siyuan/blob/b490d02338e40b2e3b48f92120b0db8f63d99c82/kernel/model/repository.go#L1596-L1607 | none | `03` |
| Repo encryption KDF | https://github.com/siyuan-note/siyuan/blob/b490d02338e40b2e3b48f92120b0db8f63d99c82/kernel/util/kdf.go#L20-L40 | none | `02` L1 |
| AGPL header on kernel | SPDX line: https://github.com/siyuan-note/siyuan/blob/b490d02338e40b2e3b48f92120b0db8f63d99c82/kernel/model/repository.go#L1-L3 | `deny.toml` refuses AGPL | — |

### 5. Light-mode visual reference (**no CSS copy**)

| Idea | Upstream (pinned) | Orbiter today | Arkitype layer |
| --- | --- | --- | --- |
| Daylight theme | https://github.com/siyuan-note/siyuan/blob/b490d02338e40b2e3b48f92120b0db8f63d99c82/app/appearance/themes/daylight/theme.json#L1-L12 · tokens: https://github.com/siyuan-note/siyuan/blob/b490d02338e40b2e3b48f92120b0db8f63d99c82/app/appearance/themes/daylight/theme.css#L1-L23 · appearance MIT: https://github.com/siyuan-note/siyuan/blob/b490d02338e40b2e3b48f92120b0db8f63d99c82/app/appearance/LICENSE | `src/styles.css` is a dark palette; SITE PROFILE `background: "#10171c"` | `00` brand, `04` appearance |

### Joplin synchronizer (**ideas only — no code copy**)

| Idea | Upstream (pinned) | Orbiter today |
| --- | --- | --- |
| Target registry | https://github.com/laurent22/joplin/blob/baab992a9bbc8f62d12356fed5d1c7acf90d66d9/packages/lib/SyncTargetRegistry.ts#L15-L55 | none |
| One synchronizer | https://github.com/laurent22/joplin/blob/baab992a9bbc8f62d12356fed5d1c7acf90d66d9/packages/lib/Synchronizer.ts#L1-L40 | none |
| Base target | https://github.com/laurent22/joplin/blob/baab992a9bbc8f62d12356fed5d1c7acf90d66d9/packages/lib/BaseSyncTarget.ts#L13-L40 | none |

Use these only as evidence that a desktop notes app keeps one sync engine and many
targets. Do not copy class structure, encryption framing, or conflict-note format.

### Remotely Save sync algorithm (Apache-2.0 docs; Orbiter still uses LWW)

https://github.com/remotely-save/remotely-save/blob/34db181af002f8d71ea0a87e7965abc57b294914/docs/sync_algorithm/v3/design.md#L1-L50
describes a five-source bidirectional table (local, remote, history, deletions). Orbiter
does **not** adopt that file-sync algorithm. Per-item LWW + tombstones is the `#6` rule.
The doc is useful as a list of failure modes (deletion protection, mixed client versions).

---

## Side-by-side: where each idea lands in Orbiter

| Subsystem | Current Orbiter files | Arkitype files the PRD must update |
| --- | --- | --- |
| Local store | `src-tauri/src/store.rs`, `paths.rs`, `index.rs` | `02` current schema (file is stale vs rows) |
| Backup / restore | `main.rs` `export_backup`; `Preferences.tsx` Sync; `preference-groups.mjs` | `03` commands, `04` Sync |
| Folder pick | `main.rs` `pick_folder` | `03`, `04` |
| Keychain | `model_clients.rs` `OsKeychain` | `03` |
| HTTP client | `reqwest` + rustls in `Cargo.toml` | `01` add OpenDAL |
| Companion | `service.rs` loopback | `01`, `03` — sync must not widen this |
| Accounts decision | `.knowledge/accounts.sync.md` | `00` constellation |
| CSP | `tauri.conf.json` `connect-src` loopback + GitHub | `01` — keep cloud I/O in Rust |
| Sync engine | none | `01`–`04` intended work |

---

## `.arkitype/` regenerability audit (sync slice)

Test from `.arkitype/README.md`: hand `00`–`04` to a build agent with no checkout and it
rebuilds Orbiter. Audited against `dev` `6ad2a50` on 2026-12-21. **This PR does not edit
those five files.** The next Arkitype pass must.

This audit lists the gaps that would make a rebuild invent or omit sync. The MIT
chat-indexer dossier (PR `#269`) already lists broader `00`–`04` drift; this table does
not repeat every W7 gap.

### `00-arkitype.md`

| Gap | Code / tree | Why regenerability fails |
| --- | --- | --- |
| `constellation.planned` mentions optional sync | `.knowledge/accounts.sync.md` | OK as a pointer; no target list, no `device-id`, no remote layout. |
| SITE PROFILE storage is local sqlite paths only | `paths.rs` | Correct for today's app. Sync landing needs the remote layout recorded as intended. |

### `01-infrastructure.md`

| Gap | Code / tree | Why regenerability fails |
| --- | --- | --- |
| No OpenDAL, no sync crate list | `Cargo.toml` | A rebuild cannot add S3/WebDAV/`fs` from `01`. |
| CSP lists loopback and GitHub | `tauri.conf.json` | Correct if sync stays in Rust. `01` should say that. |
| `rust-version` 1.90 vs OpenDAL 0.60 MSRV 1.95 | crates.io + clone | Must be specified before the crate is added. |

### `02-database.md`

| Gap | Code / tree | Why regenerability fails |
| --- | --- | --- |
| **Current schema is still one JSON row** | `store.rs` L16–44 | Largest break. `#6` landed. |
| `#211` FTS described as future | `index.rs` `items_fts` exists on this pin | Stale. |
| Sync paragraph says optional sync copies the index | true as intent | No `device_id`, no change-file schema, no "do not sync FTS". |
| `per-item-rows` still an open decision | closed in code | Must be closed or rewritten. |

### `03-software.md`

| Gap | Code / tree | Why regenerability fails |
| --- | --- | --- |
| `export_backup` listed; restore is a window file read | `main.rs`, Preferences | Local backup exists; cloud commands do not. |
| Merge rules describe import dedupe, not remote LWW | `store.rs` already does local LWW | Remote merge is unspecified. |
| Companion stays write-oriented in the stale `03` | `service.rs` | Sync must stay off this listener. |

### `04-interface.md`

| Gap | Code / tree | Why regenerability fails |
| --- | --- | --- |
| Preferences Sync note: live counts, last sync, re-sync, backup, restore | `Preferences.tsx` L310–318 | Matches local re-sync. No cloud target, encryption, or provider setup. |
| Appearance is 3D robot only | `styles.css` dark | Light mode is unbuilt; do not invent it from the SiYuan note. |

### What the next Arkitype pass should do (order)

1. Rewrite `02` current schema from `store.rs` + `index.rs`. Close `per-item-rows`.
2. Record `device-id`, change-file layout, and "SQLite/FTS stay local" as intended sync
   design, marked unbuilt.
3. Add OpenDAL to `01` with the MSRV pin and the Rust-side I/O rule.
4. Add SyncBackend commands and merge rules to `03`. Keep the companion on loopback.
5. Extend `04` Sync with the four-step target picker, without removing Backup/Restore.
6. Only then treat this idea queue as the build sequence. Do not regenerate today's app
   as if cloud sync already existed.

Until that pass, `00`–`04` cannot regenerate the app on `dev`, and they cannot specify
BYO-cloud sync.
