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
| Functions | 729 of 1377 |

## Left to do

- 2 times: has an unknown form
- 176 times: has no counterpart yet
- 57 times: is not ported
- 648 times: needs to be written by hand

### a11y/collections/posts

- `body: editor (lexicalEditor)` has no counterpart yet, `a11y/collections/Posts/index.ts:281`
- `conditional_note_condition` needs to be written by hand, `a11y/collections/Posts/index.ts:48`
- `content: editor (lexicalEditor)` has no counterpart yet, `a11y/collections/Posts/index.ts:200`
- `posts_url` needs to be written by hand, `a11y/collections/Posts/index.ts:21`

### a11y/config

- `editor (lexicalEditor)` has no counterpart yet, `a11y/config.ts:105`
- `plugins (seoPlugin)` is not ported, `a11y/config.ts:135`
- `upload.transformers` has no counterpart yet, `a11y/config.ts:44`
- `workflow_menu_hidden` needs to be written by hand, `a11y/config.ts:112`

### access_control/collections/auth

- `auth_collection_update_access` needs to be written by hand, `access-control/collections/Auth/index.ts:10`
- `email_update_access` needs to be written by hand, `access-control/collections/Auth/index.ts:26`
- `password_update_access` needs to be written by hand, `access-control/collections/Auth/index.ts:45`
- `roles_create_access` needs to be written by hand, `access-control/collections/Auth/index.ts:58`
- `roles_read_access` needs to be written by hand, `access-control/collections/Auth/index.ts:60`
- `roles_update_access` needs to be written by hand, `access-control/collections/Auth/index.ts:62`

### access_control/collections/blocks_field_access

- `code_update_access` needs to be written by hand, `access-control/collections/BlocksFieldAccess/index.ts:30`

### access_control/collections/differentiated_trash

- `differentiated_trash_delete_access` needs to be written by hand, `access-control/collections/DifferentiatedTrash/index.ts:22`

### access_control/collections/hooks

- `cannot_mutate_not_required_before_change` needs to be written by hand, `access-control/collections/hooks/index.ts:27`

### access_control/collections/owned_documents

- `content: editor (lexicalEditor)` has no counterpart yet, `access-control/collections/OwnedDocuments/index.ts:90`
- `details_read_access` needs to be written by hand, `access-control/collections/OwnedDocuments/index.ts:75`
- `is_document_owner` needs to be written by hand, `access-control/collections/OwnedDocuments/index.ts:11`
- `owner_before_duplicate` needs to be written by hand, `access-control/collections/OwnedDocuments/index.ts:61`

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

### access_control/collections/restricted_trash

- `restricted_trash_delete_access` needs to be written by hand, `access-control/collections/RestrictedTrash/index.ts:14`

### access_control/config_postgreslogs

- `db (postgresAdapter)` has no counterpart yet, `access-control/config.postgreslogs.ts:21`

### access_control/get_config

- `access_relation_child_read_access` needs to be written by hand, `access-control/getConfig.ts:1141`
- `access_relation_parent_read_access` needs to be written by hand, `access-control/getConfig.ts:1118`
- `approved_title_update_access` needs to be written by hand, `access-control/getConfig.ts:717`
- `doc_level_access_before_delete` needs to be written by hand, `access-control/getConfig.ts:734`
- `hidden_access_count_read_access` needs to be written by hand, `access-control/getConfig.ts:833`
- `hidden_access_read_access` needs to be written by hand, `access-control/getConfig.ts:804`
- `inherited_read_versions_global_read_access` needs to be written by hand, `access-control/getConfig.ts:1191`
- `inherited_read_versions_read_access` needs to be written by hand, `access-control/getConfig.ts:885`
- `parent_field_read_access` needs to be written by hand, `access-control/getConfig.ts:1068`
- `parent_field_update_access` needs to be written by hand, `access-control/getConfig.ts:1073`
- `posts_read_access` needs to be written by hand, `access-control/getConfig.ts:206`
- `public_readability_access` needs to be written by hand, `access-control/getConfig.ts:69`
- `read_versions` needs to be written by hand, `access-control/getConfig.ts:123`
- `restricted_update_access` needs to be written by hand, `access-control/getConfig.ts:949`
- `restricted_versions_admin_panel_read_access` needs to be written by hand, `access-control/getConfig.ts:622`
- `restricted_versions_read_access` needs to be written by hand, `access-control/getConfig.ts:583`
- `restricted_versions_read_versions_access` needs to be written by hand, `access-control/getConfig.ts:594`
- `roles_create_access` needs to be written by hand, `access-control/getConfig.ts:178`
- `roles_update_access` needs to be written by hand, `access-control/getConfig.ts:180`
- `self_referential_read_access` needs to be written by hand, `access-control/getConfig.ts:1167`
- `test_read_access` needs to be written by hand, `access-control/getConfig.ts:1270`
- `use_request_headers_access` needs to be written by hand, `access-control/getConfig.ts:92`
- `user_restricted_collection_read_access` needs to be written by hand, `access-control/getConfig.ts:531`
- `user_restricted_collection_update_access` needs to be written by hand, `access-control/getConfig.ts:539`
- `user_restricted_global_update_access` needs to be written by hand, `access-control/getConfig.ts:1296`
- `users_admin_access` needs to be written by hand, `access-control/getConfig.ts:149`
- `users_unlock_access` needs to be written by hand, `access-control/getConfig.ts:159`
- `where_cache_same_delete_access` needs to be written by hand, `access-control/getConfig.ts:971`
- `where_cache_same_read_access` needs to be written by hand, `access-control/getConfig.ts:977`
- `where_cache_same_update_access` needs to be written by hand, `access-control/getConfig.ts:983`
- `where_cache_unique_delete_access` needs to be written by hand, `access-control/getConfig.ts:1011`
- `where_cache_unique_read_access` needs to be written by hand, `access-control/getConfig.ts:1017`
- `where_cache_unique_update_access` needs to be written by hand, `access-control/getConfig.ts:1023`

### admin/collections/base_list_filter

- `base_list_filters_base_list_filter` needs to be written by hand, `admin/collections/BaseListFilter.ts:6`

### admin/collections/format_doc_url

- `format_doc_url_format_doc_url` needs to be written by hand, `admin/collections/FormatDocURL/index.ts:15`

### admin/collections/fully_featured

- `content: editor (lexicalEditor)` has no counterpart yet, `admin/collections/FullyFeatured.ts:42`
- `rich_text: editor (lexicalEditor)` has no counterpart yet, `admin/collections/FullyFeatured.ts:73`

### admin/collections/no_api_view

- `a function in data` is not ported, `admin/collections/NoApiView.ts:12`

### admin/collections/posts

- `rich_text: editor (lexicalEditor)` has no counterpart yet, `admin/collections/Posts.ts:111`
- `tab_2_description` needs to be written by hand, `admin/collections/Posts.ts:136`

### admin/collections/virtuals

- `virtual_text_after_read` needs to be written by hand, `admin/collections/Virtuals.ts:26`

### admin/config

- `upload.transformers` has no counterpart yet, `admin/config.ts:321`

### admin/globals/no_api_view

- `a function in data` is not ported, `admin/globals/NoApiView.ts:9`

### admin_bar/config

- `upload.transformers` has no counterpart yet, `admin-bar/config.ts:17`

### auth/api_key/collections/api_keys

- `api_keys_after_read` needs to be written by hand, `auth/api-key/collections/APIKeys.ts:31`
- `api_keys_before_read` needs to be written by hand, `auth/api-key/collections/APIKeys.ts:45`

### auth/api_key/collections/restricted_api_keys

- `api_key_create_access` needs to be written by hand, `auth/api-key/collections/RestrictedAPIKeys.ts:20`
- `api_key_update_access` needs to be written by hand, `auth/api-key/collections/RestrictedAPIKeys.ts:22`
- `restricted_api_keys_update_access` needs to be written by hand, `auth/api-key/collections/RestrictedAPIKeys.ts:8`

### auth/config

- `admin_only_field_read_access` needs to be written by hand, `auth/config.ts:86`
- `api_keys_read_access` needs to be written by hand, `auth/config.ts:282`
- `password_validate` needs to be written by hand, `auth/config.ts:328`
- `rotate_secret_read_access` needs to be written by hand, `auth/config.ts:349`

### auth/custom_strategy/config

- `custom_authentication_strategy` needs to be written by hand, `auth/custom-strategy/config.ts:12`

### auth/jwt/collections/jwt_users

- `jwt_users_after_read` needs to be written by hand, `auth/jwt/collections/JWTUsers.ts:30`
- `jwt_users_read_access` needs to be written by hand, `auth/jwt/collections/JWTUsers.ts:8`

### auth/removed_token/config

- `refresh_with_provider_cookie` needs to be written by hand, `auth/removed-token/config.ts:12`

### auth_api_key/collections/restricted_revealable_keys

- `api_key_update_access` needs to be written by hand, `auth-api-key/collections/RestrictedRevealableKeys.ts:20`
- `restricted_revealable_keys_read_access` needs to be written by hand, `auth-api-key/collections/RestrictedRevealableKeys.ts:8`
- `restricted_revealable_keys_update_access` needs to be written by hand, `auth-api-key/collections/RestrictedRevealableKeys.ts:9`

### auth_api_key/collections/tenant_revealable_keys

- `tenant_revealable_keys_update_access` needs to be written by hand, `auth-api-key/collections/TenantRevealableKeys.ts:11`

### auth_session/test_o_auth_provider

- `advance_test_o_auth_session_clock_handler` needs to be written by hand, `auth-session/testOAuthProvider.ts:302`
- `arm_provider_refresh_barrier_handler` needs to be written by hand, `auth-session/testOAuthProvider.ts:329`
- `authenticate_test_o_auth_session` needs to be written by hand, `auth-session/testOAuthProvider.ts:146`
- `expose_test_o_auth_session_expiration` needs to be written by hand, `auth-session/testOAuthProvider.ts:185`
- `login_test_o_auth_session_handler` needs to be written by hand, `auth-session/testOAuthProvider.ts:273`
- `read_provider_refresh_barrier_handler` needs to be written by hand, `auth-session/testOAuthProvider.ts:353`
- `release_provider_refresh_barrier_handler` needs to be written by hand, `auth-session/testOAuthProvider.ts:359`
- `reset_test_o_auth_session_handler` needs to be written by hand, `auth-session/testOAuthProvider.ts:254`
- `revoke_test_o_auth_session_after_logout` needs to be written by hand, `auth-session/testOAuthProvider.ts:244`
- `revoke_test_o_auth_session_handler` needs to be written by hand, `auth-session/testOAuthProvider.ts:319`
- `rotate_test_o_auth_session` needs to be written by hand, `auth-session/testOAuthProvider.ts:208`

