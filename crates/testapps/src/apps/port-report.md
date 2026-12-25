# What was ported

Written by `cargohold-port`, do not edit.

| | Converted |
| --- | --- |
| Apps | 139 |
| Collections | 993 |
| Globals | 125 |
| Blocks | 314 |
| Fields | 5423 |
| Endpoints | 35 |
| Functions | 1123 of 1419 |
| Functions of up to 15 lines without a package, a promise or a call of Payload | 1109 of 1273 |

## Left to do

- 2 times: has an unknown form
- 176 times: has no counterpart yet
- 57 times: is not ported
- 296 times: needs to be written by hand

### a11y/collections/posts

- `body: editor (lexicalEditor)` has no counterpart yet, `a11y/collections/Posts/index.ts:281`
- `content: editor (lexicalEditor)` has no counterpart yet, `a11y/collections/Posts/index.ts:200`
- `posts_url` needs to be written by hand because it uses `process`, `a11y/collections/Posts/index.ts:21`

### a11y/config

- `editor (lexicalEditor)` has no counterpart yet, `a11y/config.ts:105`
- `plugins (seoPlugin)` is not ported, `a11y/config.ts:135`
- `upload.transformers` has no counterpart yet, `a11y/config.ts:44`

### access_control/collections/owned_documents

- `content: editor (lexicalEditor)` has no counterpart yet, `access-control/collections/OwnedDocuments/index.ts:90`

### access_control/collections/regression_1

- `art: editor (lexicalEditor)` has no counterpart yet, `access-control/collections/Regression-1/index.ts:91`
- `rich_text1: editor (lexicalEditor)` has no counterpart yet, `access-control/collections/Regression-1/index.ts:19`
- `rich_text2: editor (lexicalEditor)` has no counterpart yet, `access-control/collections/Regression-1/index.ts:36`
- `rich_text3: editor (lexicalEditor)` has no counterpart yet, `access-control/collections/Regression-1/index.ts:48`
- `rich_text4: editor (lexicalEditor)` has no counterpart yet, `access-control/collections/Regression-1/index.ts:62`
- `rich_text5: editor (lexicalEditor)` has no counterpart yet, `access-control/collections/Regression-1/index.ts:74`
- `rich_text6: editor (lexicalEditor)` has no counterpart yet, `access-control/collections/Regression-1/index.ts:105`
- `rich_text7: editor (lexicalEditor)` has no counterpart yet, `access-control/collections/Regression-1/index.ts:119`

### access_control/collections/regression_2

- `rich_text1: editor (lexicalEditor)` has no counterpart yet, `access-control/collections/Regression-2/index.ts:15`
- `rich_text2: editor (lexicalEditor)` has no counterpart yet, `access-control/collections/Regression-2/index.ts:33`

### access_control/config_postgreslogs

- `db (postgresAdapter)` has no counterpart yet, `access-control/config.postgreslogs.ts:21`

### access_control/get_config

- `doc_level_access_before_delete` needs to be written by hand because it calls `beforeDeleteCalls.push`, `access-control/getConfig.ts:734`
- `inherited_read_versions_read_access` needs to be written by hand because it uses the variable `inheritedReadVersionsAllowedID`, which changes, `access-control/getConfig.ts:885`
- `parent_field_read_access` needs to be written by hand because it waits for `new Promise((resolve) => setTimeout(reso…`, `access-control/getConfig.ts:1068`
- `parent_field_update_access` needs to be written by hand because it waits for `new Promise((resolve) => setTimeout(reso…`, `access-control/getConfig.ts:1073`
- `read_versions` needs to be written by hand because it uses the variable `inheritedReadVersionsAllowedVersionID`, which changes, `access-control/getConfig.ts:123`
- `test_read_access` needs to be written by hand because it waits for `payload.findGlobal({ slug: 'settings', o…`, `access-control/getConfig.ts:1270`
- `use_request_headers_access` needs to be written by hand because it calls `requestHeaders.get`, `access-control/getConfig.ts:92`
- `users_admin_access` needs to be written by hand because it creates `new Promise((resolve) => {`, `access-control/getConfig.ts:149`

### admin/collections/format_doc_url

- `format_doc_url_format_doc_url` needs to be written by hand because it reads `viewType`, `admin/collections/FormatDocURL/index.ts:15`

### admin/collections/fully_featured

- `content: editor (lexicalEditor)` has no counterpart yet, `admin/collections/FullyFeatured.ts:42`
- `rich_text: editor (lexicalEditor)` has no counterpart yet, `admin/collections/FullyFeatured.ts:73`

### admin/collections/no_api_view

- `a function in data` is not ported, `admin/collections/NoApiView.ts:12`

### admin/collections/posts

- `rich_text: editor (lexicalEditor)` has no counterpart yet, `admin/collections/Posts.ts:111`

### admin/config

- `upload.transformers` has no counterpart yet, `admin/config.ts:321`

### admin/globals/no_api_view

- `a function in data` is not ported, `admin/globals/NoApiView.ts:9`

### admin_bar/config

- `upload.transformers` has no counterpart yet, `admin-bar/config.ts:17`

### auth/api_key/collections/api_keys

- `api_keys_after_read` needs to be written by hand because it reads `fallbackLocale`, `auth/api-key/collections/APIKeys.ts:31`

### auth/config

- `password_validate` needs to be written by hand because it uses `/\d/`, `auth/config.ts:328`

### auth/custom_strategy/config

- `custom_authentication_strategy` needs to be written by hand because it takes `AuthStrategyArgs`, `auth/custom-strategy/config.ts:12`

### auth/jwt/collections/jwt_users

- `jwt_users_after_read` needs to be written by hand because it reads `fallbackLocale`, `auth/jwt/collections/JWTUsers.ts:30`

### auth/removed_token/config

- `refresh_with_provider_cookie` needs to be written by hand because it takes `RefreshHookArgs`, `auth/removed-token/config.ts:12`

### auth_session/test_o_auth_provider

- `advance_test_o_auth_session_clock_handler` needs to be written by hand because it waits for `readNonNegativeTimeValue({ key: 'duratio…`, `auth-session/testOAuthProvider.ts:302`
- `arm_provider_refresh_barrier_handler` needs to be written by hand because it reads `json`, `auth-session/testOAuthProvider.ts:329`
- `authenticate_test_o_auth_session` needs to be written by hand because it takes `AuthStrategyArgs`, `auth-session/testOAuthProvider.ts:146`
- `expose_test_o_auth_session_expiration` needs to be written by hand because it takes `MeHookArgs`, `auth-session/testOAuthProvider.ts:185`
- `login_test_o_auth_session_handler` needs to be written by hand because it waits for `req.payload.find({`, `auth-session/testOAuthProvider.ts:273`
- `read_provider_refresh_barrier_handler` needs to be written by hand because it calls `providerRefreshBarrier.read`, `auth-session/testOAuthProvider.ts:353`
- `release_provider_refresh_barrier_handler` needs to be written by hand because it calls `providerRefreshBarrier.release`, `auth-session/testOAuthProvider.ts:359`
- `reset_test_o_auth_session_handler` needs to be written by hand because it waits for `readNonNegativeTimeValue({ key: 'nowMs',…`, `auth-session/testOAuthProvider.ts:254`
- `revoke_test_o_auth_session_after_logout` needs to be written by hand because it calls `refreshedSessionsByRequestHeaders.delete`, `auth-session/testOAuthProvider.ts:244`
- `revoke_test_o_auth_session_handler` needs to be written by hand because it calls `testOAuthSessionStore.revoke`, `auth-session/testOAuthProvider.ts:319`
- `rotate_test_o_auth_session` needs to be written by hand because it takes `RefreshHookArgs`, `auth-session/testOAuthProvider.ts:208`

### authorship/config

- `created_by_before_change` needs to be written by hand because it comes from a package, `setCreatedBy of a package`
- `created_by_before_duplicate` needs to be written by hand because it comes from a package, `clearCreatedByOnDuplicate of a package`
- `created_by_before_validate` needs to be written by hand because it comes from a package, ` of a package`
- `created_by_create_access` needs to be written by hand because it comes from a package, `create of a package`
- `created_by_update_access` needs to be written by hand because it comes from a package, `update of a package`
- `updated_by_before_change` needs to be written by hand because it comes from a package, `setUpdatedBy of a package`
- `updated_by_before_duplicate` needs to be written by hand because it comes from a package, `clearUpdatedByOnDuplicate of a package`
- `updated_by_before_validate` needs to be written by hand because it comes from a package, ` of a package`
- `updated_by_create_access` needs to be written by hand because it comes from a package, `create of a package`
- `updated_by_update_access` needs to be written by hand because it comes from a package, `update of a package`

### base_path/config

- `get_custom_endpoint_handler` needs to be written by hand because it returns `new Response('Custom Endpoint Response')`, `base-path/config.ts:25`

### cli/config

- `cli` has no counterpart yet, `cli/config.ts:23`
- `custom_ids_update_access` needs to be written by hand because it reads `payload`, `cli/config.ts:108`
- `db` has no counterpart yet, `cli/config.ts:129`
- `noop_handler` needs to be written by hand because it takes `TaskArgs`, `cli/config.ts:166`
- `pages_update_access` needs to be written by hand because it reads `payload`, `cli/config.ts:34`

