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
| Functions | 20 of 34 |
| Others that are written by hand | 0 |
| Functions of up to 15 lines without a package, a promise or a call of Payload | 20 of 29 |

## Left to do

- 10 times: has no counterpart yet
- 5 times: is not ported
- 14 times: needs to be written by hand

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

### src/collections/pages

- `pages_frontend_url` needs to be written by hand because it calls `encodeURIComponent`, `src/collections/Pages/index.ts:41`
- `pages_preview` needs to be written by hand because it uses `args.req` as a value, `src/collections/Pages/index.ts:56`
- `pages_url` needs to be written by hand because it uses `args.req` as a value, `src/collections/Pages/index.ts:49`

### src/collections/pages/hooks/revalidate_page

- `revalidate_delete` needs to be written by hand because it calls `revalidatePath`, `src/collections/Pages/hooks/revalidatePage.ts:35`
- `revalidate_page` needs to be written by hand because it calls `payload.logger.info`, `src/collections/Pages/hooks/revalidatePage.ts:7`

### src/collections/posts

- `content: editor (lexicalEditor)` has no counterpart yet, `src/collections/Posts/index.ts:90`
- `posts_frontend_url` needs to be written by hand because it calls `encodeURIComponent`, `src/collections/Posts/index.ts:52`
- `posts_preview` needs to be written by hand because it uses `args.req` as a value, `src/collections/Posts/index.ts:63`
- `posts_url` needs to be written by hand because it uses `args.req` as a value, `src/collections/Posts/index.ts:56`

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
- `run` needs to be written by hand because it uses `process`, `src/payload.config.ts:113`
- `upload.transformers` has no counterpart yet, `src/payload.config.ts:109`
