# What was ported

Written by `cargohold-port`, do not edit.

| | Converted |
| --- | --- |
| Apps | 1 |
| Collections | 6 |
| Globals | 2 |
| Blocks | 5 |
| Fields | 106 |
| Endpoints | 0 |
| Functions | 34 of 34 |
| Others that are written by hand | 0 |
| Functions of up to 15 lines without a package, a promise or a call of Payload | 29 of 29 |

## Left to do

- 10 times: has no counterpart yet
- 5 times: is not ported

### src/blocks/archive_block/config

- `intro_content: editor (lexicalEditor)` has no counterpart yet, `src/blocks/ArchiveBlock/config.ts:17`

### src/blocks/call_to_action/config

- `rich_text: editor (lexicalEditor)` has no counterpart yet, `src/blocks/CallToAction/config.ts:19`

### src/blocks/content/config

- `rich_text: editor (lexicalEditor)` has no counterpart yet, `src/blocks/Content/config.ts:39`

### src/blocks/form/config

- `intro_content: editor (lexicalEditor)` has no counterpart yet, `src/blocks/Form/config.ts:31`

### src/collections/media

- `caption: editor (lexicalEditor)` has no counterpart yet, `src/collections/Media.ts:36`

### src/collections/posts

- `content: editor (lexicalEditor)` has no counterpart yet, `src/collections/Posts/index.ts:90`

### src/heros/config

- `rich_text: editor (lexicalEditor)` has no counterpart yet, `src/heros/config.ts:44`

### src/payload_config

- `db (mongooseAdapter)` has no counterpart yet, `src/payload.config.ts:76`
- `editor (lexicalEditor)` has no counterpart yet, `src/payload.config.ts:75`
- `plugins (formBuilderPlugin)` is not ported, `src/plugins/index.ts:49`
- `plugins (nestedDocsPlugin)` is not ported, `src/plugins/index.ts:42`
- `plugins (redirectsPlugin)` is not ported, `src/plugins/index.ts:20`
- `plugins (searchPlugin)` is not ported, `src/plugins/index.ts:75`
- `plugins (seoPlugin)` is not ported, `src/plugins/index.ts:46`
- `upload.transformers` has no counterpart yet, `src/payload.config.ts:109`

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
| `@payloadcms/transformer-sharp` | use Cargohold's own adapter | `src/payload.config.ts` |
| `next` | belongs to the browser or the website, not to the server | `src/Footer/hooks/revalidateFooter.ts`, `src/Header/hooks/revalidateHeader.ts`, `src/app/(frontend)/next/preview/route.ts`, 3 other files |
| `node:path` | part of Node, use Rust's standard library | `src/collections/Media.ts`, `src/payload.config.ts` |
| `node:url` | part of Node, use Rust's standard library | `src/collections/Media.ts`, `src/payload.config.ts` |

## Components of the admin panel

`components.json` lists 11 components for the build of the panel. The build stops for each one that runs on the server in Payload and is not checked yet.

### Server components to check before they go to the browser

Payload runs these on the server. Here they run in the browser, where anyone can read their code, also without a login. Look at each file, then change its entry in `components.json` to `{ "component": "…", "browserSafe": true }`.

- `@/components/BeforeLogin#default`: `src/components/BeforeLogin/index.tsx`
- `@/components/GettingStarted#default`: `src/components/GettingStarted/index.tsx`, `src/components/GettingStarted/index.css`
