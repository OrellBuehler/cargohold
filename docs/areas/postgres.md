# Postgres

Stores documents in the same tables as Payload, so that both can use one database.

| | |
| --- | --- |
| Stage | 2 |
| Owns | `crates/sql`, shared with SQLite<br>`crates/db-postgres`<br>`crates/storage-check`, compares a storage with Payload |
| Starts after | [First slice](first-slice.md) |
| Contracts | [2. Documents and queries](../contracts.md#2-documents-and-queries), [3. Storage](../contracts.md#3-storage) |
| Needed by | [SQLite](sqlite.md), [MongoDB](mongodb.md) |

## State

Steps 1 to 4 of the work below are written. Migrations and changes to existing tables are missing.

- **Tables:** built from the finished config for every field type, with versions, locales, globals and Payload's own collections. For all 130 of Payload's test configs that Payload itself accepts on Postgres, the tables, columns, indexes, enums and foreign keys are identical (`bun crates/storage-check/run.ts schema`). `push` creates what is missing in the database, it does not change existing tables yet.
- **Reads:** one statement per read, which returns whole documents as JSON. `where`, `sort`, `select`, join fields, distinct values, versions and drafts are SQL.
- **Writes:** one statement for simple documents, otherwise the row and its children in one round trip inside a transaction.
- **Check with Payload:** `bun crates/storage-check/run.ts tests <suite>` runs Payload's own operations and tests above this storage. It finds differences before the other areas are ready.
- **Missing:** migrations, changes to existing tables, a custom schema name, read replicas, extensions and operator handlers such as `postgresUnaccent`, TLS, the message for a value that has to be unique in every language, and the key-value store in `payload_kv`.
- **Known failures**, from `sort`, `joins`, `select`, `query` and `localization` in that check: two tests of `select` count Payload's own SQL statements, and four of `joins` need operator handlers. The suite `database` is not checked yet.

### What differs from Payload on purpose

- A write that needs several statements runs in its own transaction when the request has none. A bulk update is one transaction.
- Updating a document that does not exist returns nothing. Payload inserts it.
- All operators on one path count. Payload skips the later ones in some cases.
- A value that cannot be stored in the column, such as text for a number, matches nothing. Payload answers with a database error or treats it as empty.
- `not_equals`, `not_in` and `not_like` on `relationTo` and `blockType` negate the condition.
- `skip` moves the start of `find`. Payload ignores it on SQL databases.
- New documents get their UUID v7 from the database.

## Work, in this order

1. Tables, columns, indexes, enums and foreign keys from the finished config, with Payload's names.
2. Reads and writes across the split tables: arrays, blocks, relationships, locales, versions.
3. `where`, `sort` and joins as SQL.
4. Transactions, connection pool, read replicas and bulk work in batches.
5. Migrations: create, run, roll back and status, using Payload's `payload_migrations` table.
6. Development mode that changes the tables directly, as Payload does.

## Done when

- For every ported test app, a dump of the empty database equals the one Payload creates.
- These Payload suites pass, apart from exclusions listed with a reason in the pass list.

| Suite | Integration tests | Browser tests |
| --- | ---: | ---: |
| `database` | 356 | 0 |
| `joins` | 178 | 36 |
| `joins-polymorphic-memberships` | 13 | 0 |
| `uuid-v7` | 6 | 0 |
| `compound-index-require-exists` | 19 | 0 |
| `migrations-cli` | 0 | 0 |
| `drizzle-kit-runtime` | 0 | 0 |

## Watch out

- This is the largest storage area. It can split in two: tables with migrations, and queries.
- Long names are shortened by Payload in a fixed way. Copy the rule exactly, or existing databases break.
- Always bind values as parameters. Never build SQL from user input.

## Read in Payload

- [`packages/drizzle/src`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/drizzle/src)
- [`packages/db-postgres/src`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/db-postgres/src)
- [`packages/payload/src/database`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/database)
