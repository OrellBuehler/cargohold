# What was ported

Written by `cargohold-port`, do not edit.

| | Converted |
| --- | --- |
| Apps | 1 |
| Collections | 25 |
| Globals | 0 |
| Blocks | 0 |
| Fields | 0 |
| Endpoints | 0 |
| Functions | 371 of 371 |
| Others that are written by hand | 0 |
| Functions of up to 15 lines without a package, a promise or a call of Payload | 322 of 322 |

## Left to do

Nothing.

## Packages

| Package | What to do | Used in |
| --- | --- | --- |
| `@payloadcms/db-postgres` | done, the config uses `cargohold::postgres` | `src/payload.config.ts` |
| `date-fns` | the most used functions are in `cargohold::js`, others are listed as left to do | `src/packages.ts` |
| `escape-html` | the most used functions are in `cargohold::js`, others are listed as left to do | `src/packages.ts` |
| `lodash` | the most used functions are in `cargohold::js`, others are listed as left to do | `src/packages.ts` |
| `node:crypto` | hashes, signatures and random values are in `cargohold::js` | `src/codes.ts`, `src/given.ts`, `src/integers.ts`, `src/texts.ts` |
| `node:path` | the most used functions are in `cargohold::js`, others are listed as left to do | `src/addresses.ts` |
| `zod` | schemas are in `cargohold::js`, the few that are not are listed as left to do | `src/schemas.ts` |

## Types for the website

`cargohold generate:types` writes `payload-types.ts` into the folder of the Rust app. The website reads `src/payload-types.ts` in its own folder. To write there, set `TypescriptConfig::output_file` to the path of that file, such as `../samples/src/payload-types.ts`.

## Environment variables

The Rust code reads the same variables as the app:

- `DATABASE_URL`
- `PAYLOAD_SECRET`
