# What was ported

Written by `cargohold-port`, do not edit.

| | Converted |
| --- | --- |
| Apps | 139 |
| Collections | 994 |
| Globals | 125 |
| Blocks | 402 |
| Fields | 5648 |
| Endpoints | 35 |
| Functions | 1375 of 1570 |
| Others that are written by hand | 181 |
| Functions of up to 15 lines without a package, a promise or a call of Payload | 1282 of 1395 |

## Left to do

- 2 times: changes a field that Payload adds
- 1 times: depends on environment variables and has the value from the port
- 2 times: has an unknown form
- 10 times: has no counterpart yet
- 4 times: is `LOG_LEVEL=trace` now
- 1 times: is built in, set `SENTRY_DSN`
- 19 times: is not ported
- 3 times: is reached over the S3 API outside of Workers, set `R2_BUCKET`, `R2_ACCOUNT_ID`, `R2_ACCESS_KEY_ID` and `R2_SECRET_ACCESS_KEY`
- 3 times: is written in SQL
- 1 times: needs an adapter of your own
- 27 times: needs to be written by hand
- 7 times: runs when the app starts, which is not ported
- 10 times: was decided by an environment variable while porting

### What blocks functions

| It | Functions | Only that |
| --- | --- | --- |
| comes from a package | 4 | 4 |
| takes `ImageNameArgs` | 2 | 2 |
| takes `PostProcessArgs` | 2 | 2 |
| uses `args.req.context` as a value | 2 | 2 |
| reads `custom` | 1 | 1 |
| takes `WithMetadataArgs` | 1 | 1 |
| uses `req.cms.config` as a value | 1 | 1 |
| calls `assertClientUploadAllowed` | 1 | 0 |
| calls `bucket.resumeMultipartUpload` | 1 | 0 |
| calls `verifyClientUploadReceipt` | 1 | 0 |
| reads `bucket` of a constant that lacks it | 1 | 0 |
| returns a response with an unusual body | 1 | 0 |
| sets `{ etag }` | 1 | 0 |
| waits for `access({ collectionSlug, req })` | 1 | 0 |
| waits for `assertClientUploadAccess({ collectionSlu…` | 1 | 0 |
| waits for `bucket.createMultipartUpload(storageFile…` | 1 | 0 |
| waits for `bucket.delete(token.markerKey)` | 1 | 0 |
| waits for `bucket.head(storageFilePath)` | 1 | 0 |
| waits for `bucket.put(token.markerKey, '', { custom…` | 1 | 0 |
| waits for `resolveSignedURLKey({ collectionPrefix, …` | 1 | 0 |

### access_control/collections/owned_documents

- `content: editor.features` needs to be written by hand, `access-control/collections/OwnedDocuments/index.ts:90`

### access_control/config_postgreslogs

- `db` is `LOG_LEVEL=trace` now, `access-control/config.postgreslogs.ts:14`

### admin/config

- `process.env.NEXT_BASE_PATH = BASE_PATH` runs when the app starts, which is not ported, `admin/config.ts:65`

### auth/config

- `process.env.NEXT_BASE_PATH = BASE_PATH` runs when the app starts, which is not ported, `auth/config.ts:26`

### base_path/config

- `process.env.NEXT_BASE_PATH = BASE_PATH` runs when the app starts, which is not ported, `base-path/config.ts:6`

### cli/config

- `cli` has no counterpart yet, `cli/config.ts:23`
- `db` has no counterpart yet, `cli/config.ts:129`
- `process.env.PAYLOAD_TEST_CLI_CONFIG_LOG === 'true'` was decided by an environment variable while porting, `cli/config.ts:10`

### collections_graphql/config

- `graphQL.queries` has no counterpart yet, `collections-graphql/config.ts:414`

### config

- `cli` has no counterpart yet, `config/config.ts:16`
- `get_config_handler` needs to be written by hand because it uses `req.cms.config` as a value, `config/config.ts:93`

### custom_graphql/config

- `graphQL.mutations` has no counterpart yet, `custom-graphql/config.ts:36`
- `graphQL.queries` has no counterpart yet, `custom-graphql/config.ts:48`

### database/config_postgreslogs

- `db` is `LOG_LEVEL=trace` now, `database/config.postgreslogs.ts:14`

### database/row_id_migration/config

