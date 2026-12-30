# Contracts

These seven interfaces are Rust types with stubs in [`crates/contracts`](../crates/contracts/README.md), and every other area compiles against them. This page says what each one covers and which decisions stand behind it. The code has the exact signatures.

A later change to a contract is its own small pull request. It updates the types, the stubs and this page together, and it merges before the work that needs it.

## 1. App definition

How an app is written in Rust, and the finished config that comes out.

- **Data:** collections, globals, blocks, localization, admin settings, and every field type of Payload: array, blocks, checkbox, code, collapsible, date, email, group, join, json, number, point, radio, relationship, richText, row, select, slug, tabs, text, textarea, ui, upload.
- **Functions:** access rules, field access, validation, conditions, default values, filter options, endpoints, jobs, and the hooks below. Each takes one struct with all its arguments and owns it. It may be a plain function, an async function or a closure, and return a value or a `Result`. Hooks return the changed data, because documents are not shared mutable objects as in JavaScript. A default value may be nothing, and then the field stays unset.
- **GraphQL:** custom queries and mutations name their types as in a GraphQL schema, and `type_definitions` holds the types that they add. `validation_rules` gets the fields of a query and returns errors, before anything runs.
- **Base access:** access rules for all collections or all globals (`baseAccess`). They limit the rules of each collection and global further.
- **Plugins:** functions from config to config, run in Payload's order. A plugin can keep its options as a Rust value with `typed_options`. Every plugin that runs before it can change them with `config.plugin_options_mut::<McpOptions>()`, as Payload's plugins do through `plugins[slug].options`. What a plugin needs to know about one field, such as a function that changes its value in an export, is in `typed_custom` of the field, the Rust side of `custom`.
- **Upload transformers:** `UploadTransformer`, with a slug, MIME types and up to five functions: `init` changes the config after the plugins, `can_transform` says whether it runs and which saved edits it applies, `transform_file` and `transform_variant` work on an upload, `handle_request` on a requested file. A function that is left out means the same as in Payload. A `FileSource` reads the file only when it is asked to, and keeps what a transformer parsed from it (`keep_parsed`) for the next variant. `marker` holds data by which copies of a transformer find each other, instead of Payload's symbol. Payload lets `transformFile` change `doc._transforms`, here the function returns the new value in `transforms`.
- **File storage:** a `StorageAdapter` in `storage` changes the config once, after the plugins and transformers, as in Payload. What it leaves behind on each upload collection is a `FileStore` in `upload.file_store`, handlers that serve the files, and `UploadInstructions` when browsers may send files straight to the provider. A `FileStore` names the key of a file, saves the files of an upload (`stage`), copies and deletes. `stage` adds each key to `keys` before it writes, so the caller can remove what a failed upload left behind. It returns the data that the provider wants saved with the document. A collection without a `FileStore` keeps its files in `static_dir`. `file_store` and `upload_instructions` are not part of the config as JSON.
- **Metadata of images and videos:** `upload.remove_metadata` says that images and videos are stored without their metadata, such as the place where a photo was taken. It is off by default. Payload has no such setting, so it is not part of the config as JSON.
- **Uploads in parts:** `SegmentedUploads` in `UploadInstructions.segments` starts, signs, lists, finishes and aborts an upload in parts. `reports_size` and `cleans_segments` say whether `stored_size` and `clean_segments` do something, because Payload treats an adapter without them differently.
- **Rich text editor:** the trait `RichTextEditor` checks values, converts them and names the panel's components. `prepare` runs once at startup. It gets the finished config and a function that finishes the fields the editor holds. For each node of a value, the editor names its fields (their data is in `fields` of the node), a document to fill in at `value`, and hooks. The field pipeline then treats these fields like all others, in place.
- **Rich text editor in the panel:** `panel` describes the editor as data: its settings, its features in their order with their client components and props, and the names in `sub_fields` that belong to each feature. A name is the end of a path in Payload's schema map, after `<field>.lexical_internal_feature.`, such as `link.fields`. `translations` returns the editor's own texts in a language. They are merged into the texts of the config.
- **Blocks in Markdown:** `jsx` of a block reads it from a tag in Markdown and writes it back. `import` gets the properties and the text of the tag and returns the fields, `export` does the reverse. A pattern of its own (`JsPattern`, a JavaScript regular expression) can replace the tag, for example for code fences.
- **Finished config:** `SanitizedConfig`, the app after defaults and plugins. It can be written out as data, with `{"$function": true}` in place of each function, so that it can be compared with Payload's. `Config` can also be read from such data, with placeholders for the functions: the comparison feeds Payload's own test configs in this way.

