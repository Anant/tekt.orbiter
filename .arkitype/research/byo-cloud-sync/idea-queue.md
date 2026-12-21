# Idea queue — BYO-cloud sync and backup

Prioritized adoptable ideas for Orbiter. Each item names the upstream pin, the Orbiter
landing site, and the principle that constrains it. Permalinks and line ranges live in
[code-map.md](code-map.md).

Phase 2 sync is L0 only (titles, names, URLs, notes, tags). Anything that stores or
returns message text waits for v0.6 opt-in L1/L2, and those copies are encrypted on the
client before they leave the machine (principle 2, `#229`).

Local-only stays a complete product. Sync is a copy to storage the user owns.

---

## 1. Core architecture (Adopt)

### 1.1 One Rust `SyncBackend` trait backed by Apache OpenDAL

- **From:** OpenDAL `Operator` (`read`, `write`, `list`, `stat`, `delete`) and service
  features `services-fs`, `services-s3`, `services-webdav`, `services-gdrive`,
  `services-onedrive`. Apache-2.0, pin `1d5ba4cb041a0e03a2ee1cf6bd4d52bf8e6953bd`.
- **Adopt:** a single trait in `src-tauri` with methods the engine needs (`list`, `get`,
  `put_immutable`, `delete` only for compaction the user asked for). OpenDAL is the only
  storage client. Tests use OpenDAL `memory` or a temp `fs` root.
- **MSRV:** this clone is OpenDAL `0.60.0` and wants Rust 1.95. Orbiter declares
  `rust-version = "1.90"`. Pin a release whose MSRV is ≤ 1.90 (crates.io `0.57.0` is
  1.85) or raise Orbiter's MSRV in the same change.
- **Do not adopt:** OpenDAL bindings (C, Python, …); enabling every service feature;
  talking to the cloud from the webview.

### 1.2 Immutable per-device change files

- **From:** the multi-writer failure of a single shared document (`#73`'s `index.json`
  last-write-wins; Joplin/SiYuan both keep a remote object store rather than one live
  database file — ideas only for those two). Super Productivity's file-based providers
  write sync files rather than sharing a SQLite handle.
- **Adopt:** layout

  ```text
  orbiter/<vault>/manifest.json
  orbiter/<vault>/devices/<device-id>/<seq>-<utc>.json
  ```

  A device writes only under its own `device-id`. Other devices list and read. No two
  computers write the same file. `#54` still owns the published naming convention; this
  is the proposal.
- **Do not adopt:** two machines rewriting one `index.json`; putting `orbit.sqlite` or
  WAL files on the remote; using the hostname as `device-id`.

### 1.3 Local SQLite stays a derived working copy

- **From:** Orbiter `store.rs` already merges the window and the companion by `updated`
  and tombstones (`#6`). `#231` asks for versioned records, tombstones, and defined
  conflict handling.
- **Adopt:** pull lists remote change files newer than the local cursor, applies LWW on
  `items.updated`, lets a newer tombstone win, then rebuilds `items_fts` locally. Push
  writes a new immutable change file of rows this device changed since the last
  successful push. Find always reads SQLite.
- **Conflict UI:** if the same id was edited on two devices with equal `updated`, keep
  both payloads in a named conflict record and ask; do not silently drop one
  (principle 6). Equal timestamps should be rare if `updated` is epoch ms and writers
  bump it.
- **Do not adopt:** CRDTs (`cr-sqlite`, Automerge) — already ruled out in `#6`. Do not
  adopt `#73`'s "person chooses Push first / Overwrite" as the live multi-device rule;
  that rule belongs only to a one-shot snapshot tool.

### 1.4 Versioned L0 change-file schema

- **From:** `#73` schema version + content hash; `#231` versioned format so L1/L2 can
  land later.
- **Adopt:** each change file carries `schemaVersion`, `deviceId`, `writtenAt`,
  `contentHash`, `items[]`, `tombstones[]`. Unknown `schemaVersion` is refused by name.
  Payload is L0 only. Tags travel with the item.
- **Do not adopt:** message bodies, cookies, pairing tokens, OAuth tokens, or keychain
  secrets in any remote object.

### 1.5 Credentials in the OS keychain

- **From:** `#73`; Orbiter already stores model keys in `keyring` (`model_clients.rs`).
- **Adopt:** bucket keys, WebDAV passwords, Drive/OneDrive refresh tokens: keychain
  only. Settings may store bucket name, region, prefix, folder path, and provider id.