- `db` has no counterpart yet, `database/row-id-migration/config.ts:17`

### db_adapters

- `dbAdapter && Object.keys(dbAdapters).includes(dbAdapter)` was decided by an environment variable while porting, `dbAdapters.ts:307`
- `dbAdapter` was decided by an environment variable while porting, `dbAdapters.ts:307`

### email_nodemailer/config

- `email.transport` needs an adapter of your own, `email-nodemailer/config.ts:27`

### fields/collections/array

- `ui_field: a function in data` is not ported, `fields/collections/Array/index.ts:37`

### fields/config

- `admin.timezones.supportedTimezones` has an unknown form, `fields/baseConfig.ts:133`

### fields/config_blockreferences

- `admin.timezones.supportedTimezones` has an unknown form, `fields/baseConfig.ts:133`

### file_versioning/config

- `migrationDir` was decided by an environment variable while porting, `file-versioning/config.ts:26`

### helpers/shared/get_test_suite_dir

- `process.env.PAYLOAD_FRAMEWORK === 'tanstack-start' && proces…` was decided by an environment variable while porting, `__helpers/shared/getTestSuiteDir.ts:21`
- `process.env.PAYLOAD_FRAMEWORK === 'tanstack-start'` was decided by an environment variable while porting, `__helpers/shared/getTestSuiteDir.ts:21`

### hmr/config

- `get_config_marker_handler` needs to be written by hand because it reads `custom`, `hmr/config.ts:22`
- `hooks.afterHotReload` has no counterpart yet, `hmr/config.ts:32`

### joins/collections/operator_handler_joins

- `title: a function in data` is not ported, `joins/collections/OperatorHandlerJoins.ts:41`
- `title: a function in data` is not ported, `joins/collections/OperatorHandlerJoins.ts:65`

### joins/config

- `db` is written in SQL, `joins/config.ts:104`

### lexical/collections/array

- `ui_field: a function in data` is not ported, `lexical/collections/Array/index.ts:37`

### lexical/collections/lexical_link_feature

- `rich_text: editor.link.fields` changes a field that Payload adds, `lexical/collections/LexicalLinkFeature/index.ts:33`

### lexical/collections/lexical_views

- `custom_default_view: editor.features` needs to be written by hand, `lexical/collections/LexicalViews/index.ts:24`

### lexical/collections/lexical_views_frontend

- `custom_frontend_views: editor.features` needs to be written by hand, `lexical/collections/LexicalViewsFrontend/index.ts:25`

### lexical/collections/rich_text

- `converters` needs to be written by hand, `lexical/collections/RichText/index.ts:75`

### lexical/config

- `lexical_with_blocks: editor.features` needs to be written by hand, `lexical/collections/Lexical/index.ts:389`

### lexical/config_blockreferences

- `lexical_with_blocks: editor.features` needs to be written by hand, `lexical/collections/Lexical/index.ts:389`

### lexical_mdx/mdx/jsx_blocks/banner

- `jsx` needs to be written by hand, `lexical-mdx/mdx/jsxBlocks/banner.ts:10`

### lexical_mdx/mdx/jsx_blocks/code

- `jsx` needs to be written by hand, `lexical-mdx/mdx/jsxBlocks/code/code.ts:11`

### lexical_mdx/mdx/jsx_blocks/inline_code

- `jsx` needs to be written by hand, `lexical-mdx/mdx/jsxBlocks/inlineCode.ts:5`

### lexical_mdx/mdx/jsx_blocks/package_install_options

- `jsx` needs to be written by hand, `lexical-mdx/mdx/jsxBlocks/packageInstallOptions.ts:5`

### lexical_mdx/mdx/jsx_blocks/rest_examples

- `jsx` needs to be written by hand, `lexical-mdx/mdx/jsxBlocks/restExamples/index.ts:52`

### lexical_mdx/mdx/jsx_blocks/text_container

- `jsx` needs to be written by hand, `lexical-mdx/mdx/jsxBlocks/TextContainer.ts:5`

### lexical_mdx/mdx/jsx_blocks/text_container_no_trim

- `jsx` needs to be written by hand, `lexical-mdx/mdx/jsxBlocks/TextContainerNoTrim.ts:5`

### payload_cloud/config

- `plugins (payloadCloudPlugin)` is not ported, `payload-cloud/config.ts:30`