### collections_graphql/config

- `graphQL.queries` has no counterpart yet, `collections-graphql/config.ts:414`

### community/collections/posts

- `content: editor (lexicalEditor)` has no counterpart yet, `_community/collections/Posts/index.ts:20`

### community/config

- `editor (lexicalEditor)` has no counterpart yet, `_community/config.ts:25`
- `upload.transformers` has no counterpart yet, `_community/config.ts:34`

### config

- `cli` has no counterpart yet, `config/config.ts:16`
- `get_config_handler` needs to be written by hand because it reads `payload`, `config/config.ts:93`
- `get_greet_handler` needs to be written by hand because it creates `new URL(req.url)`, `config/config.ts:107`

### custom_graphql/config

- `graphQL.mutations` has no counterpart yet, `custom-graphql/config.ts:36`
- `graphQL.queries` has no counterpart yet, `custom-graphql/config.ts:48`

### dashboard/config

- `default_layout` needs to be written by hand because it returns `Vec<WidgetInstance>`, `dashboard/config.ts:33`

### database/config_postgreslogs

- `db (postgresAdapter)` has no counterpart yet, `database/config.postgreslogs.ts:21`

### database/get_config

- `id_before_change` needs to be written by hand because it calls `randomUUID`, `database/getConfig.ts:1044`
- `posts_before_operation` needs to be written by hand because it takes `BeforeOperationArgs`, `database/getConfig.ts:549`
- `rich_text: editor (lexicalEditor)` has no counterpart yet, `database/getConfig.ts:46`
- `select_db_name` needs to be written by hand because it takes `Option<String>`, `database/getConfig.ts:812`

### database/migrate_to_blocks_as_json/config

- `db (postgresAdapter)` has no counterpart yet, `database/migrate-to-blocks-as-json/config.ts:27`

### database/migrate_to_blocks_as_json/generated_after_migration_config

- `db (postgresAdapter)` has no counterpart yet, `database/migrate-to-blocks-as-json/GENERATED_after_migration.config.ts:22`

### database/row_id_migration/config

- `db` has no counterpart yet, `database/row-id-migration/config.ts:17`

### dataloader/config

- `rich_text: editor (lexicalEditor)` has no counterpart yet, `dataloader/config.ts:51`
- `rich_text: editor (lexicalEditor)` has no counterpart yet, `dataloader/config.ts:71`

### email/config

- `email (nodemailerAdapter)` has no counterpart yet, `email/config.ts:25`
- `upload.transformers` has no counterpart yet, `email/config.ts:31`

### email_nodemailer/config

- `email (nodemailerAdapter)` has no counterpart yet, `email-nodemailer/config.ts:21`

### email_resend/config

- `email (resendAdapter)` has no counterpart yet, `email-resend/config.ts:22`

### embed/config

- `editor (lexicalEditor)` has no counterpart yet, `embed/config.ts:21`

### endpoints/endpoints/collections

- `post_whoami_handler` needs to be written by hand because it uses `try {`, `endpoints/endpoints/collections.ts:28`

### endpoints/endpoints/globals

- `post_global_handler` needs to be written by hand because it reads `body`, `endpoints/endpoints/globals.ts:7`

### endpoints/endpoints/root

- `options_custom_cors_handler` needs to be written by hand because it sets the headers of a response, `endpoints/endpoints/root.ts:53`
- `post_path_handler` needs to be written by hand because it reads `body`, `endpoints/endpoints/root.ts:18`
- `post_root_handler` needs to be written by hand because it reads `body`, `endpoints/endpoints/root.ts:46`

### field_access_context/collections/parents

- `field_access_context_parents_before_operation` needs to be written by hand because it takes `BeforeOperationArgs`, `field-access-context/collections/Parents/index.ts:9`
- `save_instruction_before_change` needs to be written by hand because it sets `siblingData.title`, `field-access-context/collections/Parents/index.ts:42`

### field_access_context/globals/access_context_global

- `field_access_context_global_before_operation` needs to be written by hand because it takes `BeforeOperationArgs`, `field-access-context/globals/AccessContextGlobal.ts:9`

### field_access_context/shared

- `access_create_probe_create_access` needs to be written by hand because it calls `pushAccessLog`, `field-access-context/shared.ts:45`

### field_error_states/collections/prev_value

- `title_validate` needs to be written by hand because it uses `try {`, `field-error-states/collections/PrevValue/index.ts:17`

### field_paths/collections/field_paths

- `top_level_named_field_after_read` needs to be written by hand because it changes the variable `data`, `field-paths/collections/FieldPaths/index.ts:33`
- `top_level_named_field_before_change` needs to be written by hand because it changes the variable `data`, `field-paths/collections/FieldPaths/index.ts:32`
- `top_level_named_field_before_duplicate` needs to be written by hand because it changes the variable `data`, `field-paths/collections/FieldPaths/index.ts:34`
- `top_level_named_field_before_validate` needs to be written by hand because it changes the variable `data`, `field-paths/collections/FieldPaths/index.ts:31`

### fields/collections/array

- `ui_field: a function in data` is not ported, `fields/collections/Array/index.ts:37`

### fields/collections/blocks

- `blocks_with_dynamic_filter_options_filter_options` needs to be written by hand because it returns `Option<Vec<String>>`, `fields/collections/Blocks/index.ts:644`
- `rich_text: editor (lexicalEditor)` has no counterpart yet, `fields/collections/Blocks/index.ts:30`

### fields/collections/conditional_logic

- `number_field_condition` needs to be written by hand because it reads `path`, `fields/collections/ConditionalLogic/index.ts:313`

### fields/collections/custom_id_nested

- `id_default_value` needs to be written by hand because it calls `Math.floor`, `fields/collections/CustomIDNested/index.ts:22`

### fields/collections/date

- `date_with_timezone_with_disabled_columns_override_field` needs to be written by hand because it takes `Field`, `fields/collections/Date/index.ts:269`

### fields/collections/email

- `default_async_default_value` needs to be written by hand because it creates `new Promise((resolve) =>`, `fields/collections/Email/index.ts:62`

### fields/collections/radio/custom_jsx_label

- `custom_jsx_label` needs to be written by hand because it uses `(`, `fields/collections/Radio/CustomJSXLabel.tsx:1`

### fields/collections/select

- `select_async_filter_options_filter_options` needs to be written by hand because it takes `SelectFilterOptionsArgs`, `fields/collections/Select/index.ts:298`
- `select_with_filtered_options_filter_options` needs to be written by hand because it takes `SelectFilterOptionsArgs`, `fields/collections/Select/index.ts:268`

### fields/collections/select/custom_jsx_label

- `custom_jsx_label` needs to be written by hand because it uses `(`, `fields/collections/Select/CustomJSXLabel.tsx:1`

### fields/collections/tabs

- `hooks_tab_after_change` needs to be written by hand because it sets `originalDoc.hooksTab.afterChange`, `fields/collections/Tabs/index.ts:315`
- `hooks_tab_after_read` needs to be written by hand because it sets `data.hooksTab`, `fields/collections/Tabs/index.ts:321`
- `hooks_tab_before_change` needs to be written by hand because it sets `data.hooksTab`, `fields/collections/Tabs/index.ts:306`
- `hooks_tab_before_validate` needs to be written by hand because it sets `data.hooksTab`, `fields/collections/Tabs/index.ts:297`
- `rich_text: editor (lexicalEditor)` has no counterpart yet, `fields/collections/Blocks/index.ts:30`

### fields/collections/text

- `default_async_default_value` needs to be written by hand because it creates `new Promise((resolve) =>`, `fields/collections/Text/index.ts:119`
- `field_with_default_value_default_value` needs to be written by hand because it creates `new Promise((resolve) => setTimeout(() =…`, `fields/collections/Text/index.ts:136`
- `localized_custom_validate_validate` needs to be written by hand because it calls `JSON.stringify`, `fields/collections/Text/index.ts:68`

### fields/collections/textarea

- `default_async_default_value` needs to be written by hand because it creates `new Promise((resolve) =>`, `fields/collections/Textarea/index.ts:82`
- `field_with_default_value_default_value` needs to be written by hand because it creates `new Promise((resolve) => setTimeout(() =…`, `fields/collections/Textarea/index.ts:99`

### fields/config

- `admin.timezones.supportedTimezones` has an unknown form, `fields/baseConfig.ts:133`

### fields/config_blockreferences

- `admin.timezones.supportedTimezones` has an unknown form, `fields/baseConfig.ts:133`

### file_versioning/config

- `upload.transformers` has no counterpart yet, `file-versioning/config.ts:59`

### form_state/collections/autosave

- `blocks_before_change` needs to be written by hand because it calls `value.filter`, `form-state/collections/Autosave/index.tsx:66`

### form_state/collections/autosave_reorder_corruption

- `content: editor (lexicalEditor)` has no counterpart yet, `form-state/collections/AutosaveReorderCorruption/index.ts:26`

### form_state/collections/posts

- `select_with_async_filter_options_filter_options` needs to be written by hand because it takes `SelectFilterOptionsArgs`, `form-state/collections/Posts/index.ts:159`
- `sorted_blocks_before_change` needs to be written by hand because it calls `value?.slice`, `form-state/collections/Posts/index.ts:190`

