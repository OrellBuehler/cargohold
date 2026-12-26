# What was ported

Written by `cargohold-port`, do not edit.

| | Converted |
| --- | --- |
| Apps | 1 |
| Collections | 4 |
| Globals | 1 |
| Blocks | 0 |
| Fields | 37 |
| Endpoints | 2 |
| Functions | 24 of 25 |
| Others that are written by hand | 0 |
| Functions of up to 15 lines without a package, a promise or a call of Payload | 18 of 18 |

## Left to do

- 1 times: has no counterpart yet
- 1 times: needs to be written by hand

### src/endpoints/rooms

- `export_bookings` needs to be written by hand because it calls `toCSV`, which contains a function, `src/endpoints/rooms.ts:38`

### src/payload_config

- `db (sqliteAdapter)` has no counterpart yet, `src/payload.config.ts:37`

## Plugins

- `plugin` in `src/payload.config.ts` ran while porting, what it adds is part of the config

## Packages

| Package | What to do | Used in |
| --- | --- | --- |
| `@payloadcms/db-sqlite` | choose a database in the config, such as `cargohold::postgres` | `src/payload.config.ts` |
| `node:crypto` | hashes, signatures and random values are in `cargohold::js` | `src/lib/notify.ts` |
| `node:path` | part of Node, use Rust's standard library | `src/payload.config.ts` |
| `node:url` | part of Node, use Rust's standard library | `src/payload.config.ts` |

## Environment variables

The Rust code reads the same variables as the app:

- `MAX_BOOKINGS`
- `PAYLOAD_SECRET`
- `WEBSITE_URL`

The app reads these variables too, but the Rust code does not:

- `DATABASE_URL`, `src/payload.config.ts:37`
