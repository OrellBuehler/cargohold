# Versions and globals

Adds drafts, version history, globals, trash, document locks, folders and tags.

| | |
| --- | --- |
| Stage | 3 |
| Owns | `crates/versions` |
| Starts after | [Write path](write-path.md), [Read path](read-path.md) |
| Contracts | [1. App definition](../contracts.md#1-app-definition), [2. Documents and queries](../contracts.md#2-documents-and-queries), [3. Storage](../contracts.md#3-storage), [5. Operations](../contracts.md#5-operations) |
| Needed by | [Official plugins](official-plugins.md) |

## State

- **There:** `crates/versions` saves a version on every write, with drafts, autosave, unpublish and the limit per document, reads the latest version of a document, and works out the publish status per language. [Write path](write-path.md) wrote this, because Payload turns versions on for every collection. `src/globals` finds, updates and validates globals, with access rules, all hooks, locks, drafts, a status per language and a saved version per update. [Hooks and Local API](hooks-and-local-api.md) wrote that.
- **Missing:** finding, counting and restoring versions.
- If old versions cannot be deleted, the write fails. Payload logs the error and keeps the write.

## Work, in this order

1. Globals: read, update, access and hooks.
2. Drafts, publish, autosave, version limits and restore.
3. Status per language.
4. Trash and restore.
5. Document locks.
6. Folders and tags. The blank template uses both.

## Done when

- These Payload suites pass, apart from exclusions listed with a reason in the pass list.

| Suite | Integration tests | Browser tests |
| --- | ---: | ---: |
| `versions` | 173 | 148 |
| `globals` | 13 | 0 |
| `trash` | 103 | 43 |
| `locked-documents` | 20 | 49 |
| `hierarchy` | 52 | 61 |
| `folders` | 6 | 3 |
| `tags` | 9 | 4 |

## Watch out

- Scheduled publishing needs the job queue. Agree on the hand-over with [Jobs and services](jobs-and-services.md).

## Read in Payload

- [`packages/payload/src/versions`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/versions)
- [`packages/payload/src/globals`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/globals)
- [`packages/payload/src/locked-documents`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/locked-documents)
- [`packages/payload/src/hierarchy`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/hierarchy)