### graphql/config

- `graphQL.validationRules` has no counterpart yet, `graphql/config.ts:132`

### group_by/config

- `editor (lexicalEditor)` has no counterpart yet, `group-by/config.ts:34`
- `upload.transformers` has no counterpart yet, `group-by/config.ts:39`

### helpers/shared/auto_dedupe_blocks_plugin

- `plugin` needs to be written by hand because it takes `Config`, `__helpers/shared/autoDedupeBlocksPlugin/index.ts:6`

### hmr/config

- `get_config_marker_handler` needs to be written by hand because it reads `payload`, `hmr/config.ts:22`
- `hooks.afterHotReload` has no counterpart yet, `hmr/config.ts:32`

### hooks/collections/after_operation

- `after_operation_after_operation` needs to be written by hand because it takes `AfterOperationArgs`, `hooks/collections/AfterOperation/index.ts:10`

### hooks/collections/before_operation

- `before_operation_before_operation` needs to be written by hand because it takes `BeforeOperationArgs`, `hooks/collections/BeforeOperation/index.ts:15`

### hooks/collections/context_hooks

- `context_hooks_after_change` needs to be written by hand because it waits for `req.payload.update({`, `hooks/collections/ContextHooks/index.ts:45`
- `context_hooks_before_change` needs to be written by hand because it uses `args.req.context` as a value, `hooks/collections/ContextHooks/index.ts:34`
- `context_hooks_before_operation` needs to be written by hand because it takes `BeforeOperationArgs`, `hooks/collections/ContextHooks/index.ts:14`

### hooks/collections/data

- `data_hooks_after_change` needs to be written by hand because it calls `JSON.stringify`, `hooks/collections/Data/index.ts:29`
- `data_hooks_after_operation` needs to be written by hand because it takes `AfterOperationArgs`, `hooks/collections/Data/index.ts:46`
- `data_hooks_after_read` needs to be written by hand because it calls `JSON.stringify`, `hooks/collections/Data/index.ts:39`
- `data_hooks_before_change` needs to be written by hand because it calls `JSON.stringify`, `hooks/collections/Data/index.ts:22`
- `data_hooks_before_operation` needs to be written by hand because it takes `BeforeOperationArgs`, `hooks/collections/Data/index.ts:15`
- `data_hooks_before_read` needs to be written by hand because it calls `JSON.stringify`, `hooks/collections/Data/index.ts:34`
- `field_collection_and_field_after_read` needs to be written by hand because it calls `JSON.stringify`, `hooks/collections/Data/index.ts:76`
- `field_collection_and_field_before_change` needs to be written by hand because it calls `JSON.stringify`, `hooks/collections/Data/index.ts:68`

### hooks/collections/hook

- `field_after_change_after_change` needs to be written by hand because it sets `data.fieldAfterChange`, `hooks/collections/Hook/index.ts:82`
- `field_after_read_after_read` needs to be written by hand because it sets `data.fieldAfterRead`, `hooks/collections/Hook/index.ts:101`
- `field_before_change_before_change` needs to be written by hand because it sets `data.fieldBeforeChange`, `hooks/collections/Hook/index.ts:61`
- `field_before_validate_before_validate` needs to be written by hand because it sets `data.fieldBeforeValidate`, `hooks/collections/Hook/index.ts:48`
- `hooks_after_change` needs to be written by hand because it calls `validateHookOrder`, `hooks/collections/Hook/index.ts:32`
- `hooks_after_read` needs to be written by hand because it calls `validateHookOrder`, `hooks/collections/Hook/index.ts:40`
- `hooks_before_change` needs to be written by hand because it calls `validateHookOrder`, `hooks/collections/Hook/index.ts:30`
- `hooks_before_operation` needs to be written by hand because it takes `BeforeOperationArgs`, `hooks/collections/Hook/index.ts:16`
- `hooks_before_read` needs to be written by hand because it calls `validateHookOrder`, `hooks/collections/Hook/index.ts:39`
- `hooks_before_validate` needs to be written by hand because it calls `validateHookOrder`, `hooks/collections/Hook/index.ts:29`

### hooks/collections/nested_after_change_hook

- `lexical: editor (lexicalEditor)` has no counterpart yet, `hooks/collections/NestedAfterChangeHook/index.ts:41`

### hooks/collections/transform

- `localized_transform_after_change` needs to be written by hand because it calls `validateFieldTransformAction`, `hooks/collections/Transform/index.ts:39`
- `localized_transform_after_read` needs to be written by hand because it calls `validateFieldTransformAction`, `hooks/collections/Transform/index.ts:40`
- `localized_transform_before_change` needs to be written by hand because it calls `validateFieldTransformAction`, `hooks/collections/Transform/index.ts:38`
- `localized_transform_before_validate` needs to be written by hand because it calls `validateFieldTransformAction`, `hooks/collections/Transform/index.ts:37`
- `transform_after_change` needs to be written by hand because it calls `validateFieldTransformAction`, `hooks/collections/Transform/index.ts:28`
- `transform_after_read` needs to be written by hand because it calls `validateFieldTransformAction`, `hooks/collections/Transform/index.ts:29`
- `transform_before_change` needs to be written by hand because it calls `validateFieldTransformAction`, `hooks/collections/Transform/index.ts:27`
- `transform_before_validate` needs to be written by hand because it calls `validateFieldTransformAction`, `hooks/collections/Transform/index.ts:26`

### hooks/collections/users

- `before_login_hook` needs to be written by hand because it throws an error with a computed message, `hooks/collections/Users/index.ts:10`
- `hooks_users_before_validate` needs to be written by hand because it calls `context.resetPasswordDraftCalls.push`, `hooks/collections/Users/index.ts:53`

### hooks/collections/users/after_login_hook

- `after_login_hook` needs to be written by hand because it reads `payload`, `hooks/collections/Users/afterLoginHook.ts:3`

### hooks/collections/users/me_hook

- `me_hook` needs to be written by hand because it takes `MeHookArgs`, `hooks/collections/Users/meHook.ts:3`

### hooks/collections/users/refresh_hook

- `refresh_hook` needs to be written by hand because it takes `RefreshHookArgs`, `hooks/collections/Users/refreshHook.ts:3`

### hooks/collections/value

- `slug_before_change` needs to be written by hand because it sets `siblingData.beforeChange_value`, `hooks/collections/Value/index.ts:18`
- `slug_before_validate` needs to be written by hand because it sets `siblingData.beforeValidate_value`, `hooks/collections/Value/index.ts:12`

### hooks/config

- `after_error` needs to be written by hand because it returns `Option<AfterErrorResult>`, `hooks/config.ts:71`
- `after_init` needs to be written by hand because it takes `Cms`, `hooks/config.ts:73`

### hooks/globals/data

- `data_hooks_global_after_change` needs to be written by hand because it calls `JSON.stringify`, `hooks/globals/Data/index.ts:38`
- `data_hooks_global_after_read` needs to be written by hand because it calls `JSON.stringify`, `hooks/globals/Data/index.ts:25`
- `data_hooks_global_before_change` needs to be written by hand because it calls `JSON.stringify`, `hooks/globals/Data/index.ts:13`
- `data_hooks_global_before_read` needs to be written by hand because it calls `JSON.stringify`, `hooks/globals/Data/index.ts:20`
- `field_global_and_field_after_read` needs to be written by hand because it calls `JSON.stringify`, `hooks/globals/Data/index.ts:67`
- `field_global_and_field_before_change` needs to be written by hand because it calls `JSON.stringify`, `hooks/globals/Data/index.ts:58`

### joins/collections/categories

- `join_with_error_before_validate` needs to be written by hand because it throws an error with a computed message, `joins/collections/Categories.ts:207`

### joins/collections/operator_handler_joins

- `title: a function in data` is not ported, `joins/collections/OperatorHandlerJoins.ts:41`
- `title: a function in data` is not ported, `joins/collections/OperatorHandlerJoins.ts:65`

### joins/config

- `db (postgresAdapter)` has no counterpart yet, `joins/config.ts:94`

### lexical/collections/array

- `ui_field: a function in data` is not ported, `lexical/collections/Array/index.ts:37`

### lexical/collections/lexical

- `lexical_with_blocks_markdown_after_read` needs to be written by hand because it uses `try {`, `lexical/collections/Lexical/index.ts:411`

### lexical/collections/lexical/blocks

- `rich_text: editor (lexicalEditor)` has no counterpart yet, `lexical/collections/Lexical/blocks.ts:313`
- `rich_text: editor (lexicalEditor)` has no counterpart yet, `lexical/collections/Lexical/blocks.ts:389`
- `rich_text_field: editor (lexicalEditor)` has no counterpart yet, `lexical/collections/Lexical/blocks.ts:272`
- `test2_after_read` needs to be written by hand because it waits for `asyncFunction(value)`, `lexical/collections/Lexical/blocks.ts:152`

### lexical/collections/lexical_access_control

- `rich_text: editor (lexicalEditor)` has no counterpart yet, `lexical/collections/LexicalAccessControl/index.ts:24`

### lexical/collections/lexical_autosave

- `rich_text: editor (lexicalEditor)` has no counterpart yet, `lexical/collections/LexicalAutosave/index.ts:35`

