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

`crates/migrate` has step 1:

- `Snapshot::of` writes the wanted tables in drizzle-kit's snapshot format, `Snapshot::from_json` reads the files of an existing app (versions 5 to 7).
- `changes` compares two snapshots, `sql` writes the statements. Both equal drizzle-kit 0.31.7, except that names and enum values with quotes in them are escaped and types of enum columns are always quoted.
- Where drizzle-kit asks whether a table, column or type was renamed, the caller answers through `Prompt`. Without one the change is refused.
- Roles and policies that do not belong to a table are ignored.

Still from the first slice: `crates/db-postgres/src/schema.rs` creates missing tables and does not change existing ones.

Checks against drizzle-kit, after `bun compat/run.ts services`:

```sh
bun crates/migrate/check/run.ts changes 3000
bun crates/migrate/check/run.ts configs
bun crates/migrate/check/run.ts fixture
```

The first compares random changes, the second the tables of Payload's own test configs (`crates/storage-check` writes them), the third writes the cases that `cargo test -p cargohold-migrate` runs.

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
