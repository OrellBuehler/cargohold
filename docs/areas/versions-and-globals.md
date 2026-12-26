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
- `src/collections` finds, counts and restores the versions of documents, and `src/globals` those of globals. Rules for reading are taken over for versions as in Payload.
- `src/hierarchy` has what folders, tags and other hierarchies do with documents: paths, checks when a document moves, limits of a folder's collections, and deleting with children. [App definition](app-definition.md) puts these functions into the finished config. For the panel, `load_tree` reads the folder tree of the sidebar and `ancestors` the way to a folder.
- The files of uploads: a version is only found by someone who may read its file, and the URLs of its files say which version they belong to. `crates/files/src/versions.rs` copies the files of a restored version and removes the files of versions that the limit deletes.
- **Missing:** nothing of its own. Of the 389 integration tests, 354 pass. The pass list gives a reason for each of the other 35.
- **Browser tests:** all 145 of `versions` pass, they are in `compat/pass/browser/panel-browser.txt`. Of the other suites, 159 of 161 pass, listed in `compat/pass/browser/versions-and-globals.txt`. `packages/panel/excluded.toml` gives the reason for the two of `locked-documents`.

What versions do differently from Payload:

- `beforeRead` of a global works when one version is found by its ID. Payload loses the content of the version there.
- A virtual field that is selected inside a version is filled in. Payload leaves it empty.
- A `_status` other than `draft` and `published` is an invalid field. With a status per language, Payload passes it to the database, which refuses it with status 500.

What hierarchies do differently from Payload:

- A document above a draft is read as a draft, one above a published document as published. In Payload it depends on the level and on what the request read before.
- If a document has no title in a language, that part is left out of the path in that language. Payload writes `undefined`.
- Paths also work when the title is a number or the ID. Payload fails there and leaves the paths out. If the title is the ID and only paths are selected, Payload leaves out the ID as well.
- After writing a document below several others, its path and those of populated parents have all titles. Payload writes the ID of some of them in place of the title there.
- The ID 0 is a parent that does not exist, also in a field for several folders or tags. Payload ignores it there.
- The parent and the allowed types of a folder are checked like any other relationship and select field: a value that is no ID, a type that does not exist and a type that is listed twice are invalid. Payload adds these fields without their checks, so `validate` finds nothing wrong. It saves a type twice. The other two are status 500 or, where the database takes them, saved: SQLite takes any type and `true` as a parent, MongoDB takes any type in an update. The ID of the parent may be text, such as `"1"`, as in Payload. There this only works as long as the app does not define the field itself.
- If the parents of documents form a circle in the database, the path ends there and deleting one of them deletes all. Payload never answers.
- The parent of a new document has to exist, on databases that count their IDs. In Payload a document can name the ID that it will get itself, and deleting it never ends. For other IDs the answer is 400 instead of 500.
- `hierarchyCacheStats` in the context is not filled in. Each level above the documents found is read once for all of them.

`crates/versions/tests` covers what Payload tests inside JavaScript, by changing the running config or watching the database: `saving.rs` for the limit of versions, the `draft` flag of hooks and failing writes, `locks.rs` for old locks, `hierarchies.rs` for how often ancestors are read.

As in Payload, easy to miss:

- With `select` on the versions of a global, the names below `version` are lost, because the fields are looked up one level too high. By ID it works.
- `count` includes the versions of trashed documents, `find` leaves them out.
- What a `beforeOperation` hook changes is ignored when a version is found by its ID or restored.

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

- Scheduled publishing belongs to [Jobs and services](jobs-and-services.md), its tests are in the suite `versions`.

## Read in Payload

- [`packages/payload/src/versions`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/versions)
- [`packages/payload/src/globals`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/globals)
- [`packages/payload/src/locked-documents`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/locked-documents)
- [`packages/payload/src/hierarchy`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/hierarchy)