### lexical/collections/lexical_autosave_block

- `content: editor (lexicalEditor)` has no counterpart yet, `lexical/collections/LexicalAutosaveBlock/index.ts:20`

### lexical/collections/lexical_benchmark

- `rich_text: editor (lexicalEditor)` has no counterpart yet, `lexical/collections/LexicalBenchmark/index.ts:25`

### lexical/collections/lexical_copy_paste

- `source_block: editor (lexicalEditor)` has no counterpart yet, `lexical/collections/LexicalCopyPaste/index.ts:69`
- `source_reference: editor (lexicalEditor)` has no counterpart yet, `lexical/collections/LexicalCopyPaste/index.ts:69`
- `target: editor (lexicalEditor)` has no counterpart yet, `lexical/collections/LexicalCopyPaste/index.ts:31`

### lexical/collections/lexical_custom_cell

- `rich_text_field: editor (lexicalEditor)` has no counterpart yet, `lexical/collections/LexicalCustomCell/index.ts:27`

### lexical/collections/lexical_fully_featured

- `return_null_items_for_block_state_regression` needs to be written by hand because it calls `setNullItems`, `lexical/collections/_LexicalFullyFeatured/index.ts:21`
- `rich_text: editor (lexicalEditor)` has no counterpart yet, `lexical/collections/_LexicalFullyFeatured/index.ts:60`

### lexical/collections/lexical_heading_feature

- `rich_text: editor (lexicalEditor)` has no counterpart yet, `lexical/collections/LexicalHeadingFeature/index.ts:17`

### lexical/collections/lexical_in_block

- `content: editor (lexicalEditor)` has no counterpart yet, `lexical/collections/LexicalInBlock/index.ts:11`
- `lexical: editor (lexicalEditor)` has no counterpart yet, `lexical/collections/LexicalInBlock/index.ts:45`

### lexical/collections/lexical_jsx_converter

- `rich_text: editor (lexicalEditor)` has no counterpart yet, `lexical/collections/LexicalJSXConverter/index.ts:13`

### lexical/collections/lexical_link_feature

- `rich_text: editor (lexicalEditor)` has no counterpart yet, `lexical/collections/LexicalLinkFeature/index.ts:29`

### lexical/collections/lexical_lists_feature

- `only_ordered_list: editor (lexicalEditor)` has no counterpart yet, `lexical/collections/LexicalListsFeature/index.ts:24`

### lexical/collections/lexical_localized

- `lexical_blocks_localized: editor (lexicalEditor)` has no counterpart yet, `lexical/collections/LexicalLocalized/index.ts:77`
- `lexical_blocks_sub_localized: editor (lexicalEditor)` has no counterpart yet, `lexical/collections/LexicalLocalized/index.ts:29`

### lexical/collections/lexical_nested_blocks

- `rich_text: editor (lexicalEditor)` has no counterpart yet, `lexical/collections/LexicalNestedBlocks/index.ts:45`

### lexical/collections/lexical_object_reference_bug

- `lexical_editor: editor (lexicalEditor)` has no counterpart yet, `lexical/collections/LexicalObjectReferenceBug/index.ts:20`

### lexical/collections/lexical_relationships

- `rich_text2: editor (lexicalEditor)` has no counterpart yet, `lexical/collections/LexicalRelationships/index.ts:38`
- `rich_text3: editor (lexicalEditor)` has no counterpart yet, `lexical/collections/LexicalRelationships/index.ts:45`
- `rich_text: editor (lexicalEditor)` has no counterpart yet, `lexical/collections/LexicalRelationships/index.ts:23`
- `rich_text_localized: editor (lexicalEditor)` has no counterpart yet, `lexical/collections/LexicalRelationships/index.ts:58`

### lexical/collections/lexical_slug_field_name_collision

- `collision: editor (lexicalEditor)` has no counterpart yet, `lexical/collections/LexicalSlugFieldNameCollision/index.ts:18`

### lexical/collections/lexical_views

- `custom_default_view: editor (lexicalEditor)` has no counterpart yet, `lexical/collections/LexicalViews/index.ts:24`
- `vanilla_view: editor (lexicalEditor)` has no counterpart yet, `lexical/collections/LexicalViews/index.ts:38`

### lexical/collections/lexical_views_frontend

- `custom_frontend_views: editor (lexicalEditor)` has no counterpart yet, `lexical/collections/LexicalViewsFrontend/index.ts:25`

### lexical/collections/lexical_views_nested

- `parent_rich_text: editor (lexicalEditor)` has no counterpart yet, `lexical/collections/LexicalViewsNested/index.ts:24`

### lexical/collections/lexical_views_provider

- `rich_text_field: editor (lexicalEditor)` has no counterpart yet, `lexical/collections/LexicalViewsProvider/index.ts:25`

### lexical/collections/lexical_views_provider_default

- `rich_text_field: editor (lexicalEditor)` has no counterpart yet, `lexical/collections/LexicalViewsProviderDefault/index.ts:30`

### lexical/collections/lexical_views_provider_fallback

- `rich_text_field: editor (lexicalEditor)` has no counterpart yet, `lexical/collections/LexicalViewsProviderFallback/index.ts:36`

### lexical/collections/on_demand_outside_form

- `hidden_anchor: editor (lexicalEditor)` has no counterpart yet, `lexical/collections/OnDemandOutsideForm/index.ts:20`

### lexical/collections/rich_text

- `lexical: editor (lexicalEditor)` has no counterpart yet, `lexical/collections/RichText/index.ts:115`
- `lexical_custom_fields: editor (lexicalEditor)` has no counterpart yet, `lexical/collections/RichText/index.ts:33`
- `lexical_custom_fields_html_after_read` needs to be written by hand because it comes from a package, ` of a package`
- `lexical_custom_fields_html_before_change` needs to be written by hand because it comes from a package, ` of a package`

### lexical/collections/text

- `default_async_default_value` needs to be written by hand because it creates `new Promise((resolve) =>`, `lexical/collections/Text/index.ts:92`
- `field_with_default_value_default_value` needs to be written by hand because it creates `new Promise((resolve) => setTimeout(() =…`, `lexical/collections/Text/index.ts:109`

### lexical/config

- `lexical_simple: editor (lexicalEditor)` has no counterpart yet, `lexical/collections/Lexical/index.ts:345`
- `lexical_with_blocks: editor (lexicalEditor)` has no counterpart yet, `lexical/collections/Lexical/index.ts:389`

### lexical/config_blockreferences

- `lexical_simple: editor (lexicalEditor)` has no counterpart yet, `lexical/collections/Lexical/index.ts:345`
- `lexical_with_blocks: editor (lexicalEditor)` has no counterpart yet, `lexical/collections/Lexical/index.ts:389`

### lexical/globals/tabs_with_rich_text

- `rt1: editor (lexicalEditor)` has no counterpart yet, `lexical/globals/TabsWithRichText.ts:30`
- `rt2: editor (lexicalEditor)` has no counterpart yet, `lexical/globals/TabsWithRichText.ts:44`

### lexical_mdx/collections/posts

- `rich_text: editor (lexicalEditor)` has no counterpart yet, `lexical-mdx/collections/Posts/index.ts:63`
- `rich_text_unconverted: editor (lexicalEditor)` has no counterpart yet, `lexical-mdx/collections/Posts/index.ts:86`

### lexical_mdx/config

- `editor (lexicalEditor)` has no counterpart yet, `lexical-mdx/config.ts:42`
- `upload.transformers` has no counterpart yet, `lexical-mdx/config.ts:19`

### lexical_mdx/mdx/hooks

- `load_mdx_after_read` needs to be written by hand because it calls `mdxToEditorJSON`, `lexical-mdx/mdx/hooks.ts:150`
- `save_mdx_before_change` needs to be written by hand because it calls `editorJSONToMDX`, `lexical-mdx/mdx/hooks.ts:74`

### live_preview/blocks/archive_block

- `intro_content: editor (lexicalEditor)` has no counterpart yet, `live-preview/blocks/ArchiveBlock/index.ts:16`

### live_preview/blocks/call_to_action

- `rich_text: editor (lexicalEditor)` has no counterpart yet, `live-preview/blocks/CallToAction/index.ts:20`

### live_preview/blocks/content

- `rich_text: editor (lexicalEditor)` has no counterpart yet, `live-preview/blocks/Content/index.ts:36`

### live_preview/collections/pages

- `rich_text_lexical: editor (lexicalEditor)` has no counterpart yet, `live-preview/collections/Pages.ts:92`
- `rich_text_lexical_localized: editor (lexicalEditor)` has no counterpart yet, `live-preview/collections/Pages.ts:104`

### live_preview/fields/hero

- `rich_text: editor (lexicalEditor)` has no counterpart yet, `live-preview/fields/hero.ts:35`

### live_preview/utilities/format_live_preview_url

- `format_live_preview_url` needs to be written by hand because it uses `try {`, `live-preview/utilities/formatLivePreviewURL.ts:3`

### localization/collections/rich_text

- `lexical: editor (lexicalEditor)` has no counterpart yet, `localization/collections/RichText/index.ts:14`

### localization/config