- **Do not adopt:** secrets in `settings` JSON, in a change file, or in the environment
  as the primary store (principle 1's key rule is the same shape).

---

## 2. Rollout sequence (Adopt in order)

### 2.1 Step 1 — Synced folder (`#60`)

- **From:** Joplin `SyncTargetFilesystem` (ideas only); Super Productivity local-file
  provider; OpenDAL `fs` with `atomic_write_dir`.
- **Adopt:** user picks an existing OneDrive, iCloud Drive, Google Drive, or Dropbox
  folder. OpenDAL `fs` reads and writes `orbiter/<vault>/…` inside it. Zero OAuth.
  Works on macOS, Windows, and Linux immediately. Reuse `pick_folder`.
- **UI:** say that the desktop sync app is what moves the files, and that the other
  computer must use the same folder.
- **Do not adopt:** watching the whole home directory; writing into the cloud app's
  private database; requiring an Orbiter account.

### 2.2 Step 2 — Native S3 / R2 / WebDAV (`#52`, `#73`)

- **From:** OpenDAL `S3Config` (endpoint comments already name Cloudflare R2) and
  `WebdavConfig`; Remotely Save `src/fsS3.ts`, `src/fsWebdav.ts`, and
  `docs/remote_services/s3_cloudflare_r2/`, `s3_backblaze_b2/`, `s3_general/`,
  `webdav_*`.
- **Adopt:** native clients via OpenDAL. Per-provider setup guides in Orbiter's own
  words, numbered, with a connectivity check that names the HTTP or permission failure
  (Remotely Save's R2 guide already warns that `HeadBucket` can fail while list/put
  works — the check should use a prefix list, not a bucket-head the key cannot do).
- **`#73` vs live sync:** if `#73` is built first as a one-file snapshot, it must not
  become the live multi-device format. Prefer implementing Step 2 on the per-device
  layout and treating `#73` as satisfied by that engine.
- **Do not adopt:** Anant-mediated presigned URLs in this step (`#73` out of scope);
  requiring `#52`'s fuller isolation model before any S3 write works.

### 2.3 Step 3 — Direct Google Drive and OneDrive OAuth

- **From:** Google Drive API scopes page (2026-09-03): `drive.file` is non-sensitive;
  `drive` is restricted. Remotely Save Drive caveat (Apache-2.0 docs) records the same
  `drive.file` choice. Remotely Save `src/fsOnedrive.ts` scopes
  `User.Read`, `Files.ReadWrite.AppFolder`, `offline_access`. Microsoft App Folder docs:
  `Files.ReadWrite.AppFolder` → `/drive/special/approot` (`/Apps/Orbiter`).
- **Adopt:** for Linux or users without desktop sync apps. PKCE, loopback redirect,
  tokens in the keychain. OpenDAL `gdrive` with **`scope` set to `drive.file`**
  (override the crate default `drive`). OpenDAL `onedrive` rooted at the App Folder.
- **Consent:** separate from identity sign-in (`#230`, principle 8). Sign in with Google
  is not consent to Drive.
- **Do not adopt:** `https://www.googleapis.com/auth/drive` or `drive.readonly`;
  OneDrive `Files.ReadWrite` over the whole drive; Remotely Save `pro/` Drive or
  full-OneDrive clients; a client secret baked into the desktop app.

### 2.4 Step 4 — Hosted Orbiter Cloud (`#59`)

- **From:** `#59`; `#229` (managed bucket is optional, never mandatory).
- **Adopt:** a managed S3/R2 bucket that speaks the same `SyncBackend` and the same
  change-file layout. Client-side encryption stays available. Local-only still works
  with the account unused.
- **Do not adopt:** making hosted cloud the default; gating Find or save on sign-in;
  a second sync engine for the hosted path.

---

## 3. Optional E2EE and offline-first patterns (Adopt / Backlog)

### 3.1 Optional password-based encryption before upload

- **From:** Super Productivity `packages/sync-core/src/encryption.ts` (MIT): Argon2id +
  AES-GCM, random IV, versioned wire format. Remotely Save `src/encryptRClone.ts` and
  `docs/encryption/rclone.md` (Apache-2.0 core): rclone-crypt compatible, **base64**
  filename encoding (official rclone defaults to base32).
- **Adopt (optional, default off):** encrypt change-file bytes on the client before
  `put`. Password never leaves the machine except as a derived key in memory; persist
  the password in the OS keychain if the user asks to remember it. A missing password
  on a second device fails loudly.
- **rclone-crypt:** compatibility is useful so a user can inspect a vault with rclone
  without Orbiter. If Orbiter implements crypt, document the filename encoding. Do not
  bundle the rclone binary to get that compatibility.
- **L0 vs L1:** L0 encryption is optional. L1/L2 copies are encrypted whenever they
  sync (`#229`), even if L0 sync is plaintext.
- **Backlog detail:** password change must sync first, then re-upload (Super
  Productivity `file-based-encryption.service.ts` does this so peer edits are not
  overwritten).
- **Do not adopt:** a vendor-side key that can read the remote; indexing ciphertext;
  Super Productivity's session-stable salt without a written Orbiter crypto review.

### 3.2 Offline-first

- **From:** principle 3; Super Productivity and Remotely Save both keep a local vault
  and sync when the remote is reachable.
- **Adopt:** every local save succeeds with the network down. Sync is a later pass.
  A failed sync leaves the local index intact and names the error.
- **Do not adopt:** blocking save on a remote write; treating offline as a degraded
  product.

---

## 4. Full-chat encrypted chunked S3 backup and restore (Backlog — post-L1)

- **From:** SiYuan `kernel/model/repository.go` (AGPL-3.0, **ideas only — no code
  copied**): `IndexRepo` / `CreateRepoSnapshot`, providers S3 / WebDAV / local,
  download of index then chunks, restore of a named snapshot. SiYuan encrypts repo
  objects; `kernel/util/kdf.go` is Argon2id + AES-256-GCM. Study the shape, do not
  copy the Go.
- **Backlog:** after L1 lands and the user has opted in per provider, write encrypted
  chunked snapshots of full chat transcripts to a **separate** prefix
  (`orbiter/<vault>/backups/l1/`), restore on demand. Not live L0 sync. Not mixed into
  `devices/<device-id>/` change files.
- **Gate:** L1 consent per provider (principle 2); client-side encryption (`#229`);
  restore is an explicit user action (principle 5).
- **Do not adopt yet:** any L1 upload; SiYuan's paid-user gate; SiYuan cloud as a
  required service.

---

## 5. UI note (Backlog)

- **From:** SiYuan `app/appearance/themes/daylight/` (theme.json `"modes": ["light"]`;
  `theme.css` light tokens). Root SiYuan licence is AGPL-3.0; `app/appearance/LICENSE`
  is MIT. This dossier still asks for a **visual reference only**, no CSS copy, unless
  a later pass copies MIT appearance files and adds the notice.
- **Backlog:** Orbiter today is a dark palette (`src/styles.css`, SITE PROFILE
  `background: "#10171c"`). SiYuan's daylight theme is a reference for a later light
  mode: light surface, dark text, restrained accent. Not part of the sync engine.
- **Do not adopt:** shipping SiYuan's theme files in this sync work.

---

## 6. Explicit skip for live sync

| Item | Why it stays out |
| --- | --- |
| Bundling `rclone` (~85 MB sidecar) | Wrong shape for a desktop companion. OpenDAL covers S3, WebDAV, Drive, OneDrive, and `fs`. rclone-crypt *format* compatibility can be implemented without the binary. |
| Litestream | Single-writer SQLite backup to S3. Two Orbiter computers are two writers. Restoring a live SQLite file would also ship FTS and local-only tables. |
| Syncthing | Separate app, no cloud API, another daemon. Step 1 already covers "a folder the user syncs". |
| CRDTs (`cr-sqlite`, Automerge) | Ruled out in `#6`. LWW on `updated` plus tombstones is enough. |
| Syncing live `orbit.sqlite` / WAL / `items_fts` | Working copy stays local. FTS is rebuilt. |
| Google restricted Drive scopes (`drive`, `drive.readonly`, metadata scopes) | CASA / restricted-scope verification. Use `drive.file`. |
| Remotely Save `pro/` | PolyForm Strict 1.0.0. Includes Google Drive and full OneDrive clients. |
| Remotely Save branding | CC BY-SA 4.0. |
| Joplin / SiYuan source | AGPL-3.0. Ideas only. Joplin Server is a Personal Use licence. |
| Copying `#73` last-write-wins `index.json` as the live format | Two devices would write the same object. |
| Widening the companion beyond loopback | Principle 4. |
| Identity OAuth that also requests Drive/Files | `#230` / `#229`: data scopes are a later, separate consent. |

---

## Suggested build order after the PRD (not issues yet)

1. Arkitype `00`–`04` regenerability pass (see the audit in `code-map.md`) — no product
   behaviour change. Record sync as intended, unbuilt.
2. `device-id` in `settings`; `SyncBackend` + OpenDAL `fs` + per-device change files;
   merge into `store.rs`. Step 1 (`#60`).
3. OpenDAL `s3` + `webdav`, keychain credentials, per-provider setup guides. Step 2
   (`#52`, `#73`).
4. Optional password encryption before upload; rclone-crypt compatibility decision.
5. Drive `drive.file` and OneDrive App Folder OAuth. Step 3.
6. Hosted Orbiter Cloud on the same engine. Step 4 (`#59`).
7. `#53` ledger and `#54` published naming convention, once a remote exists.
8. Post-L1 encrypted chunked backup/restore (SiYuan ideas only).
9. Light-mode polish (SiYuan daylight as visual reference only).
