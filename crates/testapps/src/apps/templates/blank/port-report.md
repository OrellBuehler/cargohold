# What was ported

Written by `cargohold-port`, do not edit.

| | Converted |
| --- | --- |
| Apps | 1 |
| Collections | 4 |
| Globals | 0 |
| Blocks | 0 |
| Fields | 5 |
| Endpoints | 0 |
| Functions | 1 of 1 |
| Others that are written by hand | 0 |
| Functions of up to 15 lines without a package, a promise or a call of Payload | 1 of 1 |

## Left to do

- 1 times: has no counterpart yet
- 1 times: is not ported

### payload_config

- `db (mongooseAdapter)` has no counterpart yet, `src/payload.config.ts:30`
- `plugins (mcpPlugin)` is not ported, `src/payload.config.ts:38`

## Packages

| Package | What to do | Used in |
| --- | --- | --- |
| `@payloadcms/db-mongodb` | choose a database in the config, such as `cargohold::postgres` | `src/payload.config.ts` |
| `@payloadcms/plugin-mcp` | use Cargohold's version of the plugin | `src/payload.config.ts` |
| `@payloadcms/richtext-lexical` | use Cargohold's rich text | `src/payload.config.ts` |
| `@payloadcms/transformer-sharp` | done, the config uses `cargohold::sharp_transformer` | `src/payload.config.ts` |
| `node:path` | part of Node, use Rust's standard library | `src/payload.config.ts` |
| `node:url` | part of Node, use Rust's standard library | `src/payload.config.ts` |

## Components of the admin panel

`components.json` lists one component for the build of the panel. The build stops for each one that runs on the server in Payload and is not checked yet.

## Types for the website

`cargohold generate:types` writes `payload-types.ts` into the folder of the Rust app. The website reads `src/payload-types.ts` in its own folder. To write there, set `TypescriptConfig::output_file` to the path of that file, such as `../blank/src/payload-types.ts`.

## Environment variables

The Rust code reads the same variables as the app:

- `PAYLOAD_SECRET`

The app reads these variables too, but the Rust code does not:

- `DATABASE_URL`, `src/payload.config.ts:31`
