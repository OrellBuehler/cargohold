# What was ported

Written by `cargohold-port`, do not edit.

| | Converted |
| --- | --- |
| Apps | 1 |
| Collections | 5 |
| Globals | 1 |
| Blocks | 0 |
| Fields | 45 |
| Endpoints | 21 |
| Functions | 52 of 52 |
| Others that are written by hand | 0 |
| Functions of up to 15 lines without a package, a promise or a call of Payload | 33 of 33 |

## Left to do

Nothing.

## Plugins

- `plugin` in `src/payload.config.ts` ran while porting, what it adds is part of the config

## Packages

| Package | What to do | Used in |
| --- | --- | --- |
| `@payloadcms/db-sqlite` | done, the config uses `cargohold::sqlite` | `src/payload.config.ts` |
| `node:crypto` | hashes, signatures and random values are in `cargohold::js` | `src/lib/notify.ts` |
| `node:path` | the most used functions are in `cargohold::js`, others are listed as left to do | `src/payload.config.ts` |
| `node:url` | part of Node, use Rust's standard library | `src/payload.config.ts` |
| `zod` | schemas are in `cargohold::js`, the few that are not are listed as left to do | `src/endpoints/requests.ts`, `src/env.ts`, `src/lib/schemas.ts`, `src/lib/validate.ts` |

## Types for the website

`cargohold generate:types` writes `payload-types.ts` into the folder of the Rust app. The website reads `src/payload-types.ts` in its own folder. To write there, set `TypescriptConfig::output_file` to the path of that file, such as `../booking/src/payload-types.ts`.

## Environment variables

The Rust code reads the same variables as the app:

- `DATABASE_URL`
- `MAX_BOOKINGS`
- `MAX_GUESTS`
- `PAYLOAD_SECRET`
- `PHOTOS_DIR`
- `SUPPORT_EMAIL`
- `TOPICS`
- `WEBSITE_URL`
