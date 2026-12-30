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

- **Tables:** built from the finished config for every field type, with versions, locales, globals and Payload's own collections. For all 130 of Payload's test configs that Payload itself accepts on Postgres, the planned tables, columns, indexes, enums and foreign keys are identical (`bun crates/storage-check/run.ts schema`). That check does not look into the database. `bun compat/run.ts compare` does.
- **Reads:** one statement per read, which returns whole documents as JSON. `where`, `sort`, `select`, join fields, distinct values, versions and drafts are SQL.
- **Writes:** one statement for simple documents, otherwise the row and its children in one round trip inside a transaction.
- **Check with Payload:** `bun crates/storage-check/run.ts tests <suite>` runs Payload's own operations and tests above this storage. It finds differences before the other areas are ready.
- **Random writes:** `bun crates/storage-check/run.ts writes` makes the same random creates, updates, deletes and versions with Payload's storage and with this one, for the 129 test configs that Payload itself starts on Postgres. It compares every answer and every stored row. They are the same, also with UUIDs, a schema of its own and blocks as JSON (`PAYLOAD_DATABASE`, `STORAGE_CHECK_BLOCKS_AS_JSON`). It takes two minutes.
- **Filters of the app:** `.operator_handler(..)` changes or replaces a comparison, as `query.operatorHandlers` does in Payload. `postgres_unaccent()` is there, and `.extension("unaccent")` installs what it needs.
- **Encrypted connections:** `sslmode`, `sslrootcert`, `sslcert`, `sslkey`, `sslnegotiation`, `uselibpqcompat` and `PGSSLMODE` work as in node-postgres, with Mozilla's certificate authorities by default. For `ssl: { rejectUnauthorized: false }` in the app's config, write `sslmode=no-verify` in the URL.
- **Schema name:** `.schema_name("cms")` keeps the tables in a schema of their own. Reads, writes, `drop_database` and [migrations](migrations.md) use it.
- **Read replicas:** `.read_replica(url)`, once for each. Reads outside a transaction go to the replicas in turn. For two seconds after a write they go to the primary (`.read_replicas_after_write_interval(..)`). When a replica cannot be reached, the primary answers.
- **Missing database:** it is created when the app starts, unless `.create_database(false)` is set.
- **Own tables and columns:** `.after_schema_init(|schema| ..)` changes the tables before they are created, for both of Payload's schema hooks. It adds tables, columns of any type, indexes, unique constraints and checks, and it changes existing columns. Write expressions as Postgres prints them, otherwise development mode sets a default again at every start. Foreign keys over several columns, policies and views belong in a migration.
- **Vectors:** add the column with that hook, such as `ColumnKind::custom("vector(3)")`, and `.extension("vector")`. A JSON field with the same name reads and writes it, `cms.db.query(..)` searches it.
- **SQL of the app:** `cms.db.query(&ctx, Query::new("select .. where id = $1").params([id]))` stands for `payload.db.drizzle.execute(..)` and `payload.db.sessions[id].db.execute(..)`. With the context of a request it runs in the request's transaction. Rows, values, the number of changed rows and errors are like those of node-postgres under Drizzle, so `bigint`, `numeric` and dates are text as Postgres writes it. `error.database_error()` has the code, such as `23505`, the constraint, the detail and the table, also when creating or updating a document fails.
- **Connections:** idle ones are closed after ten seconds as in node-postgres (`.idle_timeout(..)`). `.transactions(false)` stands for `transactionOptions: false`. `.bulk_operations_single_transaction(true)` gives every document of a bulk update or delete a transaction of its own, so one that fails undoes only itself. For an isolation level, add `options=-c%20default_transaction_isolation%3Dserializable` to the URL.
- **Log of all SQL statements:** start the app with `LOG_LEVEL=trace` instead of `logger: true`.
- **On Cargohold alone:** 385 of the 446 tests of this area pass, listed in `compat/pass/postgres.txt`. The other 61 change JavaScript objects while they run, look into Payload's database library or run migrations written in TypeScript. They are listed there and in `compat/pass/migrations.txt`, each with the Rust test that covers it or the reason.
- **Not run on Postgres by Payload:** `compound-index-require-exists` covers MongoDB only. `uuid-v7` needs a separate setting, `crates/db-postgres/tests/ids.rs` checks the same things.
- **Known failures:** 16 of 3,339 tests in about 60 of Payload's suites fail in that check. They count Payload's own SQL statements or look into its drizzle objects and sessions, which do not exist here: eight of `database`, five of `access-control`, two of `select` and one of `queues`.

### What differs from Payload on purpose