### plugin_cloud_storage/build_plugin_cloud_storage_int_config

- `process.env.PAYLOAD_PUBLIC_CLOUD_STORAGE_ADAPTER === 'azure'` was decided by an environment variable while porting, `plugin-cloud-storage/buildPluginCloudStorageIntConfig.ts:85`
- `process.env.PAYLOAD_PUBLIC_CLOUD_STORAGE_ADAPTER === 'gcs'` was decided by an environment variable while porting, `plugin-cloud-storage/buildPluginCloudStorageIntConfig.ts:101`
- `process.env.PAYLOAD_PUBLIC_CLOUD_STORAGE_ADAPTER === 'r2'` was decided by an environment variable while porting, `plugin-cloud-storage/buildPluginCloudStorageIntConfig.ts:169`
- `process.env.PAYLOAD_PUBLIC_CLOUD_STORAGE_ADAPTER === 's3' ||…` was decided by an environment variable while porting, `plugin-cloud-storage/buildPluginCloudStorageIntConfig.ts:119`

### plugin_cloud_storage/config

- `plugins (cloudStoragePlugin)` is not ported, `plugin-cloud-storage/buildPluginCloudStorageIntConfig.ts:190`
- `plugins (cloudStoragePlugin)` is not ported, `plugin-cloud-storage/buildPluginCloudStorageIntConfig.ts:199`
- `plugins (cloudStoragePlugin)` is not ported, `plugin-cloud-storage/buildPluginCloudStorageIntConfig.ts:248`

### plugin_cloud_storage/config_composite_prefixes

- `plugins (cloudStoragePlugin)` is not ported, `plugin-cloud-storage/buildPluginCloudStorageIntConfig.ts:190`
- `plugins (cloudStoragePlugin)` is not ported, `plugin-cloud-storage/buildPluginCloudStorageIntConfig.ts:199`
- `plugins (cloudStoragePlugin)` is not ported, `plugin-cloud-storage/buildPluginCloudStorageIntConfig.ts:248`

### plugin_cloud_storage/r2

- `post_storage_r2_multi_part_upload_handler` needs to be written by hand for 14 reasons, `plugin-cloud-storage/r2.ts:11`
  - reads `bucket` of a constant that lacks it, `plugin-cloud-storage/r2.ts:12`
  - calls `getHandleMultiPartUpload({ access: hasCu…`, which calls `uploadSessionSegment`, which calls `storeSegment`, which sets `{ etag }`, `../packages/storage-r2/src/segmentedUpload.ts:292`
  - calls `getHandleMultiPartUpload({ access: hasCu…`, which calls `uploadSessionSegment`, which calls `storeSegment`, which reads `bucket` of a constant that lacks it, `plugin-cloud-storage/r2.ts:18`
  - calls `getHandleMultiPartUpload({ access: hasCu…`, which calls `uploadSessionSegment`, which calls `storeSegment`, which waits for `bucket.delete(token.markerKey)`, `../packages/storage-r2/src/segmentedUpload.ts:300`
  - calls `getHandleMultiPartUpload({ access: hasCu…`, which calls `uploadSessionSegment`, which calls `storeSegment`, which waits for `bucket.put(token.markerKey, '', { custom…`, `../packages/storage-r2/src/segmentedUpload.ts:310`
  - calls `getHandleMultiPartUpload({ access: hasCu…`, which waits for `assertClientUploadAccess({ collectionSlu…`, `../packages/storage-r2/src/handleMultiPartUpload.ts:38`
  - calls `getHandleMultiPartUpload({ access: hasCu…`, which waits for `access({ collectionSlug, req })`, `../packages/storage-r2/src/handleMultiPartUpload.ts:45`
  - calls `getHandleMultiPartUpload({ access: hasCu…`, which calls `assertClientUploadAllowed`, `../packages/storage-r2/src/handleMultiPartUpload.ts:49`
  - calls `getHandleMultiPartUpload({ access: hasCu…`, which calls `verifyClientUploadReceipt`, `../packages/storage-r2/src/handleMultiPartUpload.ts:61`
  - calls `getHandleMultiPartUpload({ access: hasCu…`, which calls `bucket.resumeMultipartUpload`, `../packages/storage-r2/src/handleMultiPartUpload.ts:71`
  - calls `getHandleMultiPartUpload({ access: hasCu…`, which returns a response with an unusual body, `../packages/storage-r2/src/handleMultiPartUpload.ts:80`
  - calls `getHandleMultiPartUpload({ access: hasCu…`, which waits for `bucket.head(storageFilePath)`, `../packages/storage-r2/src/handleMultiPartUpload.ts:98`
  - calls `getHandleMultiPartUpload({ access: hasCu…`, which waits for `resolveSignedURLKey({ collectionPrefix, …`, `../packages/storage-r2/src/handleMultiPartUpload.ts:90`
  - calls `getHandleMultiPartUpload({ access: hasCu…`, which waits for `bucket.createMultipartUpload(storageFile…`, `../packages/storage-r2/src/handleMultiPartUpload.ts:104`

