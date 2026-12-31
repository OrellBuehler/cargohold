# What was ported

Written by `cargohold-port`, do not edit.

| | Converted |
| --- | --- |
| Apps | 1 |
| Collections | 8 |
| Globals | 1 |
| Blocks | 0 |
| Fields | 72 |
| Endpoints | 31 |
| Functions | 88 of 88 |
| Others that are written by hand | 0 |
| Functions of up to 15 lines without a package, a promise or a call of Payload | 34 of 34 |

## Left to do

Nothing.

## Plugins

- `plugin` in `src/payload.config.ts` ran while porting, what it adds is part of the config

## Packages

| Package | What to do | Used in |
| --- | --- | --- |
| `@payloadcms/db-postgres` | done, the config uses `cargohold::postgres` | `src/collections/shop.ts`, `src/endpoints/health.ts`, `src/endpoints/shelves.ts`, 5 other files |
| `@payloadcms/plugin-redirects` | done, the config uses `cargohold::plugins::redirects` | `src/payload.config.ts` |
| `@payloadcms/richtext-lexical` | done, the editors use `cargohold::richtext` | `src/endpoints/feeds.ts`, `src/payload.config.ts` |
| `node:crypto` | hashes, signatures and random values are in `cargohold::js` | `src/lib/tokens.ts` |
| `node:path` | the most used functions are in `cargohold::js`, others are listed as left to do | `src/endpoints/shop.ts`, `src/payload.config.ts` |
| `node:url` | part of Node, use Rust's standard library | `src/payload.config.ts` |

## Types for the website

`cargohold generate:types` writes `payload-types.ts` into the folder of the Rust app. The website reads `src/payload-types.ts` in its own folder. To write there, set `TypescriptConfig::output_file` to the path of that file, such as `../club/src/payload-types.ts`.

## Environment variables

The Rust code reads the same variables as the app:

- `CRON_SECRET`
- `DATABASE_URL`
- `OAUTH_CLIENT_ID`
- `OAUTH_CLIENT_SECRET`
- `PAYLOAD_SECRET`
- `SERVER_URL`
- `SITE_URL`