- `filter_available_locales` needs to be written by hand because it takes `FilterLocalesArgs`, `localization/config.ts:820`
- `publication_async_field_hook_before_operation` needs to be written by hand because it takes `BeforeOperationArgs`, `localization/config.ts:566`
- `publication_before_operation_before_operation` needs to be written by hand because it takes `BeforeOperationArgs`, `localization/config.ts:531`
- `publication_before_operation_global_before_operation` needs to be written by hand because it takes `BeforeOperationArgs`, `localization/config.ts:722`
- `publication_sanitize_global_before_operation` needs to be written by hand because it takes `BeforeOperationArgs`, `localization/config.ts:743`
- `title_before_change` needs to be written by hand because it waits for `new Promise((resolve) => setTimeout(reso…`, `localization/config.ts:552`

### payload_cloud/config

- `plugins (payloadCloudPlugin)` is not ported, `payload-cloud/config.ts:30`
- `upload.transformers` has no counterpart yet, `payload-cloud/config.ts:36`

### plugin_cloud_storage/collections/unversioned_cloud_media

- `unversioned_cloud_media_after_change` needs to be written by hand because it reads `afterChange` of `versionedCloudFailure`, `plugin-cloud-storage/collections/UnversionedCloudMedia.ts:12`

### plugin_cloud_storage/collections/versioned_cloud_media

- `versioned_cloud_media_after_change` needs to be written by hand because it uses `versionedCloudCalls.afterChanges += 1`, `plugin-cloud-storage/collections/VersionedCloudMedia.ts:17`

### plugin_cloud_storage/config

- `plugins (cloudStoragePlugin)` is not ported, `plugin-cloud-storage/buildPluginCloudStorageIntConfig.ts:190`
- `plugins (cloudStoragePlugin)` is not ported, `plugin-cloud-storage/buildPluginCloudStorageIntConfig.ts:199`
- `plugins (cloudStoragePlugin)` is not ported, `plugin-cloud-storage/buildPluginCloudStorageIntConfig.ts:248`
- `storage` has no counterpart yet, `plugin-cloud-storage/buildPluginCloudStorageIntConfig.ts:294`
- `upload.transformers` has no counterpart yet, `plugin-cloud-storage/buildPluginCloudStorageIntConfig.ts:300`

### plugin_cloud_storage/config_composite_prefixes

- `plugins (cloudStoragePlugin)` is not ported, `plugin-cloud-storage/buildPluginCloudStorageIntConfig.ts:190`
- `plugins (cloudStoragePlugin)` is not ported, `plugin-cloud-storage/buildPluginCloudStorageIntConfig.ts:199`
- `plugins (cloudStoragePlugin)` is not ported, `plugin-cloud-storage/buildPluginCloudStorageIntConfig.ts:248`
- `storage` has no counterpart yet, `plugin-cloud-storage/buildPluginCloudStorageIntConfig.ts:294`
- `upload.transformers` has no counterpart yet, `plugin-cloud-storage/buildPluginCloudStorageIntConfig.ts:300`

### plugin_cloud_storage/r2

- `post_storage_r2_multi_part_upload_handler` needs to be written by hand because it reads `bucket` of `r2TestStorage`, `plugin-cloud-storage/r2.ts:11`

### plugin_ecommerce/config

- `plugins (ecommercePlugin)` is not ported, `plugin-ecommerce/config.ts:45`

### plugin_form_builder/config

- `editor (lexicalEditor)` has no counterpart yet, `plugin-form-builder/config.ts:59`
- `plugins (formBuilderPlugin)` is not ported, `plugin-form-builder/config.ts:67`

### plugin_import_export/collections/pages

- `custom: a function in data` is not ported, `plugin-import-export/collections/Pages.ts:138`
- `custom: a function in data` is not ported, `plugin-import-export/collections/Pages.ts:34`
- `custom_rel_id_name: a function in data` is not ported, `plugin-import-export/collections/Pages.ts:89`
- `custom_rel_name_email: a function in data` is not ported, `plugin-import-export/collections/Pages.ts:72`
- `custom_relationship: a function in data` is not ported, `plugin-import-export/collections/Pages.ts:48`
- `tab_to_csv: a function in data` is not ported, `plugin-import-export/collections/Pages.ts:160`
- `tab_to_csv: a function in data` is not ported, `plugin-import-export/collections/Pages.ts:182`

### plugin_import_export/collections/posts_with_column_map

- `shared_name: a function in data` is not ported, `plugin-import-export/collections/PostsWithColumnMap.ts:31`

### plugin_import_export/collections/posts_with_field_hooks

- `body: a function in data` is not ported, `plugin-import-export/collections/PostsWithFieldHooks.ts:133`
- `collapsible_field: a function in data` is not ported, `plugin-import-export/collections/PostsWithFieldHooks.ts:199`
- `custom_export: a function in data` is not ported, `plugin-import-export/collections/PostsWithFieldHooks.ts:42`
- `custom_import: a function in data` is not ported, `plugin-import-export/collections/PostsWithFieldHooks.ts:57`
- `deep_field: a function in data` is not ported, `plugin-import-export/collections/PostsWithFieldHooks.ts:84`
- `email: a function in data` is not ported, `plugin-import-export/collections/PostsWithFieldHooks.ts:12`
- `may_crash: a function in data` is not ported, `plugin-import-export/collections/PostsWithFieldHooks.ts:153`
- `note: a function in data` is not ported, `plugin-import-export/collections/PostsWithFieldHooks.ts:108`
- `row_field: a function in data` is not ported, `plugin-import-export/collections/PostsWithFieldHooks.ts:178`
- `sibling_echo: a function in data` is not ported, `plugin-import-export/collections/PostsWithFieldHooks.ts:242`
- `slug_from_title: a function in data` is not ported, `plugin-import-export/collections/PostsWithFieldHooks.ts:222`

### plugin_import_export/collections/posts_with_hooks

- `email: a function in data` is not ported, `plugin-import-export/collections/PostsWithHooks.ts:28`

### plugin_import_export/config

- `jobs_collection_overrides` needs to be written by hand because it takes `Collection`, `plugin-import-export/config.ts:125`
- `plugins (importExportPlugin)` is not ported, `plugin-import-export/config.ts:145`
- `storage` has no counterpart yet, `plugin-import-export/config.ts:410`

### plugin_mcp/collections/media

- `upload.uploadInstructions` has no counterpart yet, `plugin-mcp/collections/Media.ts:23`

### plugin_mcp/collections/pages

- `pages_update_access` needs to be written by hand because it reads `payload`, `plugin-mcp/collections/Pages.ts:11`

### plugin_mcp/config

- `plugins (mcpPlugin)` is not ported, `plugin-mcp/config.ts:90`
- `plugins` is not ported, `plugin-mcp/config.ts:66`

### plugin_multi_tenant/collections/menu_items

- `collection_tenant_read_access` needs to be written by hand because it calls `getUserTenantIDs`, `plugin-multi-tenant/collections/MenuItems.ts:7`
- `collection_tenant_update_and_delete_access` needs to be written by hand because it calls `getUserTenantIDs`, `plugin-multi-tenant/collections/MenuItems.ts:46`
- `content: editor (lexicalEditor)` has no counterpart yet, `plugin-multi-tenant/collections/MenuItems.ts:99`

### plugin_multi_tenant/collections/tenants

- `tenant_access` needs to be written by hand because it calls `(`, `plugin-multi-tenant/collections/Tenants.ts:5`

### plugin_multi_tenant/config

- `plugins (multiTenantPlugin)` is not ported, `plugin-multi-tenant/config.base.ts:102`

### plugin_multi_tenant/config_base

- `filter_available_locales` needs to be written by hand because it takes `FilterLocalesArgs`, `plugin-multi-tenant/config.base.ts:165`
- `post_unassign_tenant_id_handler` needs to be written by hand because it waits for `req.payload.db.updateOne({`, `plugin-multi-tenant/config.base.ts:88`

### plugin_multi_tenant/config_conditional_provider

- `plugins (multiTenantPlugin)` is not ported, `plugin-multi-tenant/config.base.ts:102`

### plugin_nested_docs/collections/populate_full_title

- `populate_full_title` needs to be written by hand because it calls `generateFullTitle`, `plugin-nested-docs/collections/populateFullTitle.ts:16`

### plugin_nested_docs/config

- `plugins (nestedDocsPlugin)` is not ported, `plugin-nested-docs/config.ts:29`
- `plugins (nestedDocsPlugin)` is not ported, `plugin-nested-docs/config.ts:34`

### plugin_redirects/config

- `plugins (redirectsPlugin)` is not ported, `plugin-redirects/config.ts:53`

### plugin_search/config

- `plugins (searchPlugin)` is not ported, `plugin-search/config.ts:120`
- `plugins (searchPlugin)` is not ported, `plugin-search/config.ts:62`

### plugin_sentry/config

- `plugins (sentryPlugin)` is not ported, `plugin-sentry/config.ts:37`

### plugin_seo/collections/pages

- `featured_media_after_change` needs to be written by hand because it adds `((req.context.identicalCount as number) …`, `plugin-seo/collections/Pages.ts:64`

### plugin_seo/config

- `plugins (seoPlugin)` is not ported, `plugin-seo/config.ts:80`

### plugin_stripe/config

- `plugins (stripePlugin)` is not ported, `plugin-stripe/config.ts:35`

### plugins/config

