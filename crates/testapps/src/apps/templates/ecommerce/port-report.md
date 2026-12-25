# What was ported

Written by `cargohold-port`, do not edit.

| | Converted |
| --- | --- |
| Apps | 1 |
| Collections | 4 |
| Globals | 2 |
| Blocks | 8 |
| Fields | 98 |
| Endpoints | 0 |
| Functions | 29 of 32 |
| Others that are written by hand | 0 |
| Functions of up to 15 lines without a package, a promise or a call of Payload | 29 of 30 |

## Left to do

- 9 times: has no counterpart yet
- 3 times: is not ported
- 3 times: needs to be written by hand

### src/blocks/archive_block/config

- `intro_content: editor (lexicalEditor)` has no counterpart yet, `src/blocks/ArchiveBlock/config.ts:17`

### src/blocks/banner/config

- `content: editor (lexicalEditor)` has no counterpart yet, `src/blocks/Banner/config.ts:27`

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

### src/collections/users/hooks/ensure_first_user_is_admin

- `ensure_first_user_is_admin` needs to be written by hand because it waits for `req.payload.find({`, `src/collections/Users/hooks/ensureFirstUserIsAdmin.ts:10`

### src/fields/hero

- `rich_text: editor (lexicalEditor)` has no counterpart yet, `src/fields/hero.ts:44`

### src/payload_config

- `db (mongooseAdapter)` has no counterpart yet, `src/payload.config.ts:60`
- `editor (lexicalEditor)` has no counterpart yet, `src/payload.config.ts:63`
- `plugins (ecommercePlugin)` is not ported, `src/plugins/index.ts:71`
- `plugins (formBuilderPlugin)` is not ported, `src/plugins/index.ts:26`
- `plugins (seoPlugin)` is not ported, `src/plugins/index.ts:23`