### authorship/config

- `created_by_before_change` needs to be written by hand, `setCreatedBy of a package`
- `created_by_before_duplicate` needs to be written by hand, `clearCreatedByOnDuplicate of a package`
- `created_by_before_validate` needs to be written by hand, ` of a package`
- `created_by_create_access` needs to be written by hand, `create of a package`
- `created_by_update_access` needs to be written by hand, `update of a package`
- `updated_by_before_change` needs to be written by hand, `setUpdatedBy of a package`
- `updated_by_before_duplicate` needs to be written by hand, `clearUpdatedByOnDuplicate of a package`
- `updated_by_before_validate` needs to be written by hand, ` of a package`
- `updated_by_create_access` needs to be written by hand, `create of a package`
- `updated_by_update_access` needs to be written by hand, `update of a package`
- `users_read_access` needs to be written by hand, `authorship/config.ts:65`

### base_access/config

- `admin` needs to be written by hand, `base-access/config.ts:18`
- `create` needs to be written by hand, `base-access/config.ts:25`
- `read` needs to be written by hand, `base-access/config.ts:32`
- `update_2` needs to be written by hand, `base-access/config.ts:54`
- `update` needs to be written by hand, `base-access/config.ts:45`

### base_path/config

- `get_custom_endpoint_handler` needs to be written by hand, `base-path/config.ts:25`

### cli/config

- `cli` has no counterpart yet, `cli/config.ts:23`
- `custom_ids_update_access` needs to be written by hand, `cli/config.ts:108`
- `db` has no counterpart yet, `cli/config.ts:129`
- `metadata_condition` needs to be written by hand, `cli/config.ts:59`
- `noop_handler` needs to be written by hand, `cli/config.ts:166`
- `pages_before_validate` needs to be written by hand, `cli/config.ts:77`
- `pages_update_access` needs to be written by hand, `cli/config.ts:34`
- `settings_before_validate` needs to be written by hand, `cli/config.ts:150`

### collections_graphql/config

- `content_type_after_read` needs to be written by hand, `collections-graphql/config.ts:356`
- `error_on_hooks_after_delete` needs to be written by hand, `collections-graphql/config.ts:293`
- `error_on_hooks_before_change` needs to be written by hand, `collections-graphql/config.ts:300`
- `graphQL.queries` has no counterpart yet, `collections-graphql/config.ts:414`
- `payload_api_after_read` needs to be written by hand, `collections-graphql/config.ts:319`
- `payload_api_test_twos_payload_api_after_read` needs to be written by hand, `collections-graphql/config.ts:335`

### community/collections/posts

- `content: editor (lexicalEditor)` has no counterpart yet, `_community/collections/Posts/index.ts:20`

### community/config

- `editor (lexicalEditor)` has no counterpart yet, `_community/config.ts:25`
- `upload.transformers` has no counterpart yet, `_community/config.ts:34`

### config

- `cli` has no counterpart yet, `config/config.ts:16`
- `get_config_handler` needs to be written by hand, `config/config.ts:93`
- `get_greet_handler` needs to be written by hand, `config/config.ts:107`
- `get_hello_handler` needs to be written by hand, `config/config.ts:36`
- `pages_frontend_url` needs to be written by hand, `config/config.ts:43`

### custom_graphql/config

- `graphQL.mutations` has no counterpart yet, `custom-graphql/config.ts:36`
- `graphQL.queries` has no counterpart yet, `custom-graphql/config.ts:48`

### dashboard/collections/media

- `media_admin_thumbnail` needs to be written by hand, `dashboard/collections/Media.ts:16`

### dashboard/collections/revenue

- `date_default_value` needs to be written by hand, `dashboard/collections/Revenue.ts:25`

### dashboard/collections/tickets

- `tickets_read_access` needs to be written by hand, `dashboard/collections/Tickets.ts:6`

### dashboard/config

- `default_layout` needs to be written by hand, `dashboard/config.ts:33`
- `description_validate` needs to be written by hand, `dashboard/config.ts:253`
- `label` needs to be written by hand, `dashboard/config.ts:220`

### database/config_postgreslogs

- `db (postgresAdapter)` has no counterpart yet, `database/config.postgreslogs.ts:21`

### database/get_config

- `has_transaction_before_change` needs to be written by hand, `database/getConfig.ts:478`
- `id_before_change` needs to be written by hand, `database/getConfig.ts:1044`
- `posts_before_operation` needs to be written by hand, `database/getConfig.ts:549`
- `rich_text: editor (lexicalEditor)` has no counterpart yet, `database/getConfig.ts:46`
- `select_db_name` needs to be written by hand, `database/getConfig.ts:812`
- `throw_after_change_after_change` needs to be written by hand, `database/getConfig.ts:487`

### database/migrate_to_blocks_as_json/config

- `db (postgresAdapter)` has no counterpart yet, `database/migrate-to-blocks-as-json/config.ts:27`

### database/migrate_to_blocks_as_json/generated_after_migration_config

- `db (postgresAdapter)` has no counterpart yet, `database/migrate-to-blocks-as-json/GENERATED_after_migration.config.ts:22`

### database/row_id_migration/config

- `db` has no counterpart yet, `database/row-id-migration/config.ts:17`

### dataloader/config

- `owner_before_change` needs to be written by hand, `dataloader/config.ts:33`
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

- `get_say_hello_group_name_handler` needs to be written by hand, `endpoints/endpoints/collections.ts:12`
- `get_say_hello_joe_bloggs_handler` needs to be written by hand, `endpoints/endpoints/collections.ts:5`
- `get_say_hello_name_handler` needs to be written by hand, `endpoints/endpoints/collections.ts:21`
- `post_whoami_handler` needs to be written by hand, `endpoints/endpoints/collections.ts:28`

### endpoints/endpoints/globals

- `post_global_handler` needs to be written by hand, `endpoints/endpoints/globals.ts:7`

### endpoints/endpoints/root

- `get_path_handler` needs to be written by hand, `endpoints/endpoints/root.ts:25`
- `get_path_i18n_handler` needs to be written by hand, `endpoints/endpoints/root.ts:32`
- `get_root_handler` needs to be written by hand, `endpoints/endpoints/root.ts:39`
- `get_user_handler` needs to be written by hand, `endpoints/endpoints/root.ts:7`
- `get_user_without_auth_handler` needs to be written by hand, `endpoints/endpoints/root.ts:13`
- `options_custom_cors_handler` needs to be written by hand, `endpoints/endpoints/root.ts:53`
- `post_path_handler` needs to be written by hand, `endpoints/endpoints/root.ts:18`
- `post_root_handler` needs to be written by hand, `endpoints/endpoints/root.ts:46`

### field_access_context/collections/parents

- `field_access_context_parents_before_operation` needs to be written by hand, `field-access-context/collections/Parents/index.ts:9`
- `save_instruction_before_change` needs to be written by hand, `field-access-context/collections/Parents/index.ts:42`

### field_access_context/globals/access_context_global

- `field_access_context_global_before_operation` needs to be written by hand, `field-access-context/globals/AccessContextGlobal.ts:9`

### field_access_context/shared

- `access_create_probe_create_access` needs to be written by hand, `field-access-context/shared.ts:45`

### field_error_states/collections/error_fields

- `checkbox_validate` needs to be written by hand, `field-error-states/collections/ErrorFields/index.ts:61`

### field_error_states/collections/prev_value

- `title_validate` needs to be written by hand, `field-error-states/collections/PrevValue/index.ts:17`

### field_error_states/collections/validate_drafts_on

- `validated_field_validate` needs to be written by hand, `field-error-states/collections/ValidateDraftsOn/index.ts:29`

### field_paths/collections/field_paths

- `top_level_named_field_after_read` needs to be written by hand, `field-paths/collections/FieldPaths/index.ts:33`
- `top_level_named_field_before_change` needs to be written by hand, `field-paths/collections/FieldPaths/index.ts:32`
- `top_level_named_field_before_duplicate` needs to be written by hand, `field-paths/collections/FieldPaths/index.ts:34`
- `top_level_named_field_before_validate` needs to be written by hand, `field-paths/collections/FieldPaths/index.ts:31`

### fields/base_config

- `deduplicated_text_before_validate` needs to be written by hand, `fields/baseConfig.ts:149`
- `global_text_after_change` needs to be written by hand, `fields/baseConfig.ts:217`
- `global_text_after_read` needs to be written by hand, `fields/baseConfig.ts:223`
- `global_text_before_change` needs to be written by hand, `fields/baseConfig.ts:229`
- `global_text_before_validate` needs to be written by hand, `fields/baseConfig.ts:235`
- `test_blocks_condition` needs to be written by hand, `fields/baseConfig.ts:165`

### fields/collections/array

- `array_with_labels_plural` needs to be written by hand, `fields/collections/Array/index.ts:268`
- `array_with_labels_singular` needs to be written by hand, `fields/collections/Array/index.ts:267`
- `ui_field: a function in data` is not ported, `fields/collections/Array/index.ts:37`

### fields/collections/blocks

- `block1_text_validate` needs to be written by hand, `fields/collections/Blocks/index.ts:660`
- `block_with_labels_plural` needs to be written by hand, `fields/collections/Blocks/index.ts:414`
- `block_with_labels_singular` needs to be written by hand, `fields/collections/Blocks/index.ts:413`
- `blocks_with_dynamic_filter_options_filter_options` needs to be written by hand, `fields/collections/Blocks/index.ts:644`
- `conditional_configuration_condition` needs to be written by hand, `fields/collections/Blocks/index.ts:501`
- `inline_text_after_change` needs to be written by hand, `fields/collections/Blocks/index.ts:454`
- `inline_text_after_read` needs to be written by hand, `fields/collections/Blocks/index.ts:460`
- `inline_text_before_change` needs to be written by hand, `fields/collections/Blocks/index.ts:466`
- `inline_text_before_validate` needs to be written by hand, `fields/collections/Blocks/index.ts:472`
- `rich_text: editor (lexicalEditor)` has no counterpart yet, `fields/collections/Blocks/index.ts:30`
- `test_blocks_condition` needs to be written by hand, `fields/collections/Blocks/index.ts:516`
- `text_plural` needs to be written by hand, `fields/collections/Blocks/index.ts:420`
- `text_singular` needs to be written by hand, `fields/collections/Blocks/index.ts:419`

### fields/collections/checkbox

- `checkbox_requires_true_validate` needs to be written by hand, `fields/collections/Checkbox/index.ts:22`

### fields/collections/conditional_logic