- `plugin` needs to be written by hand because it takes `Config`, `plugins/config.ts:102`
- `plugins` is not ported, `plugins/config.ts:101`

### query_presets/config

- `filter_constraints` needs to be written by hand because it takes `FilterConstraintsArgs`, `query-presets/config.ts:75`

### queues/config

- `editor (lexicalEditor)` has no counterpart yet, `queues/getConfig.ts:118`
- `external_task_handler` needs to be written by hand, `runners/externalTask.ts#externalTaskHandler`
- `external_workflow_handler` needs to be written by hand, `runners/externalWorkflow.ts#externalWorkflowHandler`
- `update_post_json_workflow_handler` needs to be written by hand, `queues/workflows/updatePostJSON.ts:19`

### queues/config_crash_worker

- `db (sqliteAdapter)` has no counterpart yet, `queues/config.crashWorker.ts:17`
- `editor (lexicalEditor)` has no counterpart yet, `queues/config.crashWorker.ts:15`
- `external_task_handler` needs to be written by hand, `runners/externalTask.ts#externalTaskHandler`
- `external_workflow_handler` needs to be written by hand, `runners/externalWorkflow.ts#externalWorkflowHandler`
- `update_post_json_workflow_handler` needs to be written by hand, `queues/workflows/updatePostJSON.ts:19`

### queues/config_postgreslogs

- `db (postgresAdapter)` has no counterpart yet, `queues/config.postgreslogs.ts:21`
- `editor (lexicalEditor)` has no counterpart yet, `queues/config.postgreslogs.ts:19`
- `external_task_handler` needs to be written by hand, `runners/externalTask.ts#externalTaskHandler`
- `external_workflow_handler` needs to be written by hand, `runners/externalWorkflow.ts#externalWorkflowHandler`
- `update_post_json_workflow_handler` needs to be written by hand, `queues/workflows/updatePostJSON.ts:19`

### queues/config_schedules

- `editor (lexicalEditor)` has no counterpart yet, `queues/config.schedules.ts:11`
- `external_task_handler` needs to be written by hand, `runners/externalTask.ts#externalTaskHandler`
- `external_workflow_handler` needs to be written by hand, `runners/externalWorkflow.ts#externalWorkflowHandler`
- `update_post_json_workflow_handler` needs to be written by hand, `queues/workflows/updatePostJSON.ts:19`

### queues/config_schedules_autocron

- `editor (lexicalEditor)` has no counterpart yet, `queues/config.schedules-autocron.ts:11`
- `external_task_handler` needs to be written by hand, `runners/externalTask.ts#externalTaskHandler`
- `external_workflow_handler` needs to be written by hand, `runners/externalWorkflow.ts#externalWorkflowHandler`
- `update_post_json_workflow_handler` needs to be written by hand, `queues/workflows/updatePostJSON.ts:19`

### queues/get_config

- `jobs_collection_overrides` needs to be written by hand because it takes `Collection`, `queues/getConfig.ts:130`
- `posts_after_change` needs to be written by hand because it waits for `req.payload.jobs.queue({`, `queues/getConfig.ts:88`

### queues/runners/update_post

- `update_post_step1` needs to be written by hand because it takes `TaskArgs`, `queues/runners/updatePost.ts:3`
- `update_post_step2` needs to be written by hand because it takes `TaskArgs`, `queues/runners/updatePost.ts:28`

### queues/tasks/create_simple_retries0_task

- `create_simple_retries0_handler` needs to be written by hand because it takes `TaskArgs`, `queues/tasks/CreateSimpleRetries0Task.ts:24`

### queues/tasks/create_simple_retries_undefined_task

- `create_simple_retries_undefined_handler` needs to be written by hand because it takes `TaskArgs`, `queues/tasks/CreateSimpleRetriesUndefinedTask.ts:23`

### queues/tasks/create_simple_task

- `create_simple_handler` needs to be written by hand because it takes `TaskArgs`, `queues/tasks/CreateSimpleTask.ts:24`

### queues/tasks/create_simple_with_duplicate_message_task

- `create_simple_with_duplicate_message_handler` needs to be written by hand because it takes `TaskArgs`, `queues/tasks/CreateSimpleWithDuplicateMessageTask.ts:25`

### queues/tasks/do_nothing_task

- `do_nothing_task_handler` needs to be written by hand because it takes `TaskArgs`, `queues/tasks/DoNothingTask.ts:15`

### queues/tasks/every_second_max2_task

- `every_second_max2_after_schedule` needs to be written by hand because it takes `AfterScheduleArgs`, `queues/tasks/EverySecondMax2Task.ts:31`
- `every_second_max2_before_schedule` needs to be written by hand because it takes `BeforeScheduleArgs`, `queues/tasks/EverySecondMax2Task.ts:14`
- `every_second_max2_handler` needs to be written by hand because it takes `TaskArgs`, `queues/tasks/EverySecondMax2Task.ts:53`

### queues/tasks/every_second_task

- `every_second_after_schedule` needs to be written by hand because it takes `AfterScheduleArgs`, `queues/tasks/EverySecondTask.ts:18`
- `every_second_before_schedule` needs to be written by hand because it takes `BeforeScheduleArgs`, `queues/tasks/EverySecondTask.ts:9`
- `every_second_handler` needs to be written by hand because it takes `TaskArgs`, `queues/tasks/EverySecondTask.ts:40`

### queues/tasks/self_cancel_task

- `self_cancel_handler` needs to be written by hand because it takes `TaskArgs`, `queues/tasks/SelfCancelTask.ts:15`

### queues/tasks/throw_error_task

- `throw_error_handler` needs to be written by hand because it takes `TaskArgs`, `queues/tasks/ThrowErrorTask.ts:8`

### queues/workflows/exclusive_concurrency

- `exclusive_concurrency_handler` needs to be written by hand because it takes `WorkflowArgs`, `queues/workflows/exclusiveConcurrency.ts:25`

### queues/workflows/fails_immediately

- `fails_immediately_handler` needs to be written by hand because it takes `WorkflowArgs`, `queues/workflows/failsImmediately.ts:7`

### queues/workflows/fast_parallel_task_workflow

- `fast_parallel_task_handler` needs to be written by hand because it takes `WorkflowArgs`, `queues/workflows/fastParallelTaskWorkflow.ts:12`

### queues/workflows/inline_task_test

- `inline_task_test_handler` needs to be written by hand because it takes `WorkflowArgs`, `queues/workflows/inlineTaskTest.ts:12`

### queues/workflows/inline_task_test_delayed

- `inline_task_test_delayed_handler` needs to be written by hand because it takes `WorkflowArgs`, `queues/workflows/inlineTaskTestDelayed.ts:12`

### queues/workflows/long_running

- `long_running_handler` needs to be written by hand because it takes `WorkflowArgs`, `queues/workflows/longRunning.ts:16`

### queues/workflows/no_concurrency

- `no_concurrency_handler` needs to be written by hand because it takes `WorkflowArgs`, `queues/workflows/noConcurrency.ts:23`

### queues/workflows/no_retries_set

- `workflow_no_retries_set_handler` needs to be written by hand because it takes `WorkflowArgs`, `queues/workflows/noRetriesSet.ts:12`

### queues/workflows/parallel_task_workflow

- `parallel_task_handler` needs to be written by hand because it takes `WorkflowArgs`, `queues/workflows/parallelTaskWorkflow.ts:12`

### queues/workflows/queue_specific_concurrency

- `queue_specific_concurrency_handler` needs to be written by hand because it takes `WorkflowArgs`, `queues/workflows/queueSpecificConcurrency.ts:25`

### queues/workflows/retries0

- `workflow_retries0_handler` needs to be written by hand because it takes `WorkflowArgs`, `queues/workflows/retries0.ts:13`

### queues/workflows/retries_backoff_test

- `retries_backoff_test_handler` needs to be written by hand because it takes `WorkflowArgs`, `queues/workflows/retriesBackoffTest.ts:12`

### queues/workflows/retries_rollback_test

- `retries_rollback_test_handler` needs to be written by hand because it takes `WorkflowArgs`, `queues/workflows/retriesRollbackTest.ts:12`

### queues/workflows/retries_test

- `retries_test_handler` needs to be written by hand because it takes `WorkflowArgs`, `queues/workflows/retriesTest.ts:12`

### queues/workflows/retries_workflow_level_test

- `retries_workflow_level_test_handler` needs to be written by hand because it takes `WorkflowArgs`, `queues/workflows/retriesWorkflowLevelTest.ts:13`

### queues/workflows/self_cancel

- `self_cancel_handler` needs to be written by hand because it takes `WorkflowArgs`, `queues/workflows/selfCancel.ts:14`

### queues/workflows/sub_task

- `sub_task_handler` needs to be written by hand because it takes `WorkflowArgs`, `queues/workflows/subTask.ts:12`

### queues/workflows/sub_task_fails

- `sub_task_fails_handler` needs to be written by hand because it takes `WorkflowArgs`, `queues/workflows/subTaskFails.ts:13`

### queues/workflows/supersedes_concurrency

- `supersedes_concurrency_handler` needs to be written by hand because it takes `WorkflowArgs`, `queues/workflows/supersedesConcurrency.ts:28`

### queues/workflows/throws_in_handler_no_retries

