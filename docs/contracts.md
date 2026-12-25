# Contracts

These seven interfaces are written first, as Rust types with stubs in `crates/contracts`. Every other area compiles against them. The [Contracts](areas/contracts.md) area settles the exact names and signatures. This page says what each one has to cover.

A later change to a contract is its own small pull request. It updates the types, the stubs and this page together, and it merges before the work that needs it.

## 1. App definition

How an app is written in Rust, and the finished config that comes out.

- **Data:** collections, globals, blocks, localization, admin settings, and every field type of Payload: array, blocks, checkbox, code, collapsible, date, email, group, join, json, number, point, radio, relationship, richText, row, select, slug, tabs, text, textarea, ui, upload.
- **Functions:** access rules, field access, validation, conditions, default values, filter options, endpoints, jobs, and the hooks below. They are async, may be shared between threads, and are called directly.
- **Plugins:** functions from config to config, run in Payload's order.
- **Finished config:** the app after defaults and plugins. It can be written out as data, with a marker in place of each function, so that it can be compared with Payload's.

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

- **Document:** a tree that keeps key order and keeps missing apart from `null`. Numbers and dates print exactly as JavaScript prints them.
- **Query:** `where` with `and`, `or` and the operators `equals`, `not_equals`, `in`, `not_in`, `all`, `exists`, `greater_than`, `greater_than_equal`, `less_than`, `less_than_equal`, `like`, `not_like`, `contains`, `near`, `within`, `intersects`.
- **Shape of the answer:** `select`, `populate`, `depth`, `joins`, `sort`, `limit`, `page`, `locale`, `fallbackLocale`, `draft`.
- **Page of results:** the same fields as Payload's, such as `docs`, `totalDocs` and `hasNextPage`.

Used by read path, write path, storage, REST and GraphQL.

## 3. Storage

One trait that each database implements. It mirrors `BaseDatabaseAdapter` in `packages/payload/src/database/types.ts`.

- **Documents:** `create`, `find`, `findOne`, `findDistinct`, `count`, `updateOne`, `updateMany`, `upsert`, `deleteOne`, `deleteMany`, `copy`, and work in batches.
- **Globals:** create, find, update.
- **Versions:** create, find, count, update, delete and `queryDrafts`, for collections and globals.
- **Jobs and locks:** `updateJobs`, `findDocumentLocks`.
- **Transactions:** begin, commit, roll back. Every method takes an optional transaction.
- **Migrations:** create, run, roll back, reset and status.

It takes documents in the form of contract 2 and knows nothing about access rules or hooks. A stub in memory comes with the contract.

Used by operations, Postgres, SQLite and MongoDB.

## 4. Request context

What an app function receives.

- The user, headers, query, route parameters, locale and fallback locale.
- Which API was called: REST, GraphQL or local.
- The transaction, so that a hook's own writes belong to the same change.
- Shared state that all hooks of one request can read and write, including across calls that a hook makes itself.
- The Local API and the batch loader for related documents.
- Translations and the logger.

The Local API respects access rules unless `override_access` is set, as in Payload 4.

Used by hooks, login, GraphQL, jobs, plugins and the port tool.

## 5. Operations

The one entry point for REST, GraphQL, jobs and the Local API. No API talks to the storage directly.

- **Collections:** create, find, find by ID, find distinct, count, update, update by ID, delete, delete by ID, duplicate, validate, rename file, and find, count and restore versions.
- **Globals:** find, update, validate, and find, count and restore versions.
- **Login:** login, logout, refresh, me, forgot password, reset password, verify email, unlock, first user, access results.
- **Errors:** the types in `packages/payload/src/errors`, each with the same status code, message and data as in Payload.

The order inside an operation is part of the contract: access rule, hooks, validation, storage, hooks, field access on the answer.

Used by all areas that serve requests.

## 6. Panel data

The JSON requests and answers between the admin panel and the server.

- **Start data:** what `getRootLayoutData` returns, which includes the client config, permissions, user, language and theme.
- **Server functions:** `form-state`, `table-state`, `render-document`, `render-document-slots`, `render-field`, `render-list`, `render-tab`, `render-widget`, `get-default-layout`, `get-activity-widget-docs`, `get-upcoming-scheduled-publish`, `schedule-publish`, `copy-data-from-locale`, `slugify`, `switch-language`.
- **Components:** where Payload sends a rendered component, Cargohold sends its name and its properties. A name consists of package and export, because `RichTextField` exists in both `@payloadcms/ui` and `@payloadcms/richtext-lexical`.

Used by both panel areas, rich text and the plugins.

## 7. Server under test

How the test harness runs Cargohold in place of Payload.

- Test apps are Rust ports of the configs in Payload's `test/` folder. They live in `crates/testapps`, one folder for each suite.
- One command that starts a named test app on a given port and database, and says when it is ready.
- A way to call the Local API over HTTP, switched on only in this command.
- A way to empty the database between tests.
- The pass list, `compat/pass/<area>.txt`: one test per line, as the path of the test file and the full test name. `<area>` is the file name of the area's page, for example `postgres.txt`. A list belongs to one database, which is Postgres unless its first line says otherwise. An excluded test is listed with `#` and the reason.

Used by all areas.
