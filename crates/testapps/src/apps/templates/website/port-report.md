# What was ported

Written by `cargohold-port`, do not edit.

| | Converted |
| --- | --- |
| Apps | 1 |
| Collections | 6 |
| Globals | 2 |
| Blocks | 7 |
| Fields | 120 |
| Endpoints | 0 |
| Functions | 44 of 44 |
| Others that are written by hand | 0 |
| Functions of up to 15 lines without a package, a promise or a call of Payload | 36 of 36 |

## Left to do

Nothing.

## Packages

| Package | What to do | Used in |
| --- | --- | --- |
| `@payloadcms/db-mongodb` | done, the config uses `cargohold::mongodb` | `src/payload.config.ts` |
| `@payloadcms/plugin-form-builder` | done, the config uses `cargohold::plugins::form_builder` | `src/plugins/index.ts` |
| `@payloadcms/plugin-nested-docs` | done, the config uses `cargohold::plugins::nested_docs` | `src/plugins/index.ts` |
| `@payloadcms/plugin-redirects` | done, the config uses `cargohold::plugins::redirects` | `src/plugins/index.ts` |
| `@payloadcms/plugin-search` | done, the config uses `cargohold::plugins::search` | `src/plugins/index.ts` |
| `@payloadcms/plugin-seo` | done, the config uses `cargohold::plugins::seo` | `src/collections/Pages/index.ts`, `src/collections/Posts/index.ts`, `src/plugins/index.ts` |
| `@payloadcms/richtext-lexical` | done, the editors use `cargohold::richtext` | `src/blocks/ArchiveBlock/config.ts`, `src/blocks/Banner/config.ts`, `src/blocks/CallToAction/config.ts`, 7 other files |
| `@payloadcms/transformer-sharp` | done, the config uses `cargohold::sharp_transformer` | `src/payload.config.ts` |
| `next` | belongs to the browser or the website, not to the server | `src/Footer/hooks/revalidateFooter.ts`, `src/Header/hooks/revalidateHeader.ts`, `src/app/(frontend)/next/preview/route.ts`, 3 other files |
| `node:path` | the most used functions are in `cargohold::js`, others are listed as left to do | `src/collections/Media.ts`, `src/payload.config.ts` |
| `node:url` | part of Node, use Rust's standard library | `src/collections/Media.ts`, `src/payload.config.ts` |

## Components of the admin panel

`components.json` lists 11 components for the build of the panel. The build stops for each one that runs on the server in Payload and is not checked yet.

### Server components to check before they go to the browser

Payload runs these on the server. Here they run in the browser, where anyone can read their code, also without a login. Look at each file, then change its entry in `components.json` to `{ "component": "…", "browserSafe": true }`.

- `@/components/BeforeLogin#default`: `src/components/BeforeLogin/index.tsx`
- `@/components/GettingStarted#default`: `src/components/GettingStarted/index.tsx`, `src/components/GettingStarted/index.css`

## Types for the website

`cargohold generate:types` writes `payload-types.ts` into the folder of the Rust app. The website reads `src/payload-types.ts` in its own folder. To write there, set `TypescriptConfig::output_file` to the path of that file, such as `../website/src/payload-types.ts`.

## Environment variables

The Rust code reads the same variables as the app:

- `CRON_SECRET`
- `DATABASE_URL`
- `NEXT_PUBLIC_SERVER_URL`
- `PAYLOAD_SECRET`
- `PREVIEW_SECRET`
- `VERCEL_PROJECT_PRODUCTION_URL`