| Level | Hooks |
| --- | --- |
| Collection | `beforeOperation`, `beforeValidate`, `beforeChange`, `afterChange`, `beforeRead`, `afterRead`, `beforeDelete`, `afterDelete`, `afterOperation`, `afterError` |
| Collection with login | `beforeLogin`, `afterLogin`, `afterLogout`, `afterRefresh`, `afterMe`, `afterForgotPassword`, `me`, `refresh` |
| Global | `beforeOperation`, `beforeValidate`, `beforeChange`, `afterChange`, `beforeRead`, `afterRead` |
| Field | `beforeValidate`, `beforeChange`, `afterChange`, `afterRead`, `beforeDuplicate` |
| App | `afterError`, `afterInit` |

Used by all areas and every ported app.

## 2. Documents and queries

The values that move through the system, and the questions asked about them.

- **Document:** a JSON object that keeps key order and keeps missing apart from `null`. Numbers and dates print exactly as JavaScript prints them.
- **Query:** `where` with `and`, `or` and the operators `equals`, `not_equals`, `in`, `not_in`, `all`, `exists`, `greater_than`, `greater_than_equal`, `less_than`, `less_than_equal`, `like`, `not_like`, `contains`, `near`, `within`, `intersects`. `related_access` on a condition holds the read rule of the related collection, for a query nested in a relationship to many. `equals` then ignores related documents that the user cannot read.
- **Shape of the answer:** `select`, `populate`, `depth`, `joins`, `sort`, `limit`, `page`, `locale`, `fallbackLocale`, `draft`.
- **Page of results:** the same fields as Payload's, such as `docs`, `totalDocs` and `hasNextPage`.

Used by read path, write path, storage, REST and GraphQL.

## 3. Storage

The trait `Database`, which each database implements. An app names a `DatabaseAdapter`, which connects and returns it. The trait mirrors `BaseDatabaseAdapter` in `packages/payload/src/database/types.ts`.

- **Documents:** `create`, `find`, `findOne`, `findDistinct`, `count`, `updateOne`, `updateMany`, `upsert`, `deleteOne`, `deleteMany`, `copy`, and work in batches.
- **Globals:** create, find, update.
- **Versions:** create, find, count, update, delete and `queryDrafts`, for collections and globals. The filter, sort and select of `queryDrafts` name the fields of the version, such as `version.title` and `parent`.
- **Jobs and locks:** `updateJobs`, `findDocumentLocks`.
- **Transactions:** begin, commit, roll back, abandon. Every method takes an optional transaction. Committing a transaction that was rolled back before is an error, and so is every other call in it when it belongs to an operation. Abandon is called when the work inside a transaction is dropped before it ends, for example by a time limit in app code. It cannot wait, so an adapter gives up the connection.
- **Migrations:** `migrations()` lists the ones compiled into the app. `execute_script`, `drop_database`, `has_migrations_table` and `push_schema` are what running them needs from a database. Running, rolling back, reset and status are functions in `crates/migrate` that take a `Cms`, because a migration gets a request. Creating one is a method of the `DatabaseAdapter`, because it needs no connection. `predefined_migration` runs one of Payload's own migrations, such as image sizes to variants. A migration file calls it on its request.
- **SQL of the app:** `query` runs one statement with parameters and gives the rows, with values as Payload's database library gives them, and the number of changed rows. An error of the database is the source of the `Error`: `error.database_error()` has its code, constraint, detail and table.
- **Questions:** `Prompt` asks the person at the terminal, for example whether a column was renamed or a step that loses data is fine. Without one, such a step is an error.