- `block_with_conditional_field_text_with_condition_condition` needs to be written by hand, `fields/collections/ConditionalLogic/index.ts:210`
- `conditional_rich_text_condition` needs to be written by hand, `fields/collections/ConditionalLogic/index.ts:104`
- `conditional_text_field_condition` needs to be written by hand, `fields/collections/ConditionalLogic/index.ts:239`
- `custom_client_field_with_condition_condition` needs to be written by hand, `fields/collections/ConditionalLogic/index.ts:87`
- `custom_field_with_field_condition` needs to be written by hand, `fields/collections/ConditionalLogic/index.ts:66`
- `custom_field_with_hoc_condition` needs to be written by hand, `fields/collections/ConditionalLogic/index.ts:77`
- `custom_server_field_with_condition_condition` needs to be written by hand, `fields/collections/ConditionalLogic/index.ts:97`
- `field_with_condition_condition` needs to be written by hand, `fields/collections/ConditionalLogic/index.ts:31`
- `field_with_doc_id_condition_condition` needs to be written by hand, `fields/collections/ConditionalLogic/index.ts:24`
- `field_with_operation_condition_condition` needs to be written by hand, `fields/collections/ConditionalLogic/index.ts:50`
- `group1_condition` needs to be written by hand, `fields/collections/ConditionalLogic/index.ts:158`
- `group2_condition` needs to be written by hand, `fields/collections/ConditionalLogic/index.ts:171`
- `number_field_condition` needs to be written by hand, `fields/collections/ConditionalLogic/index.ts:313`
- `relies_on_parent_group_condition` needs to be written by hand, `fields/collections/ConditionalLogic/index.ts:140`
- `row_condition` needs to be written by hand, `fields/collections/ConditionalLogic/index.ts:37`
- `sibling_field_condition` needs to be written by hand, `fields/collections/ConditionalLogic/index.ts:130`
- `tabs_condition` needs to be written by hand, `fields/collections/ConditionalLogic/index.ts:253`
- `text_with_condition_condition` needs to be written by hand, `fields/collections/ConditionalLogic/index.ts:190`
- `user_conditional_condition` needs to be written by hand, `fields/collections/ConditionalLogic/index.ts:111`

### fields/collections/custom_id_nested

- `id_default_value` needs to be written by hand, `fields/collections/CustomIDNested/index.ts:22`

### fields/collections/date

- `date_with_timezone_with_disabled_columns_override_field` needs to be written by hand, `fields/collections/Date/index.ts:269`

### fields/collections/duplicate

- `disabled_hook_text_before_duplicate` needs to be written by hand, `fields/collections/Duplicate/index.ts:107`
- `value_before_duplicate` needs to be written by hand, `fields/collections/Duplicate/index.ts:30`

### fields/collections/email

- `default_async_default_value` needs to be written by hand, `fields/collections/Email/index.ts:62`
- `default_function_default_value` needs to be written by hand, `fields/collections/Email/index.ts:57`

### fields/collections/number

- `validates_has_many_validate` needs to be written by hand, `fields/collections/Number/index.ts:63`

### fields/collections/radio/custom_jsx_label

- `custom_jsx_label` needs to be written by hand, `fields/collections/Radio/CustomJSXLabel.tsx:1`

### fields/collections/relationship

- `relation_has_many_with_dynamic_default_default_value` needs to be written by hand, `fields/collections/Relationship/index.ts:70`
- `relation_with_allow_create_to_false_default_value` needs to be written by hand, `fields/collections/Relationship/index.ts:49`
- `relation_with_allow_edit_to_false_default_value` needs to be written by hand, `fields/collections/Relationship/index.ts:58`
- `relation_with_dynamic_default_default_value` needs to be written by hand, `fields/collections/Relationship/index.ts:64`
- `relationship_drawer_with_filter_options_filter_options` needs to be written by hand, `fields/collections/Relationship/index.ts:182`

### fields/collections/select

- `select_async_filter_options_filter_options` needs to be written by hand, `fields/collections/Select/index.ts:298`
- `select_with_filtered_options_filter_options` needs to be written by hand, `fields/collections/Select/index.ts:268`

### fields/collections/select/custom_jsx_label

- `custom_jsx_label` needs to be written by hand, `fields/collections/Select/CustomJSXLabel.tsx:1`

### fields/collections/slug_field

- `custom_slugify_slugify` needs to be written by hand, `fields/collections/SlugField/index.ts:25`

### fields/collections/tabs

- `conditional_tab_condition` needs to be written by hand, `fields/collections/Tabs/index.ts:75`
- `hooks_tab_after_change` needs to be written by hand, `fields/collections/Tabs/index.ts:315`
- `hooks_tab_after_read` needs to be written by hand, `fields/collections/Tabs/index.ts:321`
- `hooks_tab_before_change` needs to be written by hand, `fields/collections/Tabs/index.ts:306`
- `hooks_tab_before_validate` needs to be written by hand, `fields/collections/Tabs/index.ts:297`
- `nested_conditional_tab_condition` needs to be written by hand, `fields/collections/Tabs/index.ts:109`
- `rich_text: editor (lexicalEditor)` has no counterpart yet, `fields/collections/Blocks/index.ts:30`
- `tabs_fields_conditional_tab_condition` needs to be written by hand, `fields/collections/Tabs/index.ts:117`

### fields/collections/text

- `default_async_default_value` needs to be written by hand, `fields/collections/Text/index.ts:119`
- `default_function_default_value` needs to be written by hand, `fields/collections/Text/index.ts:114`
- `default_value_from_req_default_value` needs to be written by hand, `fields/collections/Text/index.ts:199`
- `dependent_on_field_with_default_value_before_change` needs to be written by hand, `fields/collections/Text/index.ts:147`
- `field_with_default_value_default_value` needs to be written by hand, `fields/collections/Text/index.ts:136`
- `localized_custom_validate_validate` needs to be written by hand, `fields/collections/Text/index.ts:68`
- `text_before_duplicate` needs to be written by hand, `fields/collections/Text/index.ts:17`

### fields/collections/textarea

- `default_async_default_value` needs to be written by hand, `fields/collections/Textarea/index.ts:82`
- `default_function_default_value` needs to be written by hand, `fields/collections/Textarea/index.ts:77`
- `default_value_from_req_default_value` needs to be written by hand, `fields/collections/Textarea/index.ts:119`
- `dependent_on_field_with_default_value_before_change` needs to be written by hand, `fields/collections/Textarea/index.ts:110`
- `field_with_default_value_default_value` needs to be written by hand, `fields/collections/Textarea/index.ts:99`
- `text_before_duplicate` needs to be written by hand, `fields/collections/Textarea/index.ts:17`

### fields/config

- `admin.timezones.supportedTimezones` has an unknown form, `fields/baseConfig.ts:133`

### fields/config_blockreferences

- `admin.timezones.supportedTimezones` has an unknown form, `fields/baseConfig.ts:133`

### fields_relationship/collections/relationship

- `relationship_filtered_async_filter_options` needs to be written by hand, `fields-relationship/collections/Relationship/index.ts:149`
- `relationship_filtered_by_id_filter_options` needs to be written by hand, `fields-relationship/collections/Relationship/index.ts:72`
- `relationship_many_filtered_filter_options` needs to be written by hand, `fields-relationship/collections/Relationship/index.ts:161`

### file_versioning/collections/media

- `file_versioned_media_after_change` needs to be written by hand, `file-versioning/collections/Media/index.ts:17`
- `file_versioned_media_read_access` needs to be written by hand, `file-versioning/collections/Media/index.ts:9`
- `file_versioned_media_read_versions_access` needs to be written by hand, `file-versioning/collections/Media/index.ts:10`

### file_versioning/config

- `upload.transformers` has no counterpart yet, `file-versioning/config.ts:59`

### folders/collections/media

- `h_payload_folders_condition` needs to be written by hand, `folders/collections/Media/index.ts:16`
- `media_admin_thumbnail` needs to be written by hand, `folders/collections/Media/index.ts:22`

### folders/collections/translated_labels

- `translated_labels_plural` needs to be written by hand, `folders/collections/TranslatedLabels/index.ts:20`
- `translated_labels_singular` needs to be written by hand, `folders/collections/TranslatedLabels/index.ts:21`

### form_state/collections/autosave

- `blocks_before_change` needs to be written by hand, `form-state/collections/Autosave/index.tsx:66`
- `computed_title_before_change` needs to be written by hand, `form-state/collections/Autosave/index.tsx:25`
- `conditional_field_condition` needs to be written by hand, `form-state/collections/Autosave/index.tsx:106`
- `url_condition` needs to be written by hand, `form-state/collections/Autosave/index.tsx:47`

### form_state/collections/autosave_reorder_corruption

- `content: editor (lexicalEditor)` has no counterpart yet, `form-state/collections/AutosaveReorderCorruption/index.ts:26`

### form_state/collections/conditions

- `conditional_collapsible_condition` needs to be written by hand, `form-state/collections/Conditions/index.ts:38`
- `conditional_custom_field_condition` needs to be written by hand, `form-state/collections/Conditions/index.ts:16`
- `row_condition` needs to be written by hand, `form-state/collections/Conditions/index.ts:25`

### form_state/collections/posts

- `computed_array_before_change` needs to be written by hand, `form-state/collections/Posts/index.ts:109`
- `computed_title_before_change` needs to be written by hand, `form-state/collections/Posts/index.ts:19`
- `select_with_async_filter_options_filter_options` needs to be written by hand, `form-state/collections/Posts/index.ts:159`
- `sorted_blocks_before_change` needs to be written by hand, `form-state/collections/Posts/index.ts:190`
- `title_condition` needs to be written by hand, `form-state/collections/Posts/index.ts:176`
- `validate_using_event_validate` needs to be written by hand, `form-state/collections/Posts/index.ts:39`

### globals/config

- `access_control_read_access` needs to be written by hand, `globals/config.ts:92`

### graphql/config

- `graphQL.validationRules` has no counterpart yet, `graphql/config.ts:132`
- `virtual_computed_after_read` needs to be written by hand, `graphql/config.ts:74`

### group_by/config

- `editor (lexicalEditor)` has no counterpart yet, `group-by/config.ts:34`
- `upload.transformers` has no counterpart yet, `group-by/config.ts:39`

### helpers/shared/auto_dedupe_blocks_plugin

- `plugin` needs to be written by hand, `__helpers/shared/autoDedupeBlocksPlugin/index.ts:6`

### hierarchy/config

- `folders_delete_access` needs to be written by hand, `hierarchy/config.ts:200`

### hmr/config

- `get_config_marker_handler` needs to be written by hand, `hmr/config.ts:22`
- `hooks.afterHotReload` has no counterpart yet, `hmr/config.ts:32`

### hooks/collections/after_operation

- `after_operation_after_operation` needs to be written by hand, `hooks/collections/AfterOperation/index.ts:10`

### hooks/collections/after_read