### plugin_mcp/collections/media

- `upload.uploadInstructions` has no counterpart yet, `plugin-mcp/collections/Media.ts:23`

### plugin_mcp/config

- `plugins` is not ported, `plugin-mcp/config.ts:66`

### plugin_sentry/config

- `plugins.Sentry` is built in, set `SENTRY_DSN`, `plugin-sentry/config.ts:42`

### plugin_stripe/config

- `process.env.STRIPE_SECRET_KEY = 'sk_test_123'` runs when the app starts, which is not ported, `plugin-stripe/config.ts:18`
- `process.env.STRIPE_WEBHOOKS_ENDPOINT_SECRET = 'whsec_123'` runs when the app starts, which is not ported, `plugin-stripe/config.ts:17`

### plugins/config

- `plugins` is not ported, `plugins/config.ts:101`

### queues/config_postgreslogs

- `db` is `LOG_LEVEL=trace` now, `queues/config.postgreslogs.ts:14`

### select/config_postgreslogs

- `db` is `LOG_LEVEL=trace` now, `select/config.postgreslogs.ts:14`

### storage_r2/config

- `getPlatformProxy({ configPath: path.resolve(dirname, 'wrangl…` depends on environment variables and has the value from the port, `storage-r2/config.ts:107`
- `storage` is reached over the S3 API outside of Workers, set `R2_BUCKET`, `R2_ACCOUNT_ID`, `R2_ACCESS_KEY_ID` and `R2_SECRET_ACCESS_KEY`, `storage-r2/config.ts:49`
- `storage` is reached over the S3 API outside of Workers, set `R2_BUCKET`, `R2_ACCOUNT_ID`, `R2_ACCESS_KEY_ID` and `R2_SECRET_ACCESS_KEY`, `storage-r2/config.ts:58`

### storage_r2/upload_sessions/config

- `storage` is reached over the S3 API outside of Workers, set `R2_BUCKET`, `R2_ACCOUNT_ID`, `R2_ACCESS_KEY_ID` and `R2_SECRET_ACCESS_KEY`, `storage-r2/upload-sessions/config.ts:35`

### storage_s3/upload_sessions/config

- `storage` has no counterpart yet, `storage-s3/upload-sessions/config.ts:39`

### trailing_slash/config

- `process.env.NEXT_TRAILING_SLASH = 'true'` runs when the app starts, which is not ported, `trailing-slash/config.ts:5`

### types/config

- `post_process_2` needs to be written by hand because it takes `PostProcessArgs`, `types/config.ts:297`
- `post_process` needs to be written by hand because it takes `PostProcessArgs`, `types/config.ts:292`

### upload_dynamic/config

- `plugins (cloudStoragePlugin)` is not ported, `upload-dynamic/config.ts:40`

### upload_transformers/config

- `generate_image_name` needs to be written by hand because it takes `ImageNameArgs`, `upload-transformers/config.ts:121`
- `handle_request` needs to be written by hand because it comes from a package, ` of a package`
- `init` needs to be written by hand because it comes from a package, `init of a package`
- `transform_file` needs to be written by hand because it comes from a package, `transformFile of a package`
- `transform_variant` needs to be written by hand because it comes from a package, `transformVariant of a package`

### uploads/config

- `generate_image_name` needs to be written by hand because it takes `ImageNameArgs`, `uploads/config.ts:300`
- `with_metadata` needs to be written by hand because it takes `WithMetadataArgs`, `uploads/config.ts:149`

### validate/collections