It takes documents in the form of contract 2 and knows nothing about access rules or hooks. Each method has a default that answers "not implemented", so a database can add them one by one. `Memory` is a stub that keeps documents in memory.

Used by operations, Postgres, SQLite and MongoDB.

## 4. Request context

`Req`, which every app function receives.

- The user, headers, query, route parameters, locale and fallback locale.
- Which API was called: REST, GraphQL or local.
- The transaction, so that a hook's own writes belong to the same change.
- Work to do after the transaction, such as deleting files. It learns whether the change was saved, rolled back, or whether that is unknown because there was no transaction or it failed to end.
- Whether an access rule is asked about a changed file, in `is_file_transform`.
- The operation, set to `validate` while a document is only validated. Writes through such a request are refused.
- Shared state that all hooks of one request can read and write, including across calls that a hook makes itself.
- The Local API and the batch loader for related documents.
- Translations.

Code logs with the macros of the `tracing` crate, such as `warn!`, and never prints.

The Local API respects access rules unless `override_access` is set, as in Payload 4.

A nested call gets its own request that shares the transaction, the shared state and the loader. Payload changes the outer request instead, so there the locale of a nested call stays set afterwards. Cargohold does not copy that. Only the call that started a transaction ends it.

Used by hooks, login, GraphQL, jobs, plugins and the port tool.

## 5. Operations

The one entry point for REST, GraphQL, jobs and the Local API. No API talks to the storage directly.

- **Collections:** create, find, find by ID, find distinct, count, update, update by ID, delete, delete by ID, duplicate, validate (in one locale, several or all), rename file, and find, count and restore versions.
- **Globals:** find, update, validate, and find, count and restore versions. Find answers nothing instead of an error when `disable_errors` is set.
- **Login:** login, logout, refresh, me, forgot password, reset password, verify email, unlock, first user, access results.
- **Errors:** the types in `packages/payload/src/errors`, each with the same status code, message and data as in Payload.

One trait stands for each area that writes operations: `ReadOperations`, `WriteOperations`, `VersionOperations`, `GlobalOperations`, `AuthOperations` and `JobOperations`. `FieldPipeline` runs the hooks and validation of all fields of a document and is shared by them. `FileOperations` lets versions restore and remove the files of uploads without knowing how they are stored, and turns the reference to an earlier upload that a request sends in place of a file into that file. Until an area has written a method, it answers "not implemented" with status 501.

`FieldPipeline` returns what an operation needs besides the document: the paths that field access refused, and the data as it was for one language before all languages were merged. A `beforeOperation` hook gets the short name of an operation (`read`, `update`, `delete`), an `afterOperation` hook the exact one (`findByID`, `updateByID`, `deleteByID`), as in Payload. Operations pass the exact name to both.

The order inside an operation is part of the contract: access rule, hooks, validation, storage, hooks, field access on the answer.

Used by all areas that serve requests.

## 6. Panel data

The JSON requests and answers between the admin panel and the server. All paths are below the app's API route, `/api` by default.

| Request | Body | Answer |
| --- | --- | --- |
| `GET /panel/layout` | | `Layout`: what `getRootLayoutData` returns, which includes the client config, permissions, user, language and theme, and the app's own providers |
| `POST /panel/page` | `{"segments": ["collections", "posts"], "searchParams": {}}` | `PageAnswer`: `redirect` with a `url`, or `view`. A page that does not exist is a `view` with `"notFound": true` |
| `POST /panel/server-function` | `{"name": "form-state", "args": {}, "locale": "en"}` | What the server function of that name returns |