- `after_read_after_read_2` needs to be written by hand, `hooks/collections/AfterRead/index.ts:15`
- `after_read_after_read` needs to be written by hand, `hooks/collections/AfterRead/index.ts:9`

### hooks/collections/before_change

- `before_change_hooks_before_change` needs to be written by hand, `hooks/collections/BeforeChange/index.ts:7`

### hooks/collections/before_delete

- `before_delete_2_hooks_before_delete` needs to be written by hand, `hooks/collections/BeforeDelete/index.ts:25`
- `before_delete_hooks_before_delete` needs to be written by hand, `hooks/collections/BeforeDelete/index.ts:7`

### hooks/collections/before_operation

- `before_operation_before_operation` needs to be written by hand, `hooks/collections/BeforeOperation/index.ts:15`

### hooks/collections/before_validate

- `selection_before_validate` needs to be written by hand, `hooks/collections/BeforeValidate/index.ts:34`

### hooks/collections/chaining_hooks

- `append_text_hook` needs to be written by hand, `hooks/collections/ChainingHooks/index.ts:5`

### hooks/collections/context_hooks

- `context_hooks_after_change` needs to be written by hand, `hooks/collections/ContextHooks/index.ts:45`
- `context_hooks_before_change` needs to be written by hand, `hooks/collections/ContextHooks/index.ts:34`
- `context_hooks_before_operation` needs to be written by hand, `hooks/collections/ContextHooks/index.ts:14`

### hooks/collections/data

- `data_hooks_after_change` needs to be written by hand, `hooks/collections/Data/index.ts:29`
- `data_hooks_after_operation` needs to be written by hand, `hooks/collections/Data/index.ts:46`
- `data_hooks_after_read` needs to be written by hand, `hooks/collections/Data/index.ts:39`
- `data_hooks_before_change` needs to be written by hand, `hooks/collections/Data/index.ts:22`
- `data_hooks_before_operation` needs to be written by hand, `hooks/collections/Data/index.ts:15`
- `data_hooks_before_read` needs to be written by hand, `hooks/collections/Data/index.ts:34`
- `field_collection_and_field_after_read` needs to be written by hand, `hooks/collections/Data/index.ts:76`
- `field_collection_and_field_before_change` needs to be written by hand, `hooks/collections/Data/index.ts:68`

### hooks/collections/hook

- `field_after_change_after_change` needs to be written by hand, `hooks/collections/Hook/index.ts:82`
- `field_after_read_after_read` needs to be written by hand, `hooks/collections/Hook/index.ts:101`
- `field_before_change_before_change` needs to be written by hand, `hooks/collections/Hook/index.ts:61`
- `field_before_validate_before_validate` needs to be written by hand, `hooks/collections/Hook/index.ts:48`
- `hooks_after_change` needs to be written by hand, `hooks/collections/Hook/index.ts:32`
- `hooks_after_read` needs to be written by hand, `hooks/collections/Hook/index.ts:40`
- `hooks_before_change` needs to be written by hand, `hooks/collections/Hook/index.ts:30`
- `hooks_before_operation` needs to be written by hand, `hooks/collections/Hook/index.ts:16`
- `hooks_before_read` needs to be written by hand, `hooks/collections/Hook/index.ts:39`
- `hooks_before_validate` needs to be written by hand, `hooks/collections/Hook/index.ts:29`

### hooks/collections/nested_after_change_hook

- `lexical: editor (lexicalEditor)` has no counterpart yet, `hooks/collections/NestedAfterChangeHook/index.ts:41`
- `nested_after_change_after_change` needs to be written by hand, `hooks/collections/NestedAfterChangeHook/index.ts:26`

### hooks/collections/nested_after_read_hooks

- `after_read_after_read` needs to be written by hand, `hooks/collections/NestedAfterReadHooks/index.ts:33`
- `nested_after_read_hooks_after_read_after_read` needs to be written by hand, `hooks/collections/NestedAfterReadHooks/index.ts:55`

### hooks/collections/override_access

- `override_access_hooks_after_read` needs to be written by hand, `hooks/collections/OverrideAccess/index.ts:37`
- `override_access_hooks_before_read` needs to be written by hand, `hooks/collections/OverrideAccess/index.ts:48`

### hooks/collections/transform

- `localized_transform_after_change` needs to be written by hand, `hooks/collections/Transform/index.ts:39`
- `localized_transform_after_read` needs to be written by hand, `hooks/collections/Transform/index.ts:40`
- `localized_transform_before_change` needs to be written by hand, `hooks/collections/Transform/index.ts:38`
- `localized_transform_before_validate` needs to be written by hand, `hooks/collections/Transform/index.ts:37`
- `transform_after_change` needs to be written by hand, `hooks/collections/Transform/index.ts:28`
- `transform_after_read` needs to be written by hand, `hooks/collections/Transform/index.ts:29`
- `transform_before_change` needs to be written by hand, `hooks/collections/Transform/index.ts:27`
- `transform_before_validate` needs to be written by hand, `hooks/collections/Transform/index.ts:26`
- `transforms_after_change` needs to be written by hand, `hooks/collections/Transform/index.ts:60`
- `transforms_after_delete` needs to be written by hand, `hooks/collections/Transform/index.ts:67`
- `transforms_after_read` needs to be written by hand, `hooks/collections/Transform/index.ts:53`
- `transforms_before_change` needs to be written by hand, `hooks/collections/Transform/index.ts:47`
- `transforms_before_read` needs to be written by hand, `hooks/collections/Transform/index.ts:45`

### hooks/collections/users

- `before_login_hook` needs to be written by hand, `hooks/collections/Users/index.ts:10`
- `hooks_users_before_validate` needs to be written by hand, `hooks/collections/Users/index.ts:53`

### hooks/collections/users/after_login_hook

- `after_login_hook` needs to be written by hand, `hooks/collections/Users/afterLoginHook.ts:3`

### hooks/collections/users/me_hook

- `me_hook` needs to be written by hand, `hooks/collections/Users/meHook.ts:3`

### hooks/collections/users/refresh_hook

- `refresh_hook` needs to be written by hand, `hooks/collections/Users/refreshHook.ts:3`

### hooks/collections/value

- `slug_before_change` needs to be written by hand, `hooks/collections/Value/index.ts:18`
- `slug_before_validate` needs to be written by hand, `hooks/collections/Value/index.ts:12`

### hooks/config

- `after_error` needs to be written by hand, `hooks/config.ts:71`
- `after_init` needs to be written by hand, `hooks/config.ts:73`
- `get_throw_to_after_error_handler` needs to be written by hand, `hooks/config.ts:62`

### hooks/globals/data

- `data_hooks_global_after_change` needs to be written by hand, `hooks/globals/Data/index.ts:38`
- `data_hooks_global_after_read` needs to be written by hand, `hooks/globals/Data/index.ts:25`
- `data_hooks_global_before_change` needs to be written by hand, `hooks/globals/Data/index.ts:13`
- `data_hooks_global_before_read` needs to be written by hand, `hooks/globals/Data/index.ts:20`
- `field_global_and_field_after_read` needs to be written by hand, `hooks/globals/Data/index.ts:67`
- `field_global_and_field_before_change` needs to be written by hand, `hooks/globals/Data/index.ts:58`

### i18n/config

- `field_custom_i18n_invalid_label` needs to be written by hand, `i18n/config.ts:85`
- `field_custom_i18n_valid_custom_label` needs to be written by hand, `i18n/config.ts:79`
- `field_custom_i18n_valid_default_label` needs to be written by hand, `i18n/config.ts:73`
- `field_default_i18n_invalid_label` needs to be written by hand, `i18n/config.ts:68`
- `field_default_i18n_valid_label` needs to be written by hand, `i18n/config.ts:62`

### joins/collections/access_join_articles

- `access_join_articles_read_access` needs to be written by hand, `joins/collections/AccessJoinArticles.ts:9`

### joins/collections/access_join_notes

- `access_join_notes_read_access` needs to be written by hand, `joins/collections/AccessJoinNotes.ts:8`

### joins/collections/categories

- `join_with_error_before_validate` needs to be written by hand, `joins/collections/Categories.ts:207`

### joins/collections/draft_join_articles

- `workspace_read_access` needs to be written by hand, `joins/collections/DraftJoinArticles.ts:22`

### joins/collections/draft_join_workspaces

- `documents_read_access` needs to be written by hand, `joins/collections/DraftJoinWorkspaces.ts:26`

### joins/collections/operator_handler_joins

- `operator_handler_join_articles_read_access` needs to be written by hand, `joins/collections/OperatorHandlerJoins.ts:12`
- `title: a function in data` is not ported, `joins/collections/OperatorHandlerJoins.ts:41`
- `title: a function in data` is not ported, `joins/collections/OperatorHandlerJoins.ts:65`

### joins/config

- `db (postgresAdapter)` has no counterpart yet, `joins/config.ts:94`

### joins/hierarchy_config

- `versions_read_access` needs to be written by hand, `joins/hierarchy.config.ts:10`

### lexical/collections/array

- `array_with_labels_plural` needs to be written by hand, `lexical/collections/Array/index.ts:254`
- `array_with_labels_singular` needs to be written by hand, `lexical/collections/Array/index.ts:253`
- `ui_field: a function in data` is not ported, `lexical/collections/Array/index.ts:37`

### lexical/collections/lexical

- `lexical_with_blocks_markdown_after_read` needs to be written by hand, `lexical/collections/Lexical/index.ts:411`
- `required_group_condition` needs to be written by hand, `lexical/collections/Lexical/index.ts:147`
- `server_required_read_access` needs to be written by hand, `lexical/collections/Lexical/index.ts:134`
- `server_required_validate` needs to be written by hand, `lexical/collections/Lexical/index.ts:136`

### lexical/collections/lexical/blocks

- `columns2_condition` needs to be written by hand, `lexical/collections/Lexical/blocks.ts:210`
- `columns3_condition` needs to be written by hand, `lexical/collections/Lexical/blocks.ts:220`
- `columns_condition` needs to be written by hand, `lexical/collections/Lexical/blocks.ts:200`
- `depends_on_block_data_filter_options` needs to be written by hand, `lexical/collections/Lexical/blocks.ts:67`
- `depends_on_doc_data_filter_options` needs to be written by hand, `lexical/collections/Lexical/blocks.ts:36`
- `depends_on_sibling_data_filter_options` needs to be written by hand, `lexical/collections/Lexical/blocks.ts:51`
- `rich_text: editor (lexicalEditor)` has no counterpart yet, `lexical/collections/Lexical/blocks.ts:313`
- `rich_text: editor (lexicalEditor)` has no counterpart yet, `lexical/collections/Lexical/blocks.ts:389`
- `rich_text_field: editor (lexicalEditor)` has no counterpart yet, `lexical/collections/Lexical/blocks.ts:272`
- `test1_after_read` needs to be written by hand, `lexical/collections/Lexical/blocks.ts:140`
- `test2_after_read` needs to be written by hand, `lexical/collections/Lexical/blocks.ts:152`
- `text_depends_on_block_data_validate` needs to be written by hand, `lexical/collections/Lexical/blocks.ts:120`
- `text_depends_on_doc_data_validate` needs to be written by hand, `lexical/collections/Lexical/blocks.ts:101`
- `text_depends_on_sibling_data_validate` needs to be written by hand, `lexical/collections/Lexical/blocks.ts:111`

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