- `value_before_change` needs to be written by hand because it calls `recordHook`, which uses `args.req.context` as a value, `validate/collections.ts:51`
- `value_validate` needs to be written by hand because it calls `recordHook`, which uses `args.req.context` as a value, `validate/collections.ts:62`

### versions/config

- `plugins (cloudStoragePlugin)` is not ported, `versions/config.ts:140`
- `process.env.NEXT_BASE_PATH = BASE_PATH` runs when the app starts, which is not ported, `versions/config.ts:55`

## Packages

| Package | What to do | Used in |
| --- | --- | --- |
| `@aws-sdk/client-s3` | look for a crate, or write the part you need | `plugin-cloud-storage/utils.ts` |
| `@modelcontextprotocol/server` | look for a crate, or write the part you need | `plugin-mcp/config.ts` |
| `@opennextjs/cloudflare` | look for a crate, or write the part you need | `storage-r2/config.ts` |
| `@payloadcms/db-postgres` | done, the config uses `cargohold::postgres` | `access-control/config.postgreslogs.ts`, `database/config.postgreslogs.ts`, `databaseAdapter.js`, 3 other files |
| `@payloadcms/db-sqlite` | done, the config uses `cargohold::sqlite` | `queues/config.crashWorker.ts` |
| `@payloadcms/email-nodemailer` | done, the config uses `cargohold::smtp_email` | `email-nodemailer/config.ts`, `email/config.ts` |
| `@payloadcms/email-resend` | done, the config uses `cargohold::resend_email` | `email-resend/config.ts` |
| `@payloadcms/graphql` | use Cargohold's version | `custom-graphql/config.ts`, `graphql/config.ts` |
| `@payloadcms/payload-cloud` | use Cargohold's version | `payload-cloud/config.ts` |
| `@payloadcms/plugin-cloud-storage` | use Cargohold's version of the plugin | `plugin-cloud-storage/buildPluginCloudStorageIntConfig.ts`, `upload-dynamic/config.ts`, `versions/config.ts` |
| `@payloadcms/plugin-ecommerce` | done, the config uses `cargohold::plugins::ecommerce` | `plugin-ecommerce/config.ts` |
| `@payloadcms/plugin-form-builder` | done, the config uses `cargohold::plugins::form_builder` | `plugin-form-builder/config.ts` |
| `@payloadcms/plugin-import-export` | done, the config uses `cargohold::plugins::import_export` | `plugin-import-export/config.ts` |
| `@payloadcms/plugin-mcp` | done, the config uses `cargohold::plugins::mcp` | `buildConfigWithDefaults.ts`, `plugin-mcp/config.ts` |
| `@payloadcms/plugin-multi-tenant` | done, the config uses `cargohold::plugins::multi_tenant` | `plugin-multi-tenant/collections/MenuItems.ts`, `plugin-multi-tenant/config.base.ts` |
| `@payloadcms/plugin-nested-docs` | done, the config uses `cargohold::plugins::nested_docs` | `plugin-nested-docs/collections/Categories.ts`, `plugin-nested-docs/config.ts` |
| `@payloadcms/plugin-redirects` | done, the config uses `cargohold::plugins::redirects` | `plugin-redirects/config.ts` |
| `@payloadcms/plugin-search` | done, the config uses `cargohold::plugins::search` | `plugin-search/config.ts`, `storage-s3/searchBeforeS3.config.ts` |
| `@payloadcms/plugin-sentry` | done, the config uses `cargohold::plugins::sentry` | `plugin-sentry/config.ts` |
| `@payloadcms/plugin-seo` | done, the config uses `cargohold::plugins::seo` | `a11y/collections/Posts/index.ts`, `a11y/config.ts`, `plugin-seo/collections/PagesWithImportedFields.ts`, `plugin-seo/config.ts` |
| `@payloadcms/plugin-stripe` | done, the config uses `cargohold::plugins::stripe` | `plugin-stripe/config.ts` |
| `@payloadcms/richtext-lexical` | done, the editors use `cargohold::richtext` | `_community/collections/Posts/index.ts`, `_community/config.ts`, `a11y/collections/Posts/index.ts`, 84 other files |
| `@payloadcms/storage-azure` | done, the config uses `cargohold::storage` | `plugin-cloud-storage/buildPluginCloudStorageIntConfig.ts`, `storage-azure/client-uploads/config.ts`, `storage-azure/config.ts`, 3 other files |
| `@payloadcms/storage-gcs` | done, the config uses `cargohold::storage` | `plugin-cloud-storage/buildPluginCloudStorageIntConfig.ts`, `storage-gcs/config.ts`, `storage-gcs/upload-sessions/config.ts` |
| `@payloadcms/storage-r2` | done, the config uses `cargohold::storage` | `storage-r2/config.ts`, `storage-r2/upload-sessions/config.ts` |
| `@payloadcms/storage-s3` | done, the config uses `cargohold::storage` | `plugin-cloud-storage/buildPluginCloudStorageIntConfig.ts`, `plugin-import-export/config.ts`, `storage-s3/client-uploads/config.ts`, 3 other files |
| `@payloadcms/storage-vercel-blob` | done, the config uses `cargohold::storage` | `storage-vercel-blob/client-uploads/config.compositePrefixes.ts`, `storage-vercel-blob/client-uploads/config.ts`, `storage-vercel-blob/config.ts`, `storage-vercel-blob/upload-sessions/config.ts` |
| `@payloadcms/transformer-sharp` | done, the config uses `cargohold::sharp_transformer` | `__helpers/shared/mediaSharpTransformer.ts`, `admin/config.ts`, `buildConfigWithDefaults.ts`, 14 other files |
| `@payloadcms/translations` | use Cargohold's version | `lexical/baseConfig.ts`, `localization-rtl/config.ts`, `plugin-import-export/config.ts`, `plugin-seo/config.ts` |
| `@payloadcms/ui` | belongs to the browser or the website, not to the server | `__helpers/plugins/rbac/index.ts` |
| `@sentry/nextjs` | build with the feature `sentry` and set `SENTRY_DSN`, see docs/monitoring.md | `plugin-sentry/config.ts` |
| `dequal` | look for a crate, or write the part you need | `__helpers/shared/autoDedupeBlocksPlugin/index.ts` |
| `dotenv` | look for a crate, or write the part you need | `payload-cloud/config.ts`, `plugin-cloud-storage/buildPluginCloudStorageIntConfig.ts`, `plugin-import-export/config.ts`, 16 other files |
| `drizzle-orm` | queries with `sql` are converted, write others in SQL | `__helpers/shared/clearAndSeed/snapshot.ts`, `database/row-id-migration/config.ts` |
| `http-status` | look for a crate, or write the part you need | `__helpers/shared/clearAndSeed/reInitEndpoint.ts`, `__helpers/shared/sdk/endpoint.ts` |
| `node:crypto` | hashes, signatures and random values are in `cargohold::js` | `__helpers/shared/proveSourceHashTransformer.ts`, `auth-session/testOAuthSessionStore.ts`, `database/getConfig.ts`, 2 other files |
| `node:fs` | part of Node, use Rust's standard library | `__helpers/shared/clearAndSeed/seed.ts`, `__helpers/shared/removeFiles.ts`, `dbAdapters.ts`, 8 other files |
| `node:os` | part of Node, use Rust's standard library | `__helpers/shared/clearAndSeed/seed.ts` |
| `node:path` | the most used functions are in `cargohold::js`, others are listed as left to do | `__helpers/shared/clearAndSeed/getUploadDirectories.ts`, `__helpers/shared/clearAndSeed/seed.ts`, `__helpers/shared/getTestSuiteDir.ts`, 177 other files |
| `node:url` | part of Node, use Rust's standard library | `_community/config.ts`, `a11y/config.ts`, `access-control/getConfig.ts`, 171 other files |
| `nodemailer` | `cargohold::smtp_email` sends the emails | `email-nodemailer/config.ts` |
| `qs-esm` | look for a crate, or write the part you need | `__helpers/shared/clearAndSeed/reInitEndpoint.ts`, `__helpers/shared/clearAndSeed/reInitializeDB.ts`, `field-error-states/collections/PrevValue/index.ts` |
| `sharp` | look for a crate, or write the part you need | `__helpers/shared/mediaSharpTransformer.ts`, `admin/config.ts`, `buildConfigWithDefaults.ts`, 6 other files |
| `uuid` | the most used functions are in `cargohold::js`, others are listed as left to do | `auth/seed.ts` |
| `zod` | schemas are in `cargohold::js`, the few that are not are listed as left to do | `plugin-mcp/config.ts` |
