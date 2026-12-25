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
| Functions | 27 of 34 |
| Others that are written by hand | 0 |
| Functions of up to 15 lines without a package, a promise or a call of Payload | 27 of 29 |

## Left to do

- 10 times: has no counterpart yet
- 5 times: is not ported
- 7 times: needs to be written by hand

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

### src/collections/pages/hooks/revalidate_page

- `revalidate_delete` needs to be written by hand because it calls `revalidatePath`, `src/collections/Pages/hooks/revalidatePage.ts:35`
- `revalidate_page` needs to be written by hand because it calls `payload.logger.info`, `src/collections/Pages/hooks/revalidatePage.ts:7`

### src/collections/posts

- `content: editor (lexicalEditor)` has no counterpart yet, `src/collections/Posts/index.ts:90`

### src/collections/posts/hooks/populate_authors

- `populate_authors` needs to be written by hand because it uses `for (const author of doc.authors) {`, `src/collections/Posts/hooks/populateAuthors.ts:8`

### src/collections/posts/hooks/revalidate_post

- `revalidate_delete` needs to be written by hand because it calls `revalidatePath`, `src/collections/Posts/hooks/revalidatePost.ts:35`
- `revalidate_post` needs to be written by hand because it calls `payload.logger.info`, `src/collections/Posts/hooks/revalidatePost.ts:7`

### src/footer/hooks/revalidate_footer

- `revalidate_footer` needs to be written by hand because it calls `payload.logger.info`, `src/Footer/hooks/revalidateFooter.ts:5`

### src/header/hooks/revalidate_header

- `revalidate_header` needs to be written by hand because it calls `payload.logger.info`, `src/Header/hooks/revalidateHeader.ts:5`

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
| `@payloadcms/db-mongodb` | choose the database where the app starts, such as `cargohold::postgres` | `src/payload.config.ts` |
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