- `return_null_items_for_block_state_regression` needs to be written by hand, `lexical/collections/_LexicalFullyFeatured/index.ts:21`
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
- `lexical_custom_fields_html_after_read` needs to be written by hand, ` of a package`
- `lexical_custom_fields_html_before_change` needs to be written by hand, ` of a package`

### lexical/collections/text

- `default_async_default_value` needs to be written by hand, `lexical/collections/Text/index.ts:92`
- `default_function_default_value` needs to be written by hand, `lexical/collections/Text/index.ts:87`
- `default_value_from_req_default_value` needs to be written by hand, `lexical/collections/Text/index.ts:167`
- `dependent_on_field_with_default_value_before_change` needs to be written by hand, `lexical/collections/Text/index.ts:120`
- `field_with_default_value_default_value` needs to be written by hand, `lexical/collections/Text/index.ts:109`
- `text_before_duplicate` needs to be written by hand, `lexical/collections/Text/index.ts:18`
- `text_fields_frontend_url` needs to be written by hand, `lexical/collections/Text/index.ts:11`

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

- `load_mdx_after_read` needs to be written by hand, `lexical-mdx/mdx/hooks.ts:150`
- `save_mdx_before_change` needs to be written by hand, `lexical-mdx/mdx/hooks.ts:74`

### live_preview/blocks/archive_block

- `categories_condition` needs to be written by hand, `live-preview/blocks/ArchiveBlock/index.ts:55`
- `intro_content: editor (lexicalEditor)` has no counterpart yet, `live-preview/blocks/ArchiveBlock/index.ts:16`
- `limit_condition` needs to be written by hand, `live-preview/blocks/ArchiveBlock/index.ts:64`
- `populated_docs_condition` needs to be written by hand, `live-preview/blocks/ArchiveBlock/index.ts:87`
- `populated_docs_total_condition` needs to be written by hand, `live-preview/blocks/ArchiveBlock/index.ts:98`
- `relation_to_condition` needs to be written by hand, `live-preview/blocks/ArchiveBlock/index.ts:39`
- `selected_docs_condition` needs to be written by hand, `live-preview/blocks/ArchiveBlock/index.ts:75`

### live_preview/blocks/call_to_action

- `rich_text: editor (lexicalEditor)` has no counterpart yet, `live-preview/blocks/CallToAction/index.ts:20`

### live_preview/blocks/content

- `link_condition` needs to be written by hand, `live-preview/blocks/Content/index.ts:45`
- `rich_text: editor (lexicalEditor)` has no counterpart yet, `live-preview/blocks/Content/index.ts:36`

### live_preview/collections/conditional_url

- `conditional_url_frontend_url` needs to be written by hand, `live-preview/collections/ConditionalURL.ts:13`
- `conditional_url_preview` needs to be written by hand, `live-preview/collections/ConditionalURL.ts:11`
- `conditional_url_url` needs to be written by hand, `live-preview/collections/ConditionalURL.ts:9`

### live_preview/collections/custom_live_preview

- `custom_live_preview_preview` needs to be written by hand, `live-preview/collections/CustomLivePreview.ts:25`

### live_preview/collections/pages

- `pages_preview` needs to be written by hand, `live-preview/collections/Pages.ts:25`
- `rich_text_lexical: editor (lexicalEditor)` has no counterpart yet, `live-preview/collections/Pages.ts:92`
- `rich_text_lexical_localized: editor (lexicalEditor)` has no counterpart yet, `live-preview/collections/Pages.ts:104`

### live_preview/collections/posts

- `posts_preview` needs to be written by hand, `live-preview/collections/Posts.ts:22`
- `related_posts_filter_options` needs to be written by hand, `live-preview/collections/Posts.ts:66`

### live_preview/collections/ssr

- `ssr_preview` needs to be written by hand, `live-preview/collections/SSR.ts:27`

### live_preview/collections/ssr_autosave

- `ssr_autosave_preview` needs to be written by hand, `live-preview/collections/SSRAutosave.ts:34`

### live_preview/fields/hero

- `media_condition` needs to be written by hand, `live-preview/fields/hero.ts:43`
- `rich_text: editor (lexicalEditor)` has no counterpart yet, `live-preview/fields/hero.ts:35`

### live_preview/fields/link

- `reference_condition` needs to be written by hand, `live-preview/fields/link.ts:84`
- `url_condition` needs to be written by hand, `live-preview/fields/link.ts:93`

### live_preview/utilities/format_live_preview_url

- `format_live_preview_url` needs to be written by hand, `live-preview/utilities/formatLivePreviewURL.ts:3`

### llm_instructions/config

- `access` needs to be written by hand, `llm-instructions/config.ts:47`

### localization/collections/locale_validation

- `array_text_validate` needs to be written by hand, `localization/collections/LocaleValidation/index.ts:67`
- `json_text_validate` needs to be written by hand, `localization/collections/LocaleValidation/index.ts:58`
- `matching_text_validate` needs to be written by hand, `localization/collections/LocaleValidation/index.ts:33`
- `validate_matching_text` needs to be written by hand, `localization/collections/LocaleValidation/index.ts:12`

### localization/collections/localized_field_access

- `notes_read_access` needs to be written by hand, `localization/collections/LocalizedFieldAccess/index.ts:21`

### localization/collections/rich_text

- `lexical: editor (lexicalEditor)` has no counterpart yet, `localization/collections/RichText/index.ts:14`

### localization/config

- `cannot_create_default_locale_create_access` needs to be written by hand, `localization/config.ts:402`
- `filter_available_locales` needs to be written by hand, `localization/config.ts:820`
- `locale_restricted_update_access` needs to be written by hand, `localization/config.ts:416`
- `localized_posts_frontend_url` needs to be written by hand, `localization/config.ts:139`
- `prevent_publication_status_change` needs to be written by hand, `localization/config.ts:83`
- `publication_async_field_hook_before_operation` needs to be written by hand, `localization/config.ts:566`
- `publication_before_operation_before_operation` needs to be written by hand, `localization/config.ts:531`
- `publication_before_operation_global_before_operation` needs to be written by hand, `localization/config.ts:722`
- `publication_field_access_global_status_before_validate` needs to be written by hand, `localization/config.ts:774`
- `publication_field_access_global_status_update_access` needs to be written by hand, `localization/config.ts:769`
- `publication_hook_before_change` needs to be written by hand, `localization/config.ts:586`
- `publication_hook_global_before_change` needs to be written by hand, `localization/config.ts:799`
- `publication_sanitize_global_before_operation` needs to be written by hand, `localization/config.ts:743`
- `status_before_validate` needs to be written by hand, `localization/config.ts:508`
- `status_update_access` needs to be written by hand, `localization/config.ts:503`
- `title_before_change` needs to be written by hand, `localization/config.ts:552`

### locked_documents/collections/users

- `users_read_access` needs to be written by hand, `locked-documents/collections/Users/index.ts:12`

### payload_cloud/config

- `plugins (payloadCloudPlugin)` is not ported, `payload-cloud/config.ts:30`
- `upload.transformers` has no counterpart yet, `payload-cloud/config.ts:36`

### plugin_cloud_storage/collections/media

- `media_create_access` needs to be written by hand, `plugin-cloud-storage/collections/Media.ts:6`
- `media_update_access` needs to be written by hand, `plugin-cloud-storage/collections/Media.ts:9`

### plugin_cloud_storage/collections/media_with_throwing_hook

- `media_with_throwing_hook_after_change` needs to be written by hand, `plugin-cloud-storage/collections/MediaWithThrowingHook.ts:32`

### plugin_cloud_storage/collections/unversioned_cloud_media

- `unversioned_cloud_media_after_change` needs to be written by hand, `plugin-cloud-storage/collections/UnversionedCloudMedia.ts:12`

### plugin_cloud_storage/collections/versioned_cloud_media

- `versioned_cloud_media_after_change` needs to be written by hand, `plugin-cloud-storage/collections/VersionedCloudMedia.ts:17`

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

- `post_storage_r2_multi_part_upload_handler` needs to be written by hand, `plugin-cloud-storage/r2.ts:11`

### plugin_ecommerce/config

- `plugins (ecommercePlugin)` is not ported, `plugin-ecommerce/config.ts:45`

### plugin_form_builder/collections/pages

- `pages_frontend_url` needs to be written by hand, `plugin-form-builder/collections/Pages.ts:36`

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

### plugin_import_export/collections/posts_exports_only

- `posts_exports_only_read_access` needs to be written by hand, `plugin-import-export/collections/PostsExportsOnly.ts:27`

### plugin_import_export/collections/posts_imports_only

- `posts_imports_only_create_access` needs to be written by hand, `plugin-import-export/collections/PostsImportsOnly.ts:19`
- `posts_imports_only_update_access` needs to be written by hand, `plugin-import-export/collections/PostsImportsOnly.ts:25`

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

- `jobs_collection_overrides` needs to be written by hand, `plugin-import-export/config.ts:125`
- `plugins (importExportPlugin)` is not ported, `plugin-import-export/config.ts:145`
- `storage` has no counterpart yet, `plugin-import-export/config.ts:410`

### plugin_mcp/collections/field_types

- `group_field_condition` needs to be written by hand, `plugin-mcp/collections/FieldTypes.ts:114`

### plugin_mcp/collections/media

- `upload.uploadInstructions` has no counterpart yet, `plugin-mcp/collections/Media.ts:23`

### plugin_mcp/collections/pages

- `pages_update_access` needs to be written by hand, `plugin-mcp/collections/Pages.ts:11`

### plugin_mcp/collections/posts

- `posts_before_read` needs to be written by hand, `plugin-mcp/collections/Posts.ts:50`

### plugin_mcp/config

- `access` needs to be written by hand, `plugin-mcp/config.ts:64`
- `get_health_handler` needs to be written by hand, `plugin-mcp/config.ts:31`
- `plugins (mcpPlugin)` is not ported, `plugin-mcp/config.ts:90`
- `plugins` is not ported, `plugin-mcp/config.ts:66`

### plugin_multi_tenant/collections/menu_items

