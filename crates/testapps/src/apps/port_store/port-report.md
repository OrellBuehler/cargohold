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
| `@payloadcms/db-postgres` | done, the config uses `cargohold::postgres` | `src/payload.config.ts` |
| `@payloadcms/richtext-lexical` | use Cargohold's rich text | `src/payload.config.ts` |

## Environment variables

The Rust code reads the same variables as the app:

- `DATABASE_URL`
- `EMAIL_FROM`
- `PAYLOAD_SECRET`
- `WEBSITE_URL`