- **Server functions:** `form-state`, `table-state`, `render-document`, `render-document-slots`, `render-field`, `render-list`, `render-tab`, `render-widget`, `get-default-layout`, `get-activity-widget-docs`, `get-upcoming-scheduled-publish`, `schedule-publish`, `copy-data-from-locale`, `slugify`, `switch-language`. Arguments and answers have the names and shapes of Payload's, except for tables.
- **Start page:** every address below the admin route answers with the `index.html` of `packages/panel`. The server replaces `%ASSETS%` in it by the address of the panel's files, which it serves below `<admin route>/_panel` and which browsers can keep forever, and `%BOOT%` by a `Boot` as JSON in which every `<` is written as `\u003c`. It holds the base path, the routes and the answers of `layout` and `page` for this address, so that the first page needs no further request. A redirect answers with status 307 and a page with `notFound` with 404.
- **Files:** the server asks `Panel::file` for them by their path in the built folder, such as `index.html`, or `app-1a2b.js` for `<admin route>/_panel/app-1a2b.js`. When the browser takes compressed files it asks for the same path with `.br` or `.gz` first.
- **Mounting:** `base_path` and `trailing_slash` of the app definition replace Next.js' options `basePath` and `trailingSlash`. Both API and panel move below the base path.
- **Search parameters** are flat, as in Next.js: `?where[title]=a&tag=1&tag=2` is `{"where[title]": "a", "tag": ["1", "2"]}`.
- **Components:** where Payload sends a rendered component, Cargohold sends an `Element`: `{"$component": "@payloadcms/ui#TextField", "key": null, "props": {}}`. The name consists of package and export, because `RichTextField` exists in both `@payloadcms/ui` and `@payloadcms/richtext-lexical`. Props can contain further elements, also under `children`. A name without `#` is an HTML tag. Text, lists and `null` stay as they are. `Fragment` gives a list a `key`.
- **Missing components:** the server does not know which of the app's components are in the built panel. An element of the app's own that replaces a standard one has that one in `fallback`. The browser shows it when it does not find the component, and names the missing one in its console. Without `fallback` it shows the `children`, so a missing provider does not hide the panel, and otherwise treats the value as absent, so fields and buttons take their standard component.
- **Other values JSON does not have:** `{"$reference": "/components/Logo#Logo"}` is a component itself and not a rendered one. `{"$map": {}}` is a JavaScript `Map`, which Payload uses for `collectionIcons`, `renderedFilters` and `resolvedFilterOptions`.
- **Left out:** the values of `layout`, `page` and a `Table` that are missing, `false` or empty. The panel fills them in. This does not go for documents, which are sent as they are.
- **Data cannot become a component:** in every answer, a key that starts with `$` gets one more `$`, at any depth. Without this, a JSON field with `$component` in it would run code in the browser of whoever opens the document. `Node` does it for every value that is put into it. Requests are sent as they are.
- **Providers:** `providers` of the layout is one element with the app's own providers around `@cargohold/panel#Children`, or nothing.
- **Icons:** `meta.icons` and `meta.openGraph.images` are left out when the app does not set them. The panel then uses its own.
- **Server-only components:** those of Payload that run only on the server keep their markup in the browser package. The server sends `@cargohold/panel#<name in Payload>` with the values that the component computes before it renders. The [readme of the package](../packages/panel/README.md#components-the-server-names) lists them with their props.
- **Data for components:** `load_component_data` of the admin settings gives a component of the app or a plugin a function, by the component's name (`/components/Banner#Banner`). It runs on the server when the component stands around or on a page, gets the request, the collection or global, the document id and the view type, and answers with props or with the address of another page. Payload does this in components that run on the server. Components inside forms and tables, which later requests draw again, do not have it: they get their data from an endpoint. Data for `providers` comes with the layout, so an address of another page has no effect there.
- **Tables:** the browser draws them from the documents. The server sends a `Table`: the columns and what the app defines itself. `customCells` holds for each column either one element, which the browser repeats for every row, or a list with one entry per row. A group with a custom cell is a column of its own and always has an entry, which is empty while the column is hidden. `customLabels` holds the headings, and `documentURLs` the answers of `formatDocURL` by document id. The answer of `table-state` has this as `table` in place of `state` and `Table`.
- **Page view:** the template, the class name, the view type, the route parameters, the visible collections and globals, the client config of this user, and the view itself as an element.

Used by both panel areas, rich text and the plugins.

## 7. Server under test

How the test harness runs Cargohold in place of Payload. Test apps are Rust ports of the configs in Payload's `test/` folder. They live in `crates/testapps`, one module for each suite, and compile to one program.

```sh
cargo build -p cargohold-testapps
cargohold-testapp <app> [--port N] [--dir PATH] [--stop-with-stdin]
cargohold-testapp <app> --cli -- <arguments>
cargohold-testapp --list
```

- **App names** are the path of the config below `test/` without `.ts`, and without a final `/config`: `collections-rest`, `fields/config.foo`. `--list` prints them as a JSON array. An app that is not ported ends the program with exit code 3.
- **Start:** `--port 0`, the default, takes a free port. `--dir` is the base of relative upload folders. `DATABASE_URL` and `PAYLOAD_DATABASE` (`postgres`, `sqlite` or `mongodb`) choose the database. `PAYLOAD_DROP_DATABASE=true` empties it first. Without it, the program starts on the tables it finds and does not change them.
- **Ready:** one line on stdout within 30 seconds, `{"event":"ready","app":"collections-rest","url":"http://127.0.0.1:41233","startupMs":52}`. Logs go to stderr.
- **Stop:** on SIGTERM, or when stdin closes with `--stop-with-stdin`.
- **Command line:** `--cli` runs the app's own command line in the current folder, on the database that is there. It starts no server, prints no ready line and ends with the exit code of the command.

These paths exist only in this program, which listens only on 127.0.0.1.

| Request | Answer |
| --- | --- |
| `POST /__test/call` with `{"target": "payload", "method": "find", "args": {}}` | `{"ok": true, "result": {}}`, or `{"ok": false, "error": {"name", "message", "status", "data", "isPublic"}}` |
| `POST /__test/reset` | Empties all tables, the app's upload folders, the key-value store, jobs and sent email |
| `GET /__test/config` | The finished config as JSON |
| `POST /__test/config` with `{"jobs.deleteJobOnComplete": false}` | 204 after changing these values of the finished config, or 400 for a path the server cannot change |

- **Targets:** `payload` is the Local API, also with `sendEmail`, `jobs.queue`, `jobs.run`, `jobs.runByID`, `jobs.cancel`, `jobs.cancelByID`, `jobs.handleSchedules` and `kv.get`, `kv.set`, `kv.has`, `kv.delete`, `kv.keys`, `kv.clear`. `db` is the storage trait, where `commitTransaction` and `rollbackTransaction` take the bare ID.
- **Request:** `args.req` can hold `transactionID`, `user`, `locale`, `fallbackLocale`, `context`, `query` and `headers`.
- **Config changes:** a key is a path in the finished config, and `{"$undefined": true}` removes the value. A change stays until the next one, also after a reset. The harness sends `cors`, `csrf`, `defaultDepth`, `graphQL.disable`, `jobs.deleteJobOnComplete`, `jobs.processingLease.duration`, `jobs.processingLease.safetyBuffer`, `jobs.shouldAutoRun`, `jobs.shouldAutoSchedule`, `jobs.now`, `localization.fallback`, `serverURL`, `upload.useTempFiles`, `db.allowAdditionalKeys`, `db.allowIDOnCreate` and `db.bulkOperationsSingleTransaction`. Three of them are not in the config, they stand for `_internal_jobSystemGlobals` in Payload's tests: whether crons run jobs, whether they queue scheduled jobs, and the time the job queue sees, in milliseconds or `null` for the real time. The harness looks for changes before each request and five times a second.
- **Values JSON does not have:** `{"$bytes": "<base64>"}` for bytes, `{"$date": "<ISO>"}` for a date object, `{"$number": "NaN"}` (also `Infinity` and `-Infinity`), and `{"$undefined": true}` for a whole argument, a result or an item of a list. Keys with an undefined value are left out.

The pass list is `compat/pass/<area>.txt`: one test per line, as the path of the test file and the full test name. `<area>` is the file name of the area's page, for example `postgres.txt`. A list belongs to one database, which is Postgres unless its first line says otherwise. An excluded test is listed with `#` and the reason.

Used by all areas.