- `collection_tenant_read_access` needs to be written by hand, `plugin-multi-tenant/collections/MenuItems.ts:7`
- `collection_tenant_update_and_delete_access` needs to be written by hand, `plugin-multi-tenant/collections/MenuItems.ts:46`
- `content: editor (lexicalEditor)` has no counterpart yet, `plugin-multi-tenant/collections/MenuItems.ts:99`
- `food_items_create_access` needs to be written by hand, `plugin-multi-tenant/collections/MenuItems.ts:75`

### plugin_multi_tenant/collections/multi_tenant_posts

- `multi_tenant_posts_update_access` needs to be written by hand, `plugin-multi-tenant/collections/MultiTenantPosts.ts:8`

### plugin_multi_tenant/collections/tenants

- `tenant_access` needs to be written by hand, `plugin-multi-tenant/collections/Tenants.ts:5`

### plugin_multi_tenant/config

- `plugins (multiTenantPlugin)` is not ported, `plugin-multi-tenant/config.base.ts:102`

### plugin_multi_tenant/config_base

- `filter_available_locales` needs to be written by hand, `plugin-multi-tenant/config.base.ts:165`
- `post_unassign_tenant_id_handler` needs to be written by hand, `plugin-multi-tenant/config.base.ts:88`

### plugin_multi_tenant/config_conditional_provider

- `plugins (multiTenantPlugin)` is not ported, `plugin-multi-tenant/config.base.ts:102`

### plugin_nested_docs/collections/categories

- `categories_read_access` needs to be written by hand, `plugin-nested-docs/collections/Categories.ts:9`

### plugin_nested_docs/collections/populate_full_title

- `populate_full_title` needs to be written by hand, `plugin-nested-docs/collections/populateFullTitle.ts:16`

### plugin_nested_docs/config

- `plugins (nestedDocsPlugin)` is not ported, `plugin-nested-docs/config.ts:29`
- `plugins (nestedDocsPlugin)` is not ported, `plugin-nested-docs/config.ts:34`

### plugin_redirects/config

- `plugins (redirectsPlugin)` is not ported, `plugin-redirects/config.ts:53`

### plugin_search/config

- `plugins (searchPlugin)` is not ported, `plugin-search/config.ts:120`
- `plugins (searchPlugin)` is not ported, `plugin-search/config.ts:62`

### plugin_sentry/config

- `get_exception_handler` needs to be written by hand, `plugin-sentry/config.ts:29`
- `plugins (sentryPlugin)` is not ported, `plugin-sentry/config.ts:37`

### plugin_seo/collections/pages

- `featured_media_after_change` needs to be written by hand, `plugin-seo/collections/Pages.ts:64`
- `pages_after_read` needs to be written by hand, `plugin-seo/collections/Pages.ts:19`
- `pages_frontend_url` needs to be written by hand, `plugin-seo/collections/Pages.ts:39`
- `pages_read_access` needs to be written by hand, `plugin-seo/collections/Pages.ts:8`

### plugin_seo/collections/pages_with_imported_fields

- `pages_with_imported_fields_frontend_url` needs to be written by hand, `plugin-seo/collections/PagesWithImportedFields.ts:19`

### plugin_seo/collections/users

- `users_admin_access` needs to be written by hand, `plugin-seo/collections/Users.ts:6`

### plugin_seo/config

- `plugins (seoPlugin)` is not ported, `plugin-seo/config.ts:80`

### plugin_seo/globals/site_settings

- `site_settings_read_access` needs to be written by hand, `plugin-seo/globals/SiteSettings.ts:8`

### plugin_stripe/collections/users

- `users_admin_access` needs to be written by hand, `plugin-stripe/collections/Users.ts:6`

### plugin_stripe/config

- `plugins (stripePlugin)` is not ported, `plugin-stripe/config.ts:35`

### plugins/config

- `plugin` needs to be written by hand, `plugins/config.ts:102`
- `plugins` is not ported, `plugins/config.ts:101`

### query_presets/config

- `access_2` needs to be written by hand, `query-presets/config.ts:52`
- `access_3` needs to be written by hand, `query-presets/config.ts:59`
- `access_4` needs to be written by hand, `query-presets/config.ts:69`
- `access` needs to be written by hand, `query-presets/config.ts:37`
- `filter_constraints` needs to be written by hand, `query-presets/config.ts:75`
- `read` needs to be written by hand, `query-presets/config.ts:30`
- `update` needs to be written by hand, `query-presets/config.ts:31`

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

- `jobs_collection_overrides` needs to be written by hand, `queues/getConfig.ts:130`
- `posts_after_change` needs to be written by hand, `queues/getConfig.ts:88`

### queues/runners/update_post

- `update_post_step1` needs to be written by hand, `queues/runners/updatePost.ts:3`
- `update_post_step2` needs to be written by hand, `queues/runners/updatePost.ts:28`

### queues/tasks/create_simple_retries0_task

- `create_simple_retries0_handler` needs to be written by hand, `queues/tasks/CreateSimpleRetries0Task.ts:24`

### queues/tasks/create_simple_retries_undefined_task

- `create_simple_retries_undefined_handler` needs to be written by hand, `queues/tasks/CreateSimpleRetriesUndefinedTask.ts:23`

### queues/tasks/create_simple_task

- `create_simple_handler` needs to be written by hand, `queues/tasks/CreateSimpleTask.ts:24`

### queues/tasks/create_simple_with_duplicate_message_task

- `create_simple_with_duplicate_message_handler` needs to be written by hand, `queues/tasks/CreateSimpleWithDuplicateMessageTask.ts:25`

### queues/tasks/do_nothing_task

- `do_nothing_task_handler` needs to be written by hand, `queues/tasks/DoNothingTask.ts:15`

### queues/tasks/every_second_max2_task

- `every_second_max2_after_schedule` needs to be written by hand, `queues/tasks/EverySecondMax2Task.ts:31`
- `every_second_max2_before_schedule` needs to be written by hand, `queues/tasks/EverySecondMax2Task.ts:14`
- `every_second_max2_handler` needs to be written by hand, `queues/tasks/EverySecondMax2Task.ts:53`

### queues/tasks/every_second_task

- `every_second_after_schedule` needs to be written by hand, `queues/tasks/EverySecondTask.ts:18`
- `every_second_before_schedule` needs to be written by hand, `queues/tasks/EverySecondTask.ts:9`
- `every_second_handler` needs to be written by hand, `queues/tasks/EverySecondTask.ts:40`

### queues/tasks/self_cancel_task

- `self_cancel_handler` needs to be written by hand, `queues/tasks/SelfCancelTask.ts:15`

### queues/tasks/throw_error_task

- `throw_error_handler` needs to be written by hand, `queues/tasks/ThrowErrorTask.ts:8`

### queues/workflows/exclusive_concurrency

- `exclusive_concurrency_concurrency` needs to be written by hand, `queues/workflows/exclusiveConcurrency.ts:24`
- `exclusive_concurrency_handler` needs to be written by hand, `queues/workflows/exclusiveConcurrency.ts:25`

### queues/workflows/fails_immediately

- `fails_immediately_handler` needs to be written by hand, `queues/workflows/failsImmediately.ts:7`

### queues/workflows/fast_parallel_task_workflow

- `fast_parallel_task_handler` needs to be written by hand, `queues/workflows/fastParallelTaskWorkflow.ts:12`

### queues/workflows/inline_task_test

- `inline_task_test_handler` needs to be written by hand, `queues/workflows/inlineTaskTest.ts:12`

### queues/workflows/inline_task_test_delayed

- `inline_task_test_delayed_handler` needs to be written by hand, `queues/workflows/inlineTaskTestDelayed.ts:12`

### queues/workflows/long_running

- `long_running_handler` needs to be written by hand, `queues/workflows/longRunning.ts:16`

### queues/workflows/no_concurrency

- `no_concurrency_handler` needs to be written by hand, `queues/workflows/noConcurrency.ts:23`

### queues/workflows/no_retries_set

- `workflow_no_retries_set_handler` needs to be written by hand, `queues/workflows/noRetriesSet.ts:12`

### queues/workflows/parallel_task_workflow

- `parallel_task_handler` needs to be written by hand, `queues/workflows/parallelTaskWorkflow.ts:12`

### queues/workflows/queue_specific_concurrency

- `queue_specific_concurrency_concurrency` needs to be written by hand, `queues/workflows/queueSpecificConcurrency.ts:24`
- `queue_specific_concurrency_handler` needs to be written by hand, `queues/workflows/queueSpecificConcurrency.ts:25`

### queues/workflows/retries0

- `workflow_retries0_handler` needs to be written by hand, `queues/workflows/retries0.ts:13`

### queues/workflows/retries_backoff_test

- `retries_backoff_test_handler` needs to be written by hand, `queues/workflows/retriesBackoffTest.ts:12`

### queues/workflows/retries_rollback_test

- `retries_rollback_test_handler` needs to be written by hand, `queues/workflows/retriesRollbackTest.ts:12`

### queues/workflows/retries_test

- `retries_test_handler` needs to be written by hand, `queues/workflows/retriesTest.ts:12`

### queues/workflows/retries_workflow_level_test

- `retries_workflow_level_test_handler` needs to be written by hand, `queues/workflows/retriesWorkflowLevelTest.ts:13`

### queues/workflows/self_cancel

- `self_cancel_handler` needs to be written by hand, `queues/workflows/selfCancel.ts:14`

### queues/workflows/sub_task

- `sub_task_handler` needs to be written by hand, `queues/workflows/subTask.ts:12`

### queues/workflows/sub_task_fails

- `sub_task_fails_handler` needs to be written by hand, `queues/workflows/subTaskFails.ts:13`

### queues/workflows/supersedes_concurrency

- `supersedes_concurrency_concurrency` needs to be written by hand, `queues/workflows/supersedesConcurrency.ts:24`
- `supersedes_concurrency_handler` needs to be written by hand, `queues/workflows/supersedesConcurrency.ts:28`

### queues/workflows/throws_in_handler_no_retries

- `throws_in_handler_no_retries_handler` needs to be written by hand, `queues/workflows/throwsInHandlerNoRetries.ts:7`

### queues/workflows/throws_in_handler_retries1

- `throws_in_handler_retries1_handler` needs to be written by hand, `queues/workflows/throwsInHandlerRetries1.ts:7`

### queues/workflows/update_post

- `update_post_handler` needs to be written by hand, `queues/workflows/updatePost.ts:20`

### queues/workflows/workflow_and_tasks_retries_undefined

- `workflow_and_tasks_retries_undefined_handler` needs to be written by hand, `queues/workflows/workflowAndTasksRetriesUndefined.ts:13`

### queues/workflows/workflow_retries2_tasks_retries0

