# Postgres

Stores documents in the same tables as Payload, so that both can use one database.

| | |
| --- | --- |
| Stage | 2 |
| Owns | `crates/sql`, shared with SQLite<br>`crates/db-postgres` |
| Starts after | [First slice](first-slice.md) |
| Contracts | [2. Documents and queries](../contracts.md#2-documents-and-queries), [3. Storage](../contracts.md#3-storage) |
| Needed by | [SQLite](sqlite.md), [MongoDB](mongodb.md) |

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
