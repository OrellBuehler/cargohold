# What was ported

Written by `cargohold-port`, do not edit.

| | Converted |
| --- | --- |
| Apps | 1 |
| Collections | 5 |
| Globals | 1 |
| Blocks | 0 |
| Fields | 59 |
| Endpoints | 12 |
| Functions | 36 of 36 |
| Others that are written by hand | 0 |
| Functions of up to 15 lines without a package, a promise or a call of Payload | 11 of 11 |

## Left to do

Nothing.

## Packages

| Package | What to do | Used in |
| --- | --- | --- |
| `@payloadcms/db-postgres` | done, the config uses `cargohold::postgres` | `src/payload.config.ts` |
| `@payloadcms/richtext-lexical` | use Cargohold's rich text | `src/payload.config.ts` |
| `node:crypto` | hashes, signatures and random values are in `cargohold::js` | `src/endpoints/paid.ts`, `src/hooks/addToken.ts` |

## Environment variables

The Rust code reads the same variables as the app:

- `CONTACT_ADDRESS`
- `DATABASE_REPLICA_URL`
- `DATABASE_URL`
- `PAYLOAD_SECRET`
- `PAYMENT_SECRET`
- `STOCK_KEY`
- `STOCK_URL`
- `WEBSITE_SECRET`
- `WEBSITE_URL`
