# Migrations

Changes the tables of an existing database, with migrations or directly in development mode.

| | |
| --- | --- |
| Stage | 2 |
| Owns | `crates/migrate` |
| Starts after | [Postgres](postgres.md), step 1: the wanted tables, `Schema` in `crates/sql/src/schema.rs` |
| Contracts | [3. Storage](../contracts.md#3-storage) |
| Needed by | [App definition](app-definition.md) for the command `migrate`, [SQLite](sqlite.md), [Port tool](port-tool.md) |

## State

All steps are written in `crates/migrate`, for Postgres:

- `Snapshot::of` writes the wanted tables in drizzle-kit's snapshot format, `Snapshot::from_json` reads the files of an existing app (versions 5 to 7). `changes` compares two snapshots, `sql` writes the statements.
- `create` writes `<time>_<name>.json` (the snapshot), `<time>_<name>.rs` with the functions `up` and `down`, and `mod.rs` with the list of all migrations. The app passes that list on with `.migrations(migrations::all())`.
- `migrate`, `migrate_down`, `migrate_refresh`, `migrate_reset`, `migrate_fresh` and `migrate_status` take a `Cms`. They keep their rows in `payload_migrations` like Payload, so an existing database knows which of its migrations ran.
- `push` reads the tables of the database, compares them with the wanted ones and changes them. It runs when an app starts with `Start::Development`.
- `create` with `file` writes one of Payload's predefined migrations: `row-ids`, `sizes-to-variants`, `localize-status`, `relationships-v2-v3` and `blocks-as-json`, by that name or as `@payloadcms/db-postgres/<name>`. The migration then calls `req.predefined_migration(...)`. `relationships-v2-v3` is plain SQL.

Checks against drizzle-kit, after `bun compat/run.ts services`:

```sh
bun crates/migrate/check/run.ts changes 3000    # random changes between two snapshots
bun crates/migrate/check/run.ts configs         # the same from the tables of Payload's test configs
bun crates/migrate/check/run.ts push 200        # random changes to a real database
bun crates/migrate/check/run.ts push-configs    # the same from the tables of Payload's test configs, 5 minutes
bun crates/migrate/check/run.ts row-ids         # the plans for row IDs, against Payload's
bun crates/migrate/check/run.ts version-3       # brings the database of Payload's own version 3 app up to date
bun crates/migrate/check/run.ts fixture         # writes the cases of cargo test -p cargohold-migrate
```

`bun crates/storage-check/run.ts schema` saves the tables of Payload's test configs. With `PAYLOAD_DATABASE=postgres-custom-schema` in front of it, the checks use tables in a schema of their own.

### Differences from Payload

Where a question is needed and there is no terminal, nothing is changed and the app does not start. That covers lost data and tables, columns or types that may have been renamed.

| Payload | Cargohold |
| --- | --- |
| Changes a renamed column with a new type only in name. In a migration the snapshot then no longer fits the database | Changes the type, default and `NOT NULL` as well |
| When a column gets or loses an identity, leaves out all changes of `NOT NULL` in that table | Writes them |
| Names over 63 bytes, which Postgres cuts off, look changed at every start in development. Columns with such a name are dropped and added again | Compares the names as Postgres stores them |
| In development, drops views, sequences, policies and row level security without a question | Asks first |
| In development, tries to drop tables of extensions such as PostGIS, unless the extension is listed | Leaves everything of an extension alone |
| In development, sets defaults of numbers, JSON, dates and points again at every start | Only when they differ |
| In development, runs statement by statement, so an error leaves half of them | All or nothing up to 100 statements, apart from new values of an enum, which come first. A larger change is saved 100 statements at a time, and the next start continues where it stopped |
| In development with `schemaName`, tries to drop the ID sequences of tables with capital letters | Leaves them alone |
| With `schemaName`, fails if the schema is missing in an existing database | Creates it when it connects, unless `.create_database(false)` is set |
| Asks whether to empty a table before it gets a unique constraint | Not asked, because Payload's tables have unique indexes instead |
| `migrate:refresh` and `migrate:reset` roll back the oldest migration first, which fails with more than one | Newest first |
| `migrate:refresh` saves no batch, so `migrate:down` finds nothing afterwards | Saves batch 1 |
| Rolls back until it meets a migration without a file | Looks for all files first |
| Names in SQL are not escaped | Escaped |

Predefined migrations:

| Payload | Cargohold |
| --- | --- |
| `--file` takes any TypeScript file or package | Only the names above. An unknown name is an error |
| `localize-status` writes no snapshot, so the next migration contains its changes again | Writes one |
| `localize-status` gives a document the status of its newest version. A published document with a newer draft becomes a draft in every language and goes offline | It stays published in every language in which it was published. With as many versions as `max_per_doc` keeps, older ones may be gone, so it counts as published in all languages |
| `localize-status` adds no status in languages without a translation, so a published document is missing there | Adds it, and leaves the other fields empty |
| `localize-status` drops the status of documents without a table for languages, and all of them become drafts | Creates the table and keeps the status, also for documents without versions |
| `localize-status` fails for globals that have a table for languages, and for tables that do not exist yet | Handles both |
| `relationships-v2-v3` reads the newest snapshot when it runs, so on a new database it does nothing once later migrations exist | The SQL is fixed when the file is created |
| `relationships-v2-v3` finds paths with `LIKE` and can delete rows of other blocks | Compares the whole path |
| `relationships-v2-v3` leaves out the new indexes and writes no snapshot | Writes both. `row-ids` has to run first |
| `blocks-as-json` keeps the documents in a temporary folder between two runs, and turns on the option in the config file | Runs in one go. Set `.blocks_as_json(true)` by hand |
| `blocks-as-json` leaves the relation rows of the old blocks behind | Deletes them |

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

Both suites hold only an app without tests. `drizzle-kit-runtime` is for a script that checks how Next.js bundles drizzle-kit. The tests of migrations are in the suites `database`, `localization` and `sizes-to-variants`, whose areas keep the rest of those. They run TypeScript files or call the JavaScript migrations, so they never reach Cargohold. `compat/pass/migrations.txt` lists each of them with the Rust test that covers it.

## Watch out

- A step that loses data, such as dropping a column, asks first as in Payload. Without a terminal it is refused.
- The command line itself belongs to [App definition](app-definition.md).
- A transaction keeps a lock on nearly everything it creates, changes or drops until it ends. With its default settings, Postgres guarantees room for 6,400 locks and gave up at about 13,000 when we measured it ("out of shared memory"). The test app `fields` needs 3,783 when one migration creates all its tables, and 7,475 when `migrate:fresh` drops its schema. Payload's `row-ids` needed 11,229 for an app with 648 tables, and 22,334 for one with 1,288, where it failed with default settings. A larger app needs a higher `max_locks_per_transaction` for these three, as with Payload. Development mode needs about 700, because it saves 100 statements at a time.

## Read in Payload

- [`packages/drizzle/src`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/drizzle/src): `migrate*.ts`, `utilities/buildCreateMigration.ts`, `utilities/pushDevSchema.ts`, `migrations` and `postgres/predefinedMigrations`
- [`packages/payload/src/database/migrations`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/database/migrations)
- [`packages/payload/src/cli/commands/migrate`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/cli/commands/migrate)
