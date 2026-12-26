# What was ported

Written by `cargohold-port`, do not edit.

| | Converted |
| --- | --- |
| Apps | 1 |
| Collections | 6 |
| Globals | 2 |
| Blocks | 7 |
| Fields | 111 |
| Endpoints | 0 |
| Functions | 37 of 37 |
| Others that are written by hand | 0 |
| Functions of up to 15 lines without a package, a promise or a call of Payload | 32 of 32 |

## Left to do

- 1 times: has no counterpart yet
- 5 times: is not ported

### payload_config

- `db (mongooseAdapter)` has no counterpart yet, `src/payload.config.ts:76`
- `plugins (formBuilderPlugin)` is not ported, `src/plugins/index.ts:49`
- `plugins (nestedDocsPlugin)` is not ported, `src/plugins/index.ts:42`
- `plugins (redirectsPlugin)` is not ported, `src/plugins/index.ts:20`
- `plugins (searchPlugin)` is not ported, `src/plugins/index.ts:75`
- `plugins (seoPlugin)` is not ported, `src/plugins/index.ts:46`

## Packages

| Package | What to do | Used in |
| --- | --- | --- |
| `@payloadcms/db-mongodb` | choose a database in the config, such as `cargohold::postgres` | `src/payload.config.ts` |
| `@payloadcms/plugin-form-builder` | use Cargohold's version of the plugin | `src/plugins/index.ts` |
| `@payloadcms/plugin-nested-docs` | use Cargohold's version of the plugin | `src/plugins/index.ts` |
| `@payloadcms/plugin-redirects` | use Cargohold's version of the plugin | `src/plugins/index.ts` |
| `@payloadcms/plugin-search` | use Cargohold's version of the plugin | `src/plugins/index.ts` |
| `@payloadcms/plugin-seo` | use Cargohold's version of the plugin | `src/collections/Pages/index.ts`, `src/collections/Posts/index.ts`, `src/plugins/index.ts` |
| `@payloadcms/richtext-lexical` | use Cargohold's rich text | `src/blocks/ArchiveBlock/config.ts`, `src/blocks/Banner/config.ts`, `src/blocks/CallToAction/config.ts`, 7 other files |
| `@payloadcms/transformer-sharp` | done, the config uses `cargohold::sharp_transformer` | `src/payload.config.ts` |
| `next` | belongs to the browser or the website, not to the server | `src/Footer/hooks/revalidateFooter.ts`, `src/Header/hooks/revalidateHeader.ts`, `src/app/(frontend)/next/preview/route.ts`, 3 other files |
| `node:path` | part of Node, use Rust's standard library | `src/collections/Media.ts`, `src/payload.config.ts` |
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
- `NEXT_PUBLIC_SERVER_URL`
- `PAYLOAD_SECRET`
- `PREVIEW_SECRET`
- `VERCEL_PROJECT_PRODUCTION_URL`

The app reads these variables too, but the Rust code does not:

- `DATABASE_URL`, `src/payload.config.ts:77`
