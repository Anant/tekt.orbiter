# Orbiter SQLite schema

The working copy is one SQLite file in the user's app data. WAL is on. This is the schema
as built, so a person can leave with the file or rebuild the index from it.

Message text is a separate, opt-in layer. Export and restore of the L0 index never read it.
See `.knowledge/content.indexing.md`.

## Tables

### `items`

One saved chat or project.

| Column | Type | Notes |
| --- | --- | --- |
| `id` | TEXT PRIMARY KEY | Import ids are deterministic (`claude-chat-<uuid>`, `chatgpt-<id>`). |
| `type` | TEXT NOT NULL | `chat` or `project`. A bot is a project tagged `bot`. |
| `title` | TEXT NOT NULL | |
| `provider` | TEXT NOT NULL | `claude`, `chatgpt`, `grok`, `gemini`, `copilot`, … |
| `url` | TEXT NOT NULL | Empty is allowed on a project. |
| `folder` | TEXT NOT NULL DEFAULT '' | Local path, projects only. |
| `note` | TEXT NOT NULL DEFAULT '' | The person's own note. |
| `pinned` | INTEGER NOT NULL DEFAULT 0 | |
| `updated` | INTEGER NOT NULL DEFAULT 0 | Epoch milliseconds. |
| `project_id` | TEXT NOT NULL DEFAULT '' | Chat's parent project. Empty when unfiled. |
| `title_edited_by_user` | INTEGER NOT NULL DEFAULT 0 | A later import does not overwrite this title. |
| `missing_since` | INTEGER | Set when a sweep no longer sees the row. |
| `origin` | TEXT NOT NULL DEFAULT '' | `window`, `import`, `migrated`, `restore`. |
| `account_id` | TEXT NOT NULL DEFAULT '' | Opaque provider account key. Empty when the import could not read one. A sweep never deletes a row whose key is empty or belongs to another account. |

Indexes: `provider`, `type`, `project_id`, `updated`, `(provider, account_id)`.

### `item_tags`

| Column | Type |
| --- | --- |
| `item_id` | TEXT NOT NULL |
| `tag` | TEXT NOT NULL |

Primary key `(item_id, tag)`.

### `tombstones`

| Column | Type | Notes |
| --- | --- | --- |
| `id` | TEXT PRIMARY KEY | |
| `deleted_at` | INTEGER NOT NULL | Epoch milliseconds. |
| `reason` | TEXT NOT NULL | `user` or `upstream`. |

### `settings`

| Column | Type |
| --- | --- |
| `key` | TEXT PRIMARY KEY |
| `value` | TEXT NOT NULL |

`storage` is `2` after the move from the old JSON document. Voice and model rows are written
by their own commands.

### `items_fts` and `items_fts_map`

FTS5 over L0: `id` (unindexed), `title`, `url`, `provider`, `note`, `tags`. The map holds
`id` → `fts_rowid`. Search never reads message text.

### `source_browsers`

| Column | Type |
| --- | --- |
| `item_id` | TEXT PRIMARY KEY |
| `name` | TEXT NOT NULL |
| `profile` | TEXT NOT NULL DEFAULT '' |
| `recorded_at` | INTEGER NOT NULL |

### `renames`

Queued provider titles Orbiter Link has not applied yet. See `src-tauri/src/renames.rs`.

### `service` and `paired`

The pairing token and the browsers that hold it. These are not part of an index export.

### Message text (L1, opt-in)

`message_text_providers`, `message_text`, `message_text_purges`, `message_text_fts`.
Off until the person turns a provider on. Left out of backups.

## Workspace document

The window, HTTP and MCP speak JSON assembled from these rows:

```json
{ "items": [Item], "settings": { } }
```

An Orbiter JSON backup adds `format: "orbiter-backup"`, `version` and `exportedAt`. Restore
still accepts the older `{ items, settings }` file.

### Item

`id`, `type`, `title`, `provider`, `url`, `folder`, `note`, `pinned`, `updated`, `projectId`,
`tags`, `accountId`. Optional: `origin`, `titleEditedByUser`, `missingSince`.