- A write that needs several statements runs in its own transaction when the request has none. A bulk update is one transaction.
- Committing a transaction in which a statement failed is an error. Postgres saves nothing then, and Payload does not say so.
- Updating a document that does not exist returns nothing. Payload inserts it.
- All operators on one path count. Payload skips the later ones in some cases.
- A value that cannot be stored in the column, such as an unknown option of a select field or a list of two dates for one date, matches nothing. Payload answers with a database error.
- `not_in` with `null` or an empty date in the list matches the documents that have another value. Payload finds none. So a `filterOptions` that leaves out the document itself with `id: { not_in: [id] }`, as in the website template, also works while the document is new and has no ID. Payload refuses every related document then.
- An update with an empty `createdAt` keeps the time that is stored. Payload answers with a database error, except when nothing else in the row changes.
- The error for an ID that is taken names the field `id`, also when the ID is an empty text. Payload names no field then.
- `exists` works on point fields. Payload ignores it.
- `like` finds nothing on point fields. Payload looks at the stored bytes as hexadecimal digits, so `a` or `1` finds some points by chance.
- `within` and `intersects` refuse a value that is no GeoJSON geometry with status 400. Payload answers with a database error.
- A condition on a field that several block types have, such as `layout.title` or `layout.id`, asks all of them. Payload asks only the first type, and it also finds documents that have such a block in another field.
- `in` and `not_in` work with a single `true` or `false`. Payload ignores them.
- A checkbox is compared with `true`, `false`, 1 and 0. Payload also takes the other words that Postgres knows, such as `f`, `yes` or `off`, and answers with a database error for any other text.
- Conditions inside JSON take any value, also with commas, brackets or quotes, and `in` works there. Payload refuses such values. `like` and `not_like` look for the text as it is, in Payload `.` and `+` have a meaning of their own there, as in a pattern. A zero byte is refused. `near`, `within` and `intersects` inside JSON are refused by both.
- `exists=false` in a URL also works inside JSON. Payload takes the text `false` for true there.
- Conditions on a has-many field inside an array look only into that array. Payload reads a `_` or `%` in a name as "any character", so `related_sections` also finds `relatedXsections`.
- A document that is listed twice in a has-many relationship appears once in the join field on the other side. Payload lists it twice.
- Leaving out a field with `select` keeps the other blocks of a list, the other lists, relationships and translated values inside arrays and blocks, and the rows of arrays inside translated groups. Payload returns them empty or leaves them out.
- `select` of a join field inside a translated group returns it, with `locale=all` in each language. Payload returns an empty group, or with `locale=all` the join field or array directly in the group, also when `select` only leaves out another field.
- `select` of a group or tab, or of an array in it, returns the rows of the array, and the values of a select field with several values in a translated group. Payload returns them empty or leaves them out.
- `select` inside a translated array works the same with `locale=all` as with one language. Payload then also returns the relationships that were not selected, and with `select` of the whole array it returns the relationships and lists in it empty.
- Leaving out a relationship with `select` also leaves out the virtual fields that read from it, such as `posts.title`. Payload still returns them for a relationship to many documents, but only on SQL and only when the virtual field comes before the relationship in the config. To get only the virtual field, select it with `true`.
- `select` of a group with a value such as `1` returns all of it, as for other fields. Payload leaves out its plain fields.
- `sort` of a join field takes several fields with commas between them. Payload ignores such a sort.
- `exists` on a join field over a has-many relationship, and `not_equals` with `null`, look only at that relationship. Payload also counts documents that another relationship of the joined collection points to.
- Text in a JSON or rich text field that would be too large as a number, such as `1e999`, stays text. Payload returns `null`.
- An `id` field inside a group is not stored, as in Payload, and a condition on it is refused. Payload answers with a database error.
- An empty page with `limit: 0` says so. Payload leaves out `limit` when it had to look into other tables, for example for a read rule that asks for a field of a related document.
- Sorting by a field inside an array, a block or a has-many relationship gives full pages. Payload gives fewer documents when several rows belong to one.
- Versions with the same creation time, as after restoring one twice, come newest first. Payload leaves their order to the database, which usually gives the same.
- Sorting works for fields in blocks inside arrays and in translated tabs. Payload ignores such a sort.
- `not_equals`, `not_in` and `not_like` on `relationTo` and `blockType` negate the condition, as on MongoDB. Payload ignores the `not`: `not_equals=text` finds the documents that have a `text` block.
- `exists` on `blockType` finds the documents that have any block in that field, as on MongoDB. Payload answers with status 400, for blocks inside blocks with a database error, or it looks at a field with the same name in another block.
- A translated group keeps a language that has only lists in it, such as a select field with several values. Payload leaves the language out of the answer.
- Blocks with a slug such as `block_4` come back complete. Payload returns them empty.
- A block field set to `null` also removes the relationships inside its blocks. Payload leaves those rows behind.
- A link to a collection that does not exist is left out, as in Payload, but without the empty row that Payload stores for it.
- `updatedAt` changes with every update, also when only rows of arrays, blocks or relationships change. Payload keeps the old time when the row of the document itself has nothing new. Only `$push` and `$remove` on relationships leave the time alone in both.
- A text for a date is stored as Node reads it. An empty text empties the field. Payload gives the text to Postgres, which refuses some that Payload's validation accepts, such as `2024-02` or the text of a JavaScript date, `Tue Mar 01 2022 10:00:00 GMT+0100 (CET)`. A few others it reads differently: it rounds the fourth digit of a second, and `25 December 2026 10:00 GMT+0100` becomes the 29th.
- A field named `_order` in an array or block does not change the position of the row. In Payload it overwrites the position. In both, a condition on it looks at the position.
- `$push` on a has-many relationship adds at the end. Payload may add at the start, when the document also has a relationship to one of several collections.
- `$inc` works on a field named like an SQL word, such as `order`. Payload answers with a database error.
- Setting only fields of the main row returns the whole document. Payload leaves out relationships and translated values when the collection has a point field.
- An update may leave out required fields. Payload answers with a database error, unless all fields of the update are in the main row.
- A job that another server finished between the search and the claim is not claimed again. Payload runs it twice.
- `skip` moves the start of `find`. Payload ignores it on SQL databases.
- New documents get their UUID v7 from the database.
- A certificate needs the name of the server as alternative name and version 3. Node also accepts a name that is only in the subject.

- `query` gives `bytea`, `point` and `circle` as the text that Postgres writes. Payload gives objects. A row without a type, such as `row(1, 2)`, and `aclitem` are errors.
- `query` runs one statement at a time and no `COPY`. For several statements there is `execute_script(..)`.

### Left out

- `generateSchemaOutputFile` and the query builder of `payload.db.drizzle`: they are for Payload's JavaScript database library. `cms.db.query(..)` runs SQL with parameters.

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
