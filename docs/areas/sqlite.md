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
- It opens files written by Payload, and Payload can open them again, also when both take turns or the process was killed.

What differs from Payload:

- One process at a time can open a database file. Payload allows several.
- The journal is always a write-ahead log. Payload uses a rollback journal unless `wal` is set.
- Turso keeps a small table `__turso_internal_seq_…` next to each table that it creates with `AUTOINCREMENT`, which is off by default.
- A remote libSQL server does not work.

## Done when

- The `database` suite and the suites of the core stage pass on SQLite.

## Watch out

- Turso does not support every SQLite feature yet. List what is missing, and choose a slower query over a missing feature.

## Read in Payload

- [`packages/drizzle/src/sqlite`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/drizzle/src/sqlite)
- [`packages/db-sqlite/src`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/db-sqlite/src)