- `workflow_retries2_tasks_retries0_handler` needs to be written by hand, `queues/workflows/workflowRetries2TasksRetries0.ts:14`

### queues/workflows/workflow_retries2_tasks_retries_undefined

- `workflow_retries2_tasks_retries_undefined_handler` needs to be written by hand, `queues/workflows/workflowRetries2TasksRetriesUndefined.ts:14`

### relationships/config

- `default_access` needs to be written by hand, `relationships/config.ts:28`

### select/collections/force_select

- `force_select_select` needs to be written by hand, `select/collections/ForceSelect/index.tsx:19`

### select/collections/pages

- `rich_text_lexical: editor (lexicalEditor)` has no counterpart yet, `select/collections/Pages/index.ts:76`

### select/config

- `editor (lexicalEditor)` has no counterpart yet, `select/getConfig.ts:115`

### select/config_postgreslogs

- `db (postgresAdapter)` has no counterpart yet, `select/config.postgreslogs.ts:21`
- `editor (lexicalEditor)` has no counterpart yet, `select/config.postgreslogs.ts:19`

### select/get_config

- `force_select_global_select` needs to be written by hand, `select/getConfig.ts:149`

### server_url/config

- `editor (lexicalEditor)` has no counterpart yet, `server-url/config.ts:20`

### sizes_to_variants/config

- `upload.transformers` has no counterpart yet, `sizes-to-variants/config.ts:30`

### sort/config

- `post_seed_handler` needs to be written by hand, `sort/config.ts:37`

### storage_azure/client_uploads/collections/media_header_only

- `media_header_only_before_validate` needs to be written by hand, `storage-azure/client-uploads/collections/MediaHeaderOnly.ts:18`

### storage_azure/client_uploads/collections/media_header_only_with_sizes

- `media_header_only_with_sizes_before_validate` needs to be written by hand, `storage-azure/client-uploads/collections/MediaHeaderOnlyWithSizes.ts:21`

### storage_azure/client_uploads/collections/media_with_doc_prefix

- `prefix_default_value` needs to be written by hand, `storage-azure/client-uploads/collections/MediaWithDocPrefix.ts:14`

### storage_azure/client_uploads/config

- `media_modify_response_headers` needs to be written by hand, `modifyResponseHeaders of a package`
- `storage` has no counterpart yet, `storage-azure/client-uploads/config.ts:64`
- `upload.transformers` has no counterpart yet, `storage-azure/client-uploads/config.ts:92`

### storage_azure/config

- `storage` has no counterpart yet, `storage-azure/config.ts:49`
- `upload.transformers` has no counterpart yet, `storage-azure/config.ts:25`

### storage_azure/public_access_config

- `storage` has no counterpart yet, `storage-azure/publicAccess.config.ts:47`

### storage_azure/streaming_uploads_config

- `storage` has no counterpart yet, `storage-azure/streamingUploads.config.ts:31`

### storage_azure/upload_sessions/collections/videos

- `videos_create_access` needs to be written by hand, `storage-azure/upload-sessions/collections/Videos.ts:8`
- `videos_update_access` needs to be written by hand, `storage-azure/upload-sessions/collections/Videos.ts:10`

### storage_azure/upload_sessions/config

- `storage` has no counterpart yet, `storage-azure/upload-sessions/config.ts:30`

### storage_gcs/collections/media

- `media_modify_response_headers` needs to be written by hand, `storage-gcs/collections/Media.ts:6`

### storage_gcs/config

- `storage` has no counterpart yet, `storage-gcs/config.ts:49`
- `upload.transformers` has no counterpart yet, `storage-gcs/config.ts:25`

### storage_gcs/upload_sessions/collections/videos

- `videos_create_access` needs to be written by hand, `storage-gcs/upload-sessions/collections/Videos.ts:8`
- `videos_update_access` needs to be written by hand, `storage-gcs/upload-sessions/collections/Videos.ts:10`

### storage_gcs/upload_sessions/config

- `storage` has no counterpart yet, `storage-gcs/upload-sessions/config.ts:45`

### storage_r2/collections/media

- `media_modify_response_headers` needs to be written by hand, `storage-r2/collections/Media.ts:6`

### storage_r2/config

- `storage` has no counterpart yet, `storage-r2/config.ts:48`
- `upload.transformers` has no counterpart yet, `storage-r2/config.ts:70`

### storage_r2/upload_sessions/collections/videos

- `videos_create_access` needs to be written by hand, `storage-r2/upload-sessions/collections/Videos.ts:8`
- `videos_update_access` needs to be written by hand, `storage-r2/upload-sessions/collections/Videos.ts:10`

### storage_r2/upload_sessions/config

- `storage` has no counterpart yet, `storage-r2/upload-sessions/config.ts:34`

### storage_s3/client_uploads/config

- `storage` has no counterpart yet, `storage-s3/client-uploads/config.ts:45`
- `upload.transformers` has no counterpart yet, `storage-s3/client-uploads/config.ts:77`

### storage_s3/collections/media

- `media_create_access` needs to be written by hand, `storage-s3/collections/Media.ts:6`
- `media_modify_response_headers` needs to be written by hand, `storage-s3/collections/Media.ts:10`
- `media_update_access` needs to be written by hand, `storage-s3/collections/Media.ts:7`

### storage_s3/collections/media_with_dynamic_prefix

- `media_with_dynamic_prefix_before_operation` needs to be written by hand, `storage-s3/collections/MediaWithDynamicPrefix.ts:18`

### storage_s3/config

- `storage` has no counterpart yet, `storage-s3/config.ts:52`
- `upload.transformers` has no counterpart yet, `storage-s3/config.ts:109`

### storage_s3/search_before_s3_config

- `plugins (searchPlugin)` is not ported, `storage-s3/searchBeforeS3.config.ts:30`
- `storage` has no counterpart yet, `storage-s3/searchBeforeS3.config.ts:40`

### storage_s3/upload_sessions/collections/images_transformed

- `images_transformed_create_access` needs to be written by hand, `storage-s3/upload-sessions/collections/ImagesTransformed.ts:10`

### storage_s3/upload_sessions/collections/videos

- `videos_before_change` needs to be written by hand, `storage-s3/upload-sessions/collections/Videos.ts:15`
- `videos_create_access` needs to be written by hand, `storage-s3/upload-sessions/collections/Videos.ts:9`
- `videos_update_access` needs to be written by hand, `storage-s3/upload-sessions/collections/Videos.ts:11`

### storage_s3/upload_sessions/collections/videos_with_drafts

- `validate_title` needs to be written by hand, `storage-s3/upload-sessions/collections/VideosWithDrafts.ts:11`

### storage_s3/upload_sessions/config

- `storage` has no counterpart yet, `storage-s3/upload-sessions/config.ts:80`
- `upload.transformers` has no counterpart yet, `storage-s3/upload-sessions/config.ts:126`

### storage_vercel_blob/client_uploads/config

- `storage` has no counterpart yet, `storage-vercel-blob/client-uploads/config.ts:30`

### storage_vercel_blob/client_uploads/config_composite_prefixes

- `storage` has no counterpart yet, `storage-vercel-blob/client-uploads/config.compositePrefixes.ts:30`

### storage_vercel_blob/collections/media

- `media_modify_response_headers` needs to be written by hand, `storage-vercel-blob/collections/Media.ts:6`

### storage_vercel_blob/collections/media_with_dynamic_prefix

- `media_with_dynamic_prefix_before_operation` needs to be written by hand, `storage-vercel-blob/collections/MediaWithDynamicPrefix.ts:20`

### storage_vercel_blob/config

- `storage` has no counterpart yet, `storage-vercel-blob/config.ts:54`
- `upload.transformers` has no counterpart yet, `storage-vercel-blob/config.ts:83`

### storage_vercel_blob/upload_sessions/collections/videos

- `videos_create_access` needs to be written by hand, `storage-vercel-blob/upload-sessions/collections/Videos.ts:8`
- `videos_update_access` needs to be written by hand, `storage-vercel-blob/upload-sessions/collections/Videos.ts:10`

### storage_vercel_blob/upload_sessions/config

- `storage` has no counterpart yet, `storage-vercel-blob/upload-sessions/config.ts:27`

### trailing_slash/seed

- `seed` needs to be written by hand, `trailing-slash/seed/index.ts:5`

### trash/collections/differentiated_trash_collection

- `differentiated_trash_collection_delete_access` needs to be written by hand, `trash/collections/DifferentiatedTrashCollection/index.ts:22`

### trash/collections/registrations

- `registrations_after_change` needs to be written by hand, `trash/collections/Registrations/index.ts:29`

### trash/collections/restricted_collection

- `restricted_collection_delete_access` needs to be written by hand, `trash/collections/RestrictedCollection/index.ts:11`

### trash/config

- `editor (lexicalEditor)` has no counterpart yet, `trash/config.ts:33`

### types/config

- `editor (lexicalEditor)` has no counterpart yet, `types/config.ts:244`
- `post_process_2` needs to be written by hand, `types/config.ts:297`
- `post_process` needs to be written by hand, `types/config.ts:292`
- `rich_text: editor (lexicalEditor)` has no counterpart yet, `types/config.ts:217`
- `users_plural` needs to be written by hand, `plural of a package`
- `users_singular` needs to be written by hand, `singular of a package`

### upload_dynamic/collections/dynamic_media

- `dynamic_media_handlers` needs to be written by hand, `upload-dynamic/collections/DynamicMedia.ts:19`
- `dynamic_media_read_access` needs to be written by hand, `upload-dynamic/collections/DynamicMedia.ts:13`

### upload_dynamic/config

- `plugins (cloudStoragePlugin)` is not ported, `upload-dynamic/config.ts:40`
- `upload.transformers` has no counterpart yet, `upload-dynamic/config.ts:57`

### upload_transformers/collections/contract_media

- `contract_media_before_change` needs to be written by hand, `upload-transformers/collections/ContractMedia/index.ts:8`
- `contract_media_before_validate` needs to be written by hand, `upload-transformers/collections/ContractMedia/index.ts:8`

### upload_transformers/collections/no_local_storage_hook_variant_media

- `store_variant_files` needs to be written by hand, `upload-transformers/collections/NoLocalStorageHookVariantMedia/index.ts:9`

### upload_transformers/collections/transformer_media

- `transformer_media_after_change` needs to be written by hand, `upload-transformers/collections/TransformerMedia/index.ts:37`
- `transformer_media_before_change` needs to be written by hand, `upload-transformers/collections/TransformerMedia/index.ts:42`
- `transformer_media_before_delete` needs to be written by hand, `upload-transformers/collections/TransformerMedia/index.ts:48`
- `transformer_media_read_access` needs to be written by hand, `upload-transformers/collections/TransformerMedia/index.ts:17`

### upload_transformers/config

