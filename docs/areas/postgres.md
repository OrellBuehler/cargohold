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

The work below is written. Migrations and changes to existing tables are an area of their own, [Migrations](migrations.md).

- **Tables:** built from the finished config for every field type, with versions, locales, globals and Payload's own collections. For all 130 of Payload's test configs that Payload itself accepts on Postgres, the planned tables, columns, indexes, enums and foreign keys are identical (`bun crates/storage-check/run.ts schema`). That check does not look into the database. `bun compat/run.ts compare` does. `push` creates what is missing in the database, it does not change existing tables yet.
- **Reads:** one statement per read, which returns whole documents as JSON. `where`, `sort`, `select`, join fields, distinct values, versions and drafts are SQL.
- **Writes:** one statement for simple documents, otherwise the row and its children in one round trip inside a transaction.
- **Check with Payload:** `bun crates/storage-check/run.ts tests <suite>` runs Payload's own operations and tests above this storage. It finds differences before the other areas are ready.
- **Filters of the app:** `.operator_handler(..)` changes or replaces a comparison, as `query.operatorHandlers` does in Payload. `postgres_unaccent()` is there, and `.extension("unaccent")` installs what it needs.
- **Encrypted connections:** `sslmode`, `sslrootcert`, `sslcert`, `sslkey`, `sslnegotiation`, `uselibpqcompat` and `PGSSLMODE` work as in node-postgres, with Mozilla's certificate authorities by default. For `ssl: { rejectUnauthorized: false }` in the app's config, write `sslmode=no-verify` in the URL.
- **Schema name:** `.schema_name("cms")` keeps the tables in a schema of their own. Reads, writes and `drop_database` use it, creating and changing the tables there is still open in [Migrations](migrations.md).
- **Read replicas:** `.read_replica(url)`, once for each. Reads outside a transaction go to the replicas in turn. For two seconds after a write they go to the primary (`.read_replicas_after_write_interval(..)`). When a replica cannot be reached, the primary answers.
- **Missing database:** it is created when the app starts, unless `.create_database(false)` is set.
- **Own tables and columns:** `.after_schema_init(|schema| ..)` changes the tables before they are created, for both of Payload's schema hooks. It adds tables, columns of any type, indexes, unique constraints and checks, and it changes existing columns. Write expressions as Postgres prints them, otherwise development mode sets a default again at every start. Foreign keys over several columns, policies and views belong in a migration.
- **Vectors:** add the column with that hook, such as `ColumnKind::custom("vector(3)")`, and `.extension("vector")`. A JSON field with the same name reads and writes it, `cms.db.execute(..)` searches it.
- **Connections:** idle ones are closed after ten seconds as in node-postgres (`.idle_timeout(..)`). `.transactions(false)` stands for `transactionOptions: false`. For an isolation level, add `options=-c%20default_transaction_isolation%3Dserializable` to the URL.
- **Log of all SQL statements:** start the app with `LOG_LEVEL=trace` instead of `logger: true`.
- **On Cargohold alone:** 247 of the tests of this area pass, listed in `compat/pass/postgres.txt`. Tests that change JavaScript objects while they run, or that need Payload's database library, are listed there with the Rust test that covers them. The largest suite, `joins`, uploads a file before its first test, so it waits for [Files](files.md).
- **Not run on Postgres by Payload:** `compound-index-require-exists` covers MongoDB only. `uuid-v7` needs a separate setting, `crates/db-postgres/tests/ids.rs` checks the same things.
- **Missing:** the message for a value that has to be unique in every language.
- **Known failures:** 16 of 3,339 tests in about 60 of Payload's suites fail in that check. They count Payload's own SQL statements or look into its drizzle objects and sessions, which do not exist here: eight of `database`, five of `access-control`, two of `select` and one of `queues`.

### What differs from Payload on purpose

- A write that needs several statements runs in its own transaction when the request has none. A bulk update is one transaction.
- Committing a transaction in which a statement failed is an error. Postgres saves nothing then, and Payload does not say so.
- Updating a document that does not exist returns nothing. Payload inserts it.
- All operators on one path count. Payload skips the later ones in some cases.
- A value that cannot be stored in the column, such as an unknown option of a select field, matches nothing. Payload answers with a database error.
- `not_in` with `null` in the list matches the documents that have another value. Payload finds none.
- `exists` works on point fields. Payload ignores it.
- A document that is listed twice in a has-many relationship appears once in the join field on the other side. Payload lists it twice.
- Leaving out a field with `select` keeps the other lists of text and numbers inside arrays and blocks. Payload returns them empty.
- Sorting by a field inside an array, a block or a has-many relationship gives full pages. Payload gives fewer documents when several rows belong to one.
- `not_equals`, `not_in` and `not_like` on `relationTo` and `blockType` negate the condition.
- `skip` moves the start of `find`. Payload ignores it on SQL databases.
- New documents get their UUID v7 from the database.
- A certificate needs the name of the server as alternative name and version 3. Node also accepts a name that is only in the subject.

### Left out

- `generateSchemaOutputFile` and `payload.db.drizzle`: they are for Payload's JavaScript database library. `cms.db.execute(..)` runs SQL with parameters.

## Work, in this order

1. Tables, columns, indexes, enums and foreign keys from the finished config, with Payload's names.
2. Reads and writes across the split tables: arrays, blocks, relationships, locales, versions.
3. `where`, `sort` and joins as SQL.
4. Transactions, connection pool, read replicas and bulk work in batches.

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

## Watch out

- Long names are shortened by Payload in a fixed way. Copy the rule exactly, or existing databases break.
- Always bind values as parameters. Never build SQL from user input.
- `uuid` columns are no text for operator handlers, although Payload calls such an `id` a text field.

## Read in Payload

- [`packages/drizzle/src`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/drizzle/src)
- [`packages/db-postgres/src`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/db-postgres/src)
- [`packages/payload/src/database`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/database)
