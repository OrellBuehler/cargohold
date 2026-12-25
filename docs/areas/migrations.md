# Migrations

Changes the tables of an existing database, with migrations or directly in development mode.

| | |
| --- | --- |
| Stage | 2 |
| Owns | `crates/migrate`<br>`crates/db-postgres/src/schema.rs`. The rest of that crate belongs to [Postgres](postgres.md) |
| Starts after | [Postgres](postgres.md), step 1: the wanted tables, `Schema` in `crates/sql/src/schema.rs` |
| Contracts | [3. Storage](../contracts.md#3-storage) |
| Needed by | [App definition](app-definition.md) for the command `migrate`, [SQLite](sqlite.md), [Port tool](port-tool.md) |

## State

Steps 1 to 3 are written in `crates/migrate`:

- `Snapshot::of` writes the wanted tables in drizzle-kit's snapshot format, `Snapshot::from_json` reads the files of an existing app (versions 5 to 7). `changes` compares two snapshots, `sql` writes the statements.
- `create` writes `<time>_<name>.json` (the snapshot), `<time>_<name>.rs` with the functions `up` and `down`, and `mod.rs` with the list of all migrations. The app passes that list on with `.migrations(migrations::all())`.
- `migrate`, `migrate_down`, `migrate_refresh`, `migrate_reset`, `migrate_fresh` and `migrate_status` take a `Cms`. They keep their rows in `payload_migrations` like Payload, so an existing database knows which of its migrations ran.
- `push` reads the tables of the database, compares them with the wanted ones and changes them. It runs when an app starts with `Start::Development`.

Checks against drizzle-kit, after `bun compat/run.ts services`:

```sh
bun crates/migrate/check/run.ts changes 3000    # random changes between two snapshots
bun crates/migrate/check/run.ts configs         # the same from the tables of Payload's test configs
bun crates/migrate/check/run.ts push 200        # random changes to a real database
bun crates/migrate/check/run.ts push-configs    # the same from the tables of Payload's test configs, 5 minutes
bun crates/migrate/check/run.ts fixture         # writes the cases of cargo test -p cargohold-migrate
```

`crates/storage-check` saves the tables of Payload's test configs.

### Differences from Payload

Where a question is needed and there is no terminal, nothing is changed and the app does not start. That covers lost data and tables, columns or types that may have been renamed.

| Payload | Cargohold |
| --- | --- |
| Changes a renamed column with a new type only in name. In a migration the snapshot then no longer fits the database | Changes the type, default and `NOT NULL` as well |
| Names over 63 bytes, which Postgres cuts off, look changed at every start in development. Columns with such a name are dropped and added again | Compares the names as Postgres stores them |
| In development, drops views, sequences, policies and row level security without a question | Asks first |
| In development, tries to drop tables of extensions such as PostGIS, unless the extension is listed | Leaves everything of an extension alone |
| In development, sets defaults of numbers, JSON, dates and points again at every start | Only when they differ |
| In development, runs statement by statement, so an error leaves half of them | All or nothing, apart from new values of an enum, which come first |
| Asks whether to empty a table before it gets a unique constraint | Not asked, because Payload's tables have unique indexes instead |
| `migrate:refresh` and `migrate:reset` roll back the oldest migration first, which fails with more than one | Newest first |
| `migrate:refresh` saves no batch, so `migrate:down` finds nothing afterwards | Saves batch 1 |
| Rolls back until it meets a migration without a file | Looks for all files first |
| Names in SQL are not escaped | Escaped |

Roles, and policies that do not belong to a table, are ignored.

## Work, in this order

1. Compare the wanted tables with a stored snapshot, in the snapshot format of Payload (drizzle-kit, JSON files).
2. Create, run, roll back, reset and status, with Payload's table `payload_migrations`. The migrations and the database of an existing Payload app keep working.
3. Development mode: compare with the tables in the database and change them.
4. Payload's predefined migrations: publish status per language, image sizes to variants, row IDs, and relationships from version 2 to 3.

## Done when

- The SQL for a change equals the one drizzle-kit writes for the same two snapshots.
- These Payload suites pass, apart from exclusions listed with a reason in the pass list.

| Suite | Integration tests | Browser tests |
| --- | ---: | ---: |
| `migrations-cli` | 0 | 0 |
| `drizzle-kit-runtime` | 0 | 0 |

Both suites hold only a config. The tests of migrations are in `database`, `localization` and `sizes-to-variants`, whose areas keep the rest of those suites.

## Watch out

- A step that loses data, such as dropping a column, asks first as in Payload. Without a terminal it is refused.
- The command line itself belongs to [App definition](app-definition.md).

## Read in Payload

- [`packages/drizzle/src`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/drizzle/src): `migrate*.ts`, `utilities/buildCreateMigration.ts`, `utilities/pushDevSchema.ts`, `migrations` and `postgres/predefinedMigrations`
- [`packages/payload/src/database/migrations`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/database/migrations)
- [`packages/payload/src/cli/commands/migrate`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/cli/commands/migrate)
