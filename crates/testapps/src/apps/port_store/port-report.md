# What was ported

Written by `cargohold-port`, do not edit.

| | Converted |
| --- | --- |
| Apps | 1 |
| Collections | 6 |
| Globals | 0 |
| Blocks | 0 |
| Fields | 32 |
| Endpoints | 3 |
| Functions | 23 of 23 |
| Others that are written by hand | 0 |
| Functions of up to 15 lines without a package, a promise or a call of Payload | 14 of 14 |

## Left to do

Nothing.

## Packages

| Package | What to do | Used in |
| --- | --- | --- |
| `@payloadcms/db-mongodb` | done, the config uses `cargohold::mongodb` | `src/payload.config.ts` |
| `@payloadcms/richtext-lexical` | done, the editors use `cargohold::richtext` | `src/payload.config.ts` |

## Types for the website

`cargohold generate:types` writes `payload-types.ts` into the folder of the Rust app. The website reads `src/payload-types.ts` in its own folder. To write there, set `TypescriptConfig::output_file` to the path of that file, such as `../store/src/payload-types.ts`.

## Environment variables

The Rust code reads the same variables as the app:

- `DATABASE_URL`
- `EMAIL_FROM`
- `PAYLOAD_SECRET`
- `WEBSITE_URL`
