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
| Functions | 21 of 32 |
| Others that are written by hand | 0 |
| Functions of up to 15 lines without a package, a promise or a call of Payload | 21 of 30 |

## Left to do

- 9 times: has no counterpart yet
- 3 times: is not ported
- 11 times: needs to be written by hand

### src/access/admin_only

- `admin_only` needs to be written by hand because it calls `checkRole`, `src/access/adminOnly.ts:5`

### src/access/admin_only_field_access

- `admin_only_field_access` needs to be written by hand because it calls `checkRole`, `src/access/adminOnlyFieldAccess.ts:5`

### src/access/admin_or_published_status

- `admin_or_published_status` needs to be written by hand because it calls `checkRole`, `src/access/adminOrPublishedStatus.ts:5`

### src/access/admin_or_self

- `admin_or_self` needs to be written by hand because it calls `checkRole`, `src/access/adminOrSelf.ts:10`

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

### src/collections/pages

- `pages_frontend_url` needs to be written by hand because it calls `encodeURIComponent`, `src/collections/Pages/index.ts:26`
- `pages_preview` needs to be written by hand because it uses `args.req` as a value, `src/collections/Pages/index.ts:48`
- `pages_url` needs to be written by hand because it uses `args.req` as a value, `src/collections/Pages/index.ts:41`

### src/collections/pages/hooks/revalidate_page

- `revalidate_delete` needs to be written by hand because it calls `revalidatePath`, `src/collections/Pages/hooks/revalidatePage.ts:35`
- `revalidate_page` needs to be written by hand because it calls `payload.logger.info`, `src/collections/Pages/hooks/revalidatePage.ts:7`

### src/collections/users

- `users_admin_access` needs to be written by hand because it calls `checkRole`, `src/collections/Users/index.ts:14`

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
