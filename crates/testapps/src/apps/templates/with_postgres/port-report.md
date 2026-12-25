# What was ported

Written by `cargohold-port`, do not edit.

| | Converted |
| --- | --- |
| Apps | 1 |
| Collections | 2 |
| Globals | 0 |
| Blocks | 0 |
| Fields | 1 |
| Endpoints | 0 |
| Functions | 1 of 1 |
| Others that are written by hand | 0 |
| Functions of up to 15 lines without a package, a promise or a call of Payload | 1 of 1 |
| Migrations | 1 |

## Left to do

- 2 times: has no counterpart yet

### src/payload_config

- `editor (lexicalEditor)` has no counterpart yet, `src/payload.config.ts:22`
- `upload.transformers` has no counterpart yet, `src/payload.config.ts:34`

## Packages

| Package | What to do | Used in |
| --- | --- | --- |
| `@payloadcms/db-postgres` | done, the config uses `cargohold::postgres` | `src/payload.config.ts` |
| `@payloadcms/richtext-lexical` | use Cargohold's rich text | `src/payload.config.ts` |
| `@payloadcms/transformer-sharp` | use Cargohold's own adapter | `src/payload.config.ts` |
| `node:path` | part of Node, use Rust's standard library | `src/payload.config.ts` |
| `node:url` | part of Node, use Rust's standard library | `src/payload.config.ts` |