- `throws_in_handler_no_retries_handler` needs to be written by hand because it takes `WorkflowArgs`, `queues/workflows/throwsInHandlerNoRetries.ts:7`

### queues/workflows/throws_in_handler_retries1

- `throws_in_handler_retries1_handler` needs to be written by hand because it takes `WorkflowArgs`, `queues/workflows/throwsInHandlerRetries1.ts:7`

### queues/workflows/update_post

- `update_post_handler` needs to be written by hand because it takes `WorkflowArgs`, `queues/workflows/updatePost.ts:20`

### queues/workflows/workflow_and_tasks_retries_undefined

- `workflow_and_tasks_retries_undefined_handler` needs to be written by hand because it takes `WorkflowArgs`, `queues/workflows/workflowAndTasksRetriesUndefined.ts:13`

### queues/workflows/workflow_retries2_tasks_retries0

- `workflow_retries2_tasks_retries0_handler` needs to be written by hand because it takes `WorkflowArgs`, `queues/workflows/workflowRetries2TasksRetries0.ts:14`

### queues/workflows/workflow_retries2_tasks_retries_undefined

- `workflow_retries2_tasks_retries_undefined_handler` needs to be written by hand because it takes `WorkflowArgs`, `queues/workflows/workflowRetries2TasksRetriesUndefined.ts:14`

### select/collections/force_select

- `force_select_select` needs to be written by hand because it takes `SelectArgs`, `select/collections/ForceSelect/index.tsx:19`

### select/collections/pages

- `rich_text_lexical: editor (lexicalEditor)` has no counterpart yet, `select/collections/Pages/index.ts:76`

### select/config

- `editor (lexicalEditor)` has no counterpart yet, `select/getConfig.ts:115`

### select/config_postgreslogs

- `db (postgresAdapter)` has no counterpart yet, `select/config.postgreslogs.ts:21`
- `editor (lexicalEditor)` has no counterpart yet, `select/config.postgreslogs.ts:19`

### select/get_config

- `force_select_global_select` needs to be written by hand because it takes `SelectArgs`, `select/getConfig.ts:149`

### server_url/config

- `editor (lexicalEditor)` has no counterpart yet, `server-url/config.ts:20`

### sizes_to_variants/config

- `upload.transformers` has no counterpart yet, `sizes-to-variants/config.ts:30`

### sort/config

- `post_seed_handler` needs to be written by hand because it waits for `seedSortable(req.payload)`, `sort/config.ts:37`

### storage_azure/client_uploads/collections/media_header_only

- `media_header_only_before_validate` needs to be written by hand because it reads `name`, `storage-azure/client-uploads/collections/MediaHeaderOnly.ts:18`

### storage_azure/client_uploads/collections/media_header_only_with_sizes

- `media_header_only_with_sizes_before_validate` needs to be written by hand because it reads `name`, `storage-azure/client-uploads/collections/MediaHeaderOnlyWithSizes.ts:21`

### storage_azure/client_uploads/collections/media_with_doc_prefix

- `prefix_default_value` needs to be written by hand because it calls `Math.random`, `storage-azure/client-uploads/collections/MediaWithDocPrefix.ts:14`

### storage_azure/client_uploads/config

- `media_modify_response_headers` needs to be written by hand because it comes from a package, `modifyResponseHeaders of a package`
- `storage` has no counterpart yet, `storage-azure/client-uploads/config.ts:64`
- `upload.transformers` has no counterpart yet, `storage-azure/client-uploads/config.ts:92`

### storage_azure/config

- `storage` has no counterpart yet, `storage-azure/config.ts:49`
- `upload.transformers` has no counterpart yet, `storage-azure/config.ts:25`

### storage_azure/public_access_config

- `storage` has no counterpart yet, `storage-azure/publicAccess.config.ts:47`

### storage_azure/streaming_uploads_config

- `storage` has no counterpart yet, `storage-azure/streamingUploads.config.ts:31`

### storage_azure/upload_sessions/config

- `storage` has no counterpart yet, `storage-azure/upload-sessions/config.ts:30`

### storage_gcs/config

- `storage` has no counterpart yet, `storage-gcs/config.ts:49`
- `upload.transformers` has no counterpart yet, `storage-gcs/config.ts:25`

### storage_gcs/upload_sessions/config

- `storage` has no counterpart yet, `storage-gcs/upload-sessions/config.ts:45`

### storage_r2/config

- `storage` has no counterpart yet, `storage-r2/config.ts:48`
- `upload.transformers` has no counterpart yet, `storage-r2/config.ts:70`

### storage_r2/upload_sessions/config

- `storage` has no counterpart yet, `storage-r2/upload-sessions/config.ts:34`

### storage_s3/client_uploads/config

- `storage` has no counterpart yet, `storage-s3/client-uploads/config.ts:45`
- `upload.transformers` has no counterpart yet, `storage-s3/client-uploads/config.ts:77`

### storage_s3/collections/media_with_dynamic_prefix

- `media_with_dynamic_prefix_before_operation` needs to be written by hand because it takes `BeforeOperationArgs`, `storage-s3/collections/MediaWithDynamicPrefix.ts:18`

### storage_s3/config

- `storage` has no counterpart yet, `storage-s3/config.ts:52`
- `upload.transformers` has no counterpart yet, `storage-s3/config.ts:109`

### storage_s3/search_before_s3_config

- `plugins (searchPlugin)` is not ported, `storage-s3/searchBeforeS3.config.ts:30`
- `storage` has no counterpart yet, `storage-s3/searchBeforeS3.config.ts:40`

### storage_s3/upload_sessions/collections/videos

- `videos_before_change` needs to be written by hand because it waits for `waitWhileSaveIsHeld()`, `storage-s3/upload-sessions/collections/Videos.ts:15`

### storage_s3/upload_sessions/collections/videos_with_drafts

- `validate_title` needs to be written by hand because it calls `text`, `storage-s3/upload-sessions/collections/VideosWithDrafts.ts:11`

### storage_s3/upload_sessions/config

- `storage` has no counterpart yet, `storage-s3/upload-sessions/config.ts:80`
- `upload.transformers` has no counterpart yet, `storage-s3/upload-sessions/config.ts:126`

### storage_vercel_blob/client_uploads/config

- `storage` has no counterpart yet, `storage-vercel-blob/client-uploads/config.ts:30`

### storage_vercel_blob/client_uploads/config_composite_prefixes

- `storage` has no counterpart yet, `storage-vercel-blob/client-uploads/config.compositePrefixes.ts:30`

### storage_vercel_blob/collections/media_with_dynamic_prefix

- `media_with_dynamic_prefix_before_operation` needs to be written by hand because it takes `BeforeOperationArgs`, `storage-vercel-blob/collections/MediaWithDynamicPrefix.ts:20`

### storage_vercel_blob/config

- `storage` has no counterpart yet, `storage-vercel-blob/config.ts:54`
- `upload.transformers` has no counterpart yet, `storage-vercel-blob/config.ts:83`

### storage_vercel_blob/upload_sessions/config

- `storage` has no counterpart yet, `storage-vercel-blob/upload-sessions/config.ts:27`

### trailing_slash/seed

- `seed` needs to be written by hand because it takes `Cms`, `trailing-slash/seed/index.ts:5`

### trash/collections/registrations

- `registrations_after_change` needs to be written by hand because it waits for `req.payload`, `trash/collections/Registrations/index.ts:29`

### trash/config

- `editor (lexicalEditor)` has no counterpart yet, `trash/config.ts:33`

### types/config

- `editor (lexicalEditor)` has no counterpart yet, `types/config.ts:244`
- `post_process_2` needs to be written by hand because it takes `PostProcessArgs`, `types/config.ts:297`
- `post_process` needs to be written by hand because it takes `PostProcessArgs`, `types/config.ts:292`
- `rich_text: editor (lexicalEditor)` has no counterpart yet, `types/config.ts:217`
- `users_plural` needs to be written by hand because it comes from a package, `plural of a package`
- `users_singular` needs to be written by hand because it comes from a package, `singular of a package`

### upload_dynamic/collections/dynamic_media

- `dynamic_media_handlers` needs to be written by hand because it takes `UploadHandlerArgs`, `upload-dynamic/collections/DynamicMedia.ts:19`
- `dynamic_media_read_access` needs to be written by hand because it reads `fileTransform`, `upload-dynamic/collections/DynamicMedia.ts:13`

### upload_dynamic/config

- `plugins (cloudStoragePlugin)` is not ported, `upload-dynamic/config.ts:40`
- `upload.transformers` has no counterpart yet, `upload-dynamic/config.ts:57`

### upload_transformers/collections/contract_media

- `contract_media_before_change` needs to be written by hand because it calls `contractHookCalls.push`, `upload-transformers/collections/ContractMedia/index.ts:8`
- `contract_media_before_validate` needs to be written by hand because it calls `contractHookCalls.push`, `upload-transformers/collections/ContractMedia/index.ts:8`

### upload_transformers/collections/no_local_storage_hook_variant_media

- `store_variant_files` needs to be written by hand because it uses `for (const [variantName, variant] of Obj…`, `upload-transformers/collections/NoLocalStorageHookVariantMedia/index.ts:9`

### upload_transformers/collections/transformer_media

