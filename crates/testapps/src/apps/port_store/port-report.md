# What was ported

Written by `cargohold-port`, do not edit.

| | Converted |
| --- | --- |
| Apps | 1 |
| Collections | 8 |
| Globals | 0 |
| Blocks | 0 |
| Fields | 33 |
| Endpoints | 3 |
| Functions | 26 of 26 |
| Others that are written by hand | 0 |
| Functions of up to 15 lines without a package, a promise or a call of Payload | 17 of 17 |

## Left to do

Nothing.

## Packages

| Package | What to do | Used in |
| --- | --- | --- |
| `@payloadcms/db-mongodb` | done, the config uses `cargohold::mongodb` | `src/payload.config.ts` |
| `@payloadcms/richtext-lexical` | done, the editors use `cargohold::richtext` | `src/payload.config.ts` |
| `@payloadcms/storage-azure` | use Cargohold's own adapter | `src/payload.config.ts` |
| `@payloadcms/storage-gcs` | use Cargohold's own adapter | `src/payload.config.ts` |

## Types for the website

`cargohold generate:types` writes `payload-types.ts` into the folder of the Rust app. The website reads `src/payload-types.ts` in its own folder. To write there, set `TypescriptConfig::output_file` to the path of that file, such as `../store/src/payload-types.ts`.

## Environment variables

The Rust code reads the same variables as the app:

- `AZURE_CONNECTION`
- `AZURE_URL`
- `DATABASE_URL`
- `EMAIL_FROM`
- `GCS_BUCKET`
- `GCS_EMAIL`
- `GCS_KEY`
- `IMAGE_URL`
- `PAYLOAD_SECRET`
- `WEBSITE_URL`

The app reads these variables too, but the Rust code does not:

- `GCS_PROJECT`, `src/payload.config.ts:54`
