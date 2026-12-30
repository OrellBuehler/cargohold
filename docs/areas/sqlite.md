# SQLite

Stores documents in SQLite with the same tables as Payload.

| | |
| --- | --- |
| Stage | 3 |
| Owns | `crates/db-sqlite` |
| Starts after | [Postgres](postgres.md) |
| Contracts | [2. Documents and queries](../contracts.md#2-documents-and-queries), [3. Storage](../contracts.md#3-storage) |
| Needed by | [Speed and first release](speed-and-release.md) |

## Work, in this order

1. The SQLite dialect on top of `crates/sql`.
2. Turso as the engine, with default features off and `aegis` set to `pure-rust`.
3. Migrations and development mode, on top of `crates/migrate`.
4. A check that a file written by Payload's SQLite adapter opens and works.

## State

- Turso 0.9.0-pre.10 answers 138,000 statements recorded from Payload's suites on SQLite (`database`, `fields`, `joins`, `versions`, `localization`) like SQLite does. The stable 0.8.4 does not: it counts a bound `LIMIT` in a subquery down across rows, and cannot delete from tables with capital letters in their name.
- It opens files written by Payload, and Payload can open them again, also when both take turns or the process was killed. `PAYLOAD_DATABASE=sqlite bun crates/storage-check/run.ts writes` checks this with all test apps: Payload and Cargohold make the same 80 random writes in two files, every answer and every row is the same, then both read Payload's file, Cargohold writes into it, and both read it again. `PAYLOAD_DATABASE=sqlite-uuid` does the same with UUIDs.
- `sqlite("file:./payload.db")` has the options of Payload's `sqliteAdapter`: `id_type`, `auto_increment`, `allow_id_on_create`, `blocks_as_json`, `transactions`, `bulk_operations_single_transaction`, `busy_timeout`, `push`, `migrations`, `migration_dir`, `migrate_on_start`, the three suffixes, `after_schema_init` and `tables_filter`.
- The tables are the same as Payload's in all 127 test apps that can be compared: `PAYLOAD_DATABASE=sqlite bun crates/storage-check/run.ts schema`.
- Development mode and `migrate:create` work. `CARGOHOLD_RANDOM_CASES=500 cargo test -p cargohold-migrate --test sqlite` changes random tables that hold rows, and checks that every row is kept or that nothing changed.
- Payload's predefined migrations for SQLite work: `row-ids`, `sizes-to-variants`, `localize-status` and `blocks-as-json`. Each runs as a whole or not at all, also with `transactions(false)`.
- `cms.db.query(..)` runs the app's own SQL, with `?` or `$1` for parameters, and gives the number of changed rows. Errors keep their code, such as `SQLITE_CONSTRAINT_UNIQUE`, see [Postgres](postgres.md).
- Payload's own operations work on our storage: `PAYLOAD_DATABASE=sqlite bun crates/storage-check/run.ts tests <suite>`. Payload creates the file and its tables there, and our storage does the rest.
- Everything that Payload's suites pass on Postgres also passes on SQLite, see `compat/pass/sqlite.txt`. When an area adds tests to its list, `bun compat/run.ts try <suite> --area sqlite --database sqlite --add` adds them here.

What is missing, because Turso cannot do it:

- **One process at a time can open a database file.** Payload allows several. A command that needs the database, such as `findDocuments` or `migrate`, waits for 10 seconds and then asks to stop the other program. Turso has an experimental mode for several processes, but in that mode it does not lock the file, so any other SQLite program could damage it. We leave it off.
- A remote libSQL server does not work.
- Numbers larger than 1e60 or smaller than 1e-60 can lose their last digit.

What differs from Payload on purpose:

- The journal is always a write-ahead log. Payload uses a rollback journal unless `wal` is set.
- Another write is waited for up to 10 seconds. Payload does not wait unless `busyTimeout` is set, and fails with `SQLITE_BUSY`.
- An operation with several statements is saved as a whole or not at all, also with `transactions(false)`, the default. In Payload a crash or an error, such as a relationship to a document that does not exist, can leave half a document.
- A migration script runs as a whole or not at all. It is refused when it would leave references to missing documents.
- `localize-status` keeps each published document online, like our version for Postgres. In Payload it becomes a draft when it has a newer draft.
- Changed tables are rebuilt where drizzle-kit writes SQL that fails or loses data: a new column that cannot be added in place, a deleted column with an index, a new reference with `on delete`. Foreign keys are switched off while a table is rebuilt, so no referring rows are deleted.
- Numbers keep all their digits. Payload cuts those in arrays, blocks and translations to 15 digits when it reads them.
- A filter can have any number of conditions. SQLite stops at 1,000.
- A number, `true` or `false` in a text field is stored as `5` or `true`. Payload stores `5.0` and `1.0`, because its driver sends every number as a decimal.
- An unknown `_status` and a `createdAt` that is no date are refused, like on Postgres. Payload stores them.
- A checkbox is compared with `true`, `false`, 1 and 0, also in lists. Payload takes every other text for true, also `0` in a URL and the `false` in `in=true,false`.
- `not_like` on numbers and relationships means `not_equals`, like on Postgres. Payload compares `2` with `2.0`, so it finds every document that has a value.
- `contains` on a relationship to one document means `equals`, like on Postgres. Payload looks for the text `1` in the ID, so `contains=1` also finds 10.
- `select` returns points. Payload leaves them out.
- A number is not less or greater than a list. Payload compares it with the text of the list, which is greater than every number.
- With `locale=all`, a list or the fields of a group in place of an object with languages are left out. Payload stores the places in the list and the names of the fields as languages.
- A list or an object in a text field is stored as JSON. Payload answers with an error, because its driver refuses them.
- Turso keeps a small table `__turso_internal_seq_…` next to each table that it creates with `AUTOINCREMENT`, which is off by default.

## Done when

- The `database` suite and the suites of the core stage pass on SQLite.

## Watch out

- Turso does not support every SQLite feature yet. List what is missing, and choose a slower query over a missing feature.

## Read in Payload

- [`packages/drizzle/src/sqlite`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/drizzle/src/sqlite)
- [`packages/db-sqlite/src`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/db-sqlite/src)