- `upload.transformers` has no counterpart yet, `upload-transformers/config.ts:83`

### uploads/collections/admin_thumbnail_with_search_queries

- `admin_thumbnail_with_search_queries_after_read` needs to be written by hand, `uploads/collections/AdminThumbnailWithSearchQueries/index.ts:14`

### uploads/collections/bulk_uploads_hook_error

- `bulk_uploads_hook_error_before_change` needs to be written by hand, `uploads/collections/BulkUploadsHookError/index.ts:32`

### uploads/collections/client_upload_temp_file

- `client_upload_temp_file_before_change` needs to be written by hand, `uploads/collections/ClientUploadTempFile/index.ts:37`
- `client_upload_temp_file_handlers` needs to be written by hand, `uploads/collections/ClientUploadTempFile/index.ts:48`

### uploads/config

- `file_access_media_before_change` needs to be written by hand, `uploads/config.ts:1093`
- `hide_file_input_on_create_before_operation` needs to be written by hand, `uploads/config.ts:918`
- `skip_safe_fetch_header_filter_external_file_header_filter` needs to be written by hand, `uploads/config.ts:638`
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

### v4/collections/users

- `users_admin_access` needs to be written by hand, `v4/collections/Users/index.ts:12`

### validate/collections

- `after_read_value_after_read` needs to be written by hand, `validate/collections.ts:198`
- `block_rich_text: editor (lexicalEditor)` has no counterpart yet, `validate/collections.ts:158`
- `created_by_before_validate` needs to be written by hand, ` of a package`
- `created_by_create_access` needs to be written by hand, `create of a package`
- `created_by_label` needs to be written by hand, `label of a package`
- `created_by_update_access` needs to be written by hand, `update of a package`
- `explicitly_validated_validate` needs to be written by hand, `validate/collections.ts:409`
- `id_validate` needs to be written by hand, `validate/collections.ts:805`
- `locale_sensitive_value_validate` needs to be written by hand, `validate/collections.ts:170`
- `location_validate` needs to be written by hand, `validate/collections.ts:188`
- `nested_localized_array_before_validate` needs to be written by hand, `validate/collections.ts:557`
- `title_after_read` needs to be written by hand, `validate/collections.ts:488`
- `title_before_change` needs to be written by hand, `validate/collections.ts:109`
- `title_before_validate` needs to be written by hand, `validate/collections.ts:120`
- `title_validate_access` needs to be written by hand, `validate/collections.ts:484`
- `title_validate` needs to be written by hand, `validate/collections.ts:145`
- `unique_value_before_change` needs to be written by hand, `validate/collections.ts:842`
- `update_protected_update_access` needs to be written by hand, `validate/collections.ts:390`
- `update_protected_validate` needs to be written by hand, `validate/collections.ts:399`
- `validation_custom_buttons_items_before_validate` needs to be written by hand, `validate/collections.ts:720`
- `validation_custom_buttons_items_validate_access` needs to be written by hand, `validate/collections.ts:681`
- `validation_fallback_items_update_access` needs to be written by hand, `validate/collections.ts:365`
- `validation_items_before_change` needs to be written by hand, `validate/collections.ts:288`
- `validation_items_before_validate` needs to be written by hand, `validate/collections.ts:342`
- `validation_items_create_access` needs to be written by hand, `validate/collections.ts:78`
- `validation_items_delete_access` needs to be written by hand, `validate/collections.ts:82`
- `validation_items_read_access` needs to be written by hand, `validate/collections.ts:86`
- `validation_items_update_access` needs to be written by hand, `validate/collections.ts:90`
- `validation_items_validate_access` needs to be written by hand, `validate/collections.ts:94`
- `validation_publish_items_before_validate` needs to be written by hand, `validate/collections.ts:601`
- `validation_publish_items_title_before_change` needs to be written by hand, `validate/collections.ts:502`
- `validation_publish_items_title_validate` needs to be written by hand, `validate/collections.ts:518`
- `validation_where_items_before_validate` needs to be written by hand, `validate/collections.ts:455`
- `validation_where_items_update_access` needs to be written by hand, `validate/collections.ts:420`

### validate/collections/input_schema

- `body: editor (lexicalEditor)` has no counterpart yet, `validate/collections/InputSchema.ts:41`

### validate/config

- `filter_available_locales` needs to be written by hand, `validate/config.ts:39`
- `validation_write_guard_probe_handler` needs to be written by hand, `validate/config.ts:31`

### validate/globals

- `after_read_value_after_read` needs to be written by hand, `validate/globals.ts:87`
- `get_validation_source_access` needs to be written by hand, `validate/globals.ts:171`
- `location_validate` needs to be written by hand, `validate/globals.ts:77`
- `validation_access_source_settings_before_validate` needs to be written by hand, `validate/globals.ts:234`
- `validation_denied_settings_before_validate` needs to be written by hand, `validate/globals.ts:144`
- `validation_denied_settings_update_access` needs to be written by hand, `validate/globals.ts:133`
- `validation_draft_source_settings_before_validate` needs to be written by hand, `validate/globals.ts:202`
- `validation_fallback_settings_update_access` needs to be written by hand, `validate/globals.ts:110`
- `validation_settings_before_validate` needs to be written by hand, `validate/globals.ts:98`
- `validation_settings_read_access` needs to be written by hand, `validate/globals.ts:30`
- `validation_settings_update_access` needs to be written by hand, `validate/globals.ts:34`
- `validation_settings_validate_access` needs to be written by hand, `validate/globals.ts:38`

### validate/shared

- `validate_after_read_previous_value` needs to be written by hand, `validate/shared.ts:40`

### validate/write_safety

- `run_write_attempt` needs to be written by hand, `validate/writeSafety.ts:15`

### versions/collections/autosave

- `autosave_posts_read_access` needs to be written by hand, `versions/collections/Autosave.ts:25`
- `autosave_posts_read_versions_access` needs to be written by hand, `versions/collections/Autosave.ts:45`
- `computed_title_before_change` needs to be written by hand, `versions/collections/Autosave.ts:71`

### versions/collections/autosave_with_virtual

- `autosave_with_virtual_posts_before_validate` needs to be written by hand, `versions/collections/AutosaveWithVirtual.ts:57`
- `derive_from_title` needs to be written by hand, `versions/collections/AutosaveWithVirtual.ts:5`

### versions/collections/diff

- `richtext_with_constrained_relationship: editor (lexicalEditor)` has no counterpart yet, `versions/collections/Diff/index.ts:277`

### versions/collections/disable_publish

- `disable_publish_create_access` needs to be written by hand, `versions/collections/DisablePublish.ts:8`
- `disable_publish_update_access` needs to be written by hand, `versions/collections/DisablePublish.ts:11`

### versions/collections/drafts

- `draft_posts_after_change` needs to be written by hand, `versions/collections/Drafts.ts:78`
- `draft_posts_before_change` needs to be written by hand, `versions/collections/Drafts.ts:75`
- `draft_posts_before_validate` needs to be written by hand, `versions/collections/Drafts.ts:71`
- `draft_posts_read_access` needs to be written by hand, `versions/collections/Drafts.ts:9`
- `draft_posts_read_versions_access` needs to be written by hand, `versions/collections/Drafts.ts:39`
- `draft_posts_update_access` needs to be written by hand, `versions/collections/Drafts.ts:40`
- `relation_with_filter_options_filter_options` needs to be written by hand, `versions/collections/Drafts.ts:174`
- `title_after_change` needs to be written by hand, `versions/collections/Drafts.ts:103`
- `title_before_change` needs to be written by hand, `versions/collections/Drafts.ts:97`
- `title_before_validate` needs to be written by hand, `versions/collections/Drafts.ts:91`

### versions/collections/drafts_with_change_hook

- `title_before_change` needs to be written by hand, `versions/collections/DraftsWithChangeHook.ts:21`

### versions/collections/drafts_with_max

- `draft_with_max_posts_read_access` needs to be written by hand, `versions/collections/DraftsWithMax.ts:8`
- `draft_with_max_posts_read_versions_access` needs to be written by hand, `versions/collections/DraftsWithMax.ts:28`

### versions/collections/error_on_unpublish

- `error_on_unpublish_before_validate` needs to be written by hand, `versions/collections/ErrorOnUnpublish.ts:38`
- `validate_submitted_nested_value` needs to be written by hand, `versions/collections/ErrorOnUnpublish.ts:5`

### versions/collections/restore_access

- `restore_access_read_versions_access` needs to be written by hand, `versions/collections/RestoreAccess.ts:14`
- `restore_access_update_access` needs to be written by hand, `versions/collections/RestoreAccess.ts:26`

### versions/collections/restore_access_localized

- `restore_access_localized_update_access` needs to be written by hand, `versions/collections/RestoreAccessLocalized.ts:15`

### versions/collections/text

- `text_read_access` needs to be written by hand, `versions/collections/Text.ts:8`

### versions/collections/versions

- `version_posts_read_access` needs to be written by hand, `versions/collections/Versions.ts:8`
- `version_posts_read_versions_access` needs to be written by hand, `versions/collections/Versions.ts:15`

### versions/config

- `plugins (cloudStoragePlugin)` is not ported, `versions/config.ts:140`

### versions/globals/autosave

- `autosave_global_read_access` needs to be written by hand, `versions/globals/Autosave.ts:8`

### versions/globals/disable_publish

- `disable_publish_global_update_access` needs to be written by hand, `versions/globals/DisablePublish.ts:8`

### versions/globals/draft

- `draft_global_read_access` needs to be written by hand, `versions/globals/Draft.ts:30`

### versions/globals/draft_unlimited

- `draft_unlimited_global_read_access` needs to be written by hand, `versions/globals/DraftUnlimited.ts:30`

### versions/globals/draft_with_max

- `draft_with_max_global_read_access` needs to be written by hand, `versions/globals/DraftWithMax.ts:27`

### versions/globals/restore_access

- `restore_access_global_read_versions_access` needs to be written by hand, `versions/globals/RestoreAccess.ts:8`
- `restore_access_global_update_access` needs to be written by hand, `versions/globals/RestoreAccess.ts:16`

### versions/globals/simple_draft

- `simple_draft_global_after_change` needs to be written by hand, `versions/globals/SimpleDraft.ts:20`
- `simple_draft_global_before_change` needs to be written by hand, `versions/globals/SimpleDraft.ts:17`
- `simple_draft_global_before_validate` needs to be written by hand, `versions/globals/SimpleDraft.ts:14`
- `title_after_change` needs to be written by hand, `versions/globals/SimpleDraft.ts:41`
- `title_before_change` needs to be written by hand, `versions/globals/SimpleDraft.ts:35`
- `title_before_validate` needs to be written by hand, `versions/globals/SimpleDraft.ts:29`