- `transformer_media_after_change` needs to be written by hand because it uses `transformerMediaHookCallCounts.afterChan…`, `upload-transformers/collections/TransformerMedia/index.ts:37`
- `transformer_media_before_change` needs to be written by hand because it uses `transformerMediaHookCallCounts.beforeCha…`, `upload-transformers/collections/TransformerMedia/index.ts:42`
- `transformer_media_before_delete` needs to be written by hand because it uses `transformerMediaHookCallCounts.beforeDel…`, `upload-transformers/collections/TransformerMedia/index.ts:48`
- `transformer_media_read_access` needs to be written by hand because it calls `fileRequestEvents.push`, `upload-transformers/collections/TransformerMedia/index.ts:17`

### upload_transformers/config

- `upload.transformers` has no counterpart yet, `upload-transformers/config.ts:83`

### uploads/collections/client_upload_temp_file

- `client_upload_temp_file_handlers` needs to be written by hand because it takes `UploadHandlerArgs`, `uploads/collections/ClientUploadTempFile/index.ts:48`

### uploads/config

- `file_access_media_before_change` needs to be written by hand because it creates `new URL(req.url!)`, `uploads/config.ts:1093`
- `hide_file_input_on_create_before_operation` needs to be written by hand because it takes `BeforeOperationArgs`, `uploads/config.ts:918`
- `upload.transformers` has no counterpart yet, `uploads/config.ts:1273`

### uuid_v7/config

- `db (postgresAdapter)` has no counterpart yet, `uuid-v7/config.ts:18`

### v4/base_config

- `abstract: editor (lexicalEditor)` has no counterpart yet, `v4/collections/Talks/index.ts:108`
- `code: editor (lexicalEditor)` has no counterpart yet, `v4/collections/RichText/index.ts:103`
- `content: editor (lexicalEditor)` has no counterpart yet, `v4/collections/Drawers/index.ts:55`
- `content: editor (lexicalEditor)` has no counterpart yet, `v4/collections/RichText/index.ts:26`
- `lists: editor (lexicalEditor)` has no counterpart yet, `v4/collections/RichText/index.ts:129`
- `post_content: editor (lexicalEditor)` has no counterpart yet, `v4/collections/Tabs/index.ts:26`
- `table: editor (lexicalEditor)` has no counterpart yet, `v4/collections/RichText/index.ts:89`
- `typography: editor (lexicalEditor)` has no counterpart yet, `v4/collections/RichText/index.ts:119`

### validate/collections

- `block_rich_text: editor (lexicalEditor)` has no counterpart yet, `validate/collections.ts:158`
- `created_by_before_validate` needs to be written by hand because it comes from a package, ` of a package`
- `created_by_create_access` needs to be written by hand because it comes from a package, `create of a package`
- `created_by_label` needs to be written by hand because it comes from a package, `label of a package`
- `created_by_update_access` needs to be written by hand because it comes from a package, `update of a package`
- `nested_localized_array_before_validate` needs to be written by hand because it uses `args.req` as a value, `validate/collections.ts:557`
- `title_after_read` needs to be written by hand because it calls `recordHook`, `validate/collections.ts:488`
- `title_before_change` needs to be written by hand because it calls `recordHook`, `validate/collections.ts:109`
- `title_before_validate` needs to be written by hand because it calls `recordHook`, `validate/collections.ts:120`
- `title_validate` needs to be written by hand because it calls `recordHook`, `validate/collections.ts:145`
- `update_protected_update_access` needs to be written by hand because it calls `fallbackAccessEvents.push`, `validate/collections.ts:390`
- `validation_custom_buttons_items_before_validate` needs to be written by hand because it uses `args.req` as a value, `validate/collections.ts:720`
- `validation_custom_buttons_items_validate_access` needs to be written by hand because it uses `args.req` as a value, `validate/collections.ts:681`
- `validation_fallback_items_update_access` needs to be written by hand because it calls `fallbackAccessEvents.push`, `validate/collections.ts:365`
- `validation_items_before_change` needs to be written by hand because it calls `recordHook`, `validate/collections.ts:288`
- `validation_items_before_validate` needs to be written by hand because it calls `recordGraphQLValidationTransaction`, `validate/collections.ts:342`
- `validation_items_create_access` needs to be written by hand because it calls `recordPermissionOperation`, `validate/collections.ts:78`
- `validation_items_delete_access` needs to be written by hand because it calls `recordPermissionOperation`, `validate/collections.ts:82`
- `validation_items_read_access` needs to be written by hand because it calls `recordPermissionOperation`, `validate/collections.ts:86`
- `validation_items_update_access` needs to be written by hand because it calls `recordPermissionOperation`, `validate/collections.ts:90`
- `validation_items_validate_access` needs to be written by hand because it calls `accessEvents.push`, `validate/collections.ts:94`
- `validation_publish_items_before_validate` needs to be written by hand because it uses `args.req` as a value, `validate/collections.ts:601`
- `validation_publish_items_title_before_change` needs to be written by hand because it calls `recordHook`, `validate/collections.ts:502`
- `validation_where_items_before_validate` needs to be written by hand because it calls `recordHook`, `validate/collections.ts:455`
- `validation_where_items_update_access` needs to be written by hand because it calls `fallbackAccessEvents.push`, `validate/collections.ts:420`

### validate/collections/input_schema

- `body: editor (lexicalEditor)` has no counterpart yet, `validate/collections/InputSchema.ts:41`

### validate/config

- `filter_available_locales` needs to be written by hand because it takes `FilterLocalesArgs`, `validate/config.ts:39`
- `validation_write_guard_probe_handler` needs to be written by hand because it takes `TaskArgs`, `validate/config.ts:31`

### validate/globals

- `validation_access_source_settings_before_validate` needs to be written by hand because it calls `globalValidationSourceEvents.push`, `validate/globals.ts:234`
- `validation_denied_settings_before_validate` needs to be written by hand because it calls `scheduledValidationEvents.push`, `validate/globals.ts:144`
- `validation_draft_source_settings_before_validate` needs to be written by hand because it calls `globalValidationSourceEvents.push`, `validate/globals.ts:202`
- `validation_fallback_settings_update_access` needs to be written by hand because it calls `fallbackAccessEvents.push`, `validate/globals.ts:110`
- `validation_settings_before_validate` needs to be written by hand because it calls `recordGraphQLValidationTransaction`, `validate/globals.ts:98`
- `validation_settings_read_access` needs to be written by hand because it calls `recordPermissionOperation`, `validate/globals.ts:30`
- `validation_settings_update_access` needs to be written by hand because it calls `recordPermissionOperation`, `validate/globals.ts:34`
- `validation_settings_validate_access` needs to be written by hand because it calls `accessEvents.push`, `validate/globals.ts:38`

### validate/write_safety

- `run_write_attempt` needs to be written by hand because it uses `switch (data.writeAttempt) {`, `validate/writeSafety.ts:15`

### versions/collections/diff

- `richtext_with_constrained_relationship: editor (lexicalEditor)` has no counterpart yet, `versions/collections/Diff/index.ts:277`

### versions/collections/drafts

- `draft_posts_after_change` needs to be written by hand because it calls `recordDraftHook`, `versions/collections/Drafts.ts:78`
- `draft_posts_before_change` needs to be written by hand because it calls `recordDraftHook`, `versions/collections/Drafts.ts:75`
- `draft_posts_before_validate` needs to be written by hand because it calls `recordDraftHook`, `versions/collections/Drafts.ts:71`
- `draft_posts_update_access` needs to be written by hand because it calls `constraints.push`, `versions/collections/Drafts.ts:40`
- `title_after_change` needs to be written by hand because it calls `recordDraftHook`, `versions/collections/Drafts.ts:103`
- `title_before_change` needs to be written by hand because it calls `recordDraftHook`, `versions/collections/Drafts.ts:97`
- `title_before_validate` needs to be written by hand because it calls `recordDraftHook`, `versions/collections/Drafts.ts:91`

### versions/collections/error_on_unpublish

- `error_on_unpublish_before_validate` needs to be written by hand because it reads `url`, `versions/collections/ErrorOnUnpublish.ts:38`

### versions/config

- `plugins (cloudStoragePlugin)` is not ported, `versions/config.ts:140`

### versions/globals/restore_access

- `restore_access_global_update_access` needs to be written by hand because it uses `switch (context?.restoreAccessMode) {`, `versions/globals/RestoreAccess.ts:16`

### versions/globals/simple_draft

- `simple_draft_global_after_change` needs to be written by hand because it calls `recordDraftHook`, `versions/globals/SimpleDraft.ts:20`
- `simple_draft_global_before_change` needs to be written by hand because it calls `recordDraftHook`, `versions/globals/SimpleDraft.ts:17`
- `simple_draft_global_before_validate` needs to be written by hand because it calls `recordDraftHook`, `versions/globals/SimpleDraft.ts:14`
- `title_after_change` needs to be written by hand because it calls `recordDraftHook`, `versions/globals/SimpleDraft.ts:41`
- `title_before_change` needs to be written by hand because it calls `recordDraftHook`, `versions/globals/SimpleDraft.ts:35`
- `title_before_validate` needs to be written by hand because it calls `recordDraftHook`, `versions/globals/SimpleDraft.ts:29`
