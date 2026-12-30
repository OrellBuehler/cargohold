#![allow(
    clippy::collapsible_if,
    clippy::module_inception,
    clippy::needless_bool
)]

mod a11y;
mod access_control;
mod admin;
mod admin_bar;
mod admin_root;
mod admin_routing;
mod array_update;
mod auth;
mod auth_api_key;
mod auth_basic;
mod auth_session;
mod authorship;
mod base_access;
mod base_path;
mod bulk_edit;
mod cli;
mod collections_graphql;
mod collections_rest;
mod community;
mod compound_index_require_exists;
mod config;
mod custom_graphql;
mod dashboard;
mod database;
mod dataloader;
mod db_adapters;
mod email;
mod email_nodemailer;
mod email_resend;
mod embed;
mod endpoints;
mod field_access_context;
mod field_error_states;
mod field_paths;
mod field_perf;
mod fields;
mod fields_relationship;
mod file_versioning;
mod folders;
mod form_state;
mod globals;
mod graphql;
mod graphql_schema_gen;
mod group_by;
mod helpers;
mod hierarchy;
mod hmr;
mod hooks;
mod i18n;
mod joins;
mod joins_polymorphic_memberships;
mod kv;
mod lexical;
mod lexical_mdx;
mod live_preview;
mod llm_instructions;
mod localization;
mod localization_rtl;
mod locked_documents;
mod login_with_username;
mod migrations_cli;
mod mongodb_schema_build_cache;
mod nested_fields;
mod payload_cloud;
mod plugin_cloud_storage;
mod plugin_ecommerce;
mod plugin_form_builder;
mod plugin_import_export;
mod plugin_mcp;
mod plugin_multi_tenant;
mod plugin_nested_docs;
mod plugin_redirects;
mod plugin_search;
mod plugin_sentry;
mod plugin_seo;
mod plugin_stripe;
mod plugins;
mod port_booking;
mod port_club;
mod port_example;
mod port_samples;
mod port_settings;
mod port_store;
mod query_presets;
mod queues;
mod relationships;
mod sdk;
mod select;
mod server_url;
mod sizes_to_variants;
mod sort;
mod storage_azure;
mod storage_gcs;
mod storage_r2;
mod storage_s3;
mod storage_vercel_blob;
mod tags;
mod templates;
mod trailing_slash;
mod trash;
mod types;
mod upload_dynamic;
mod upload_transformers;
mod uploads;
mod uuid_v7;
mod v4;
mod validate;
mod versions;

use cargohold::Config;

pub type App = fn(Config) -> Config;

pub const APPS: &[(&str, App)] = &[
    ("_community", community::config::config),
    ("a11y", a11y::config::config),
    ("access-control", access_control::config::config),
    (
        "access-control/config.postgreslogs",
        access_control::config_postgreslogs::config,
    ),
    ("admin", admin::config::config),
    ("admin-bar", admin_bar::config::config),
    ("admin-root", admin_root::config::config),
    ("admin-routing", admin_routing::config::config),
    ("array-update", array_update::config::config),
    ("auth", auth::config::config),
    ("auth-api-key", auth_api_key::config::config),
    ("auth-basic", auth_basic::config::config),
    ("auth-session", auth_session::config::config),
    ("auth/api-key", auth::api_key::config::config),
    (
        "auth/custom-strategy",
        auth::custom_strategy::config::config,
    ),
    ("auth/first-user", auth::first_user::config::config),
    (
        "auth/forgot-password-localized",
        auth::forgot_password_localized::config::config,
    ),
    ("auth/jwt", auth::jwt::config::config),
    ("auth/refresh-tokens", auth::refresh_tokens::config::config),
    ("auth/removed-token", auth::removed_token::config::config),
    ("authorship", authorship::config::config),
    (
        "authorship/config.single-auth",
        authorship::config_single_auth::config,
    ),
    ("base-access", base_access::config::config),
    ("base-path", base_path::config::config),
    ("bulk-edit", bulk_edit::config::config),
    ("cli", cli::config::config),
    ("collections-graphql", collections_graphql::config::config),
    ("collections-rest", collections_rest::config),
    (
        "compound-index-require-exists",
        compound_index_require_exists::config::config,
    ),
    ("config", config::config),
    ("custom-graphql", custom_graphql::config::config),
    ("dashboard", dashboard::config::config),
    ("database", database::config::config),
    (
        "database/circular-relation",
        database::circular_relation::config::config,
    ),
    (
        "database/config.postgreslogs",
        database::config_postgreslogs::config,
    ),
    (
        "database/migrate-to-blocks-as-json",
        database::migrate_to_blocks_as_json::config::config,
    ),
    (
        "database/migrate-to-blocks-as-json/GENERATED_after_migration.config",
        database::migrate_to_blocks_as_json::generated_after_migration_config::config,
    ),
    (
        "database/postgres-relationships-v2-v3-migration/config.textIDs",
        database::postgres_relationships_v2_v3_migration::config_text_ids::config,
    ),
    (
        "database/row-id-migration",
        database::row_id_migration::config::config,
    ),
    ("dataloader", dataloader::config::config),
    ("email", email::config::config),
    ("email-nodemailer", email_nodemailer::config::config),
    ("email-resend", email_resend::config::config),
    ("embed", embed::config::config),
    ("endpoints", endpoints::config::config),
    ("field-access-context", field_access_context::config::config),
    ("field-error-states", field_error_states::config::config),
    ("field-paths", field_paths::config::config),
    ("field-perf", field_perf::config::config),
    ("fields", fields::config::config),
    ("fields-relationship", fields_relationship::config::config),
    (
        "fields/config.blockreferences",
        fields::config_blockreferences::config,
    ),
    ("file-versioning", file_versioning::config::config),
    ("folders", folders::config::config),
    ("form-state", form_state::config::config),
    ("globals", globals::config::config),
    ("graphql", graphql::config::config),
    ("graphql-schema-gen", graphql_schema_gen::config::config),
    ("group-by", group_by::config::config),
    ("hierarchy", hierarchy::config::config),
    (
        "hierarchy/automatic-contents.config",
        hierarchy::automatic_contents_config::config,
    ),
    ("hmr", hmr::config::config),
    ("hooks", hooks::config::config),
    ("i18n", i18n::config::config),
    ("joins", joins::config::config),
    (
        "joins-polymorphic-memberships",
        joins_polymorphic_memberships::config::config,
    ),
    ("joins/drafts.config", joins::drafts_config::config),
    ("joins/hierarchy.config", joins::hierarchy_config::config),
    (
        "joins/localized-group.config",
        joins::localized_group_config::config,
    ),
    ("kv", kv::config::config),
    ("lexical", lexical::config::config),
    ("lexical-mdx", lexical_mdx::config::config),
    (
        "lexical/config.blockreferences",
        lexical::config_blockreferences::config,
    ),
    ("live-preview", live_preview::config::config),
    ("llm-instructions", llm_instructions::config::config),
    ("localization", localization::config::config),
    ("localization-rtl", localization_rtl::config::config),
    (
        "localization/localizeStatus.config",
        localization::localize_status_config::config,
    ),
    ("locked-documents", locked_documents::config::config),
    ("login-with-username", login_with_username::config::config),
    ("migrations-cli", migrations_cli::config::config),
    (
        "mongodb-schema-build-cache",
        mongodb_schema_build_cache::config::config,
    ),
    ("nested-fields", nested_fields::config::config),
    ("payload-cloud", payload_cloud::config::config),
    ("plugin-cloud-storage", plugin_cloud_storage::config::config),
    (
        "plugin-cloud-storage/config.compositePrefixes",
        plugin_cloud_storage::config_composite_prefixes::config,
    ),
    ("plugin-ecommerce", plugin_ecommerce::config::config),
    ("plugin-form-builder", plugin_form_builder::config::config),
    ("plugin-import-export", plugin_import_export::config::config),
    ("plugin-mcp", plugin_mcp::config::config),
    ("plugin-multi-tenant", plugin_multi_tenant::config::config),
    (
        "plugin-multi-tenant/config.conditionalProvider",
        plugin_multi_tenant::config_conditional_provider::config,
    ),
    ("plugin-nested-docs", plugin_nested_docs::config::config),
    ("plugin-redirects", plugin_redirects::config::config),
    ("plugin-search", plugin_search::config::config),
    ("plugin-sentry", plugin_sentry::config::config),
    ("plugin-seo", plugin_seo::config::config),
    ("plugin-stripe", plugin_stripe::config::config),
    ("plugins", plugins::config::config),
    ("port-booking", port_booking::payload_config::config),
    ("port-club", port_club::payload_config::config),
    ("port-example", port_example::payload_config::config),
    ("port-samples", port_samples::payload_config::config),
    ("port-settings", port_settings::payload_config::config),
    ("port-store", port_store::payload_config::config),
    ("query-presets", query_presets::config::config),
    ("queues", queues::config::config),
    (
        "queues/config.crashWorker",
        queues::config_crash_worker::config,
    ),
    (
        "queues/config.postgreslogs",
        queues::config_postgreslogs::config,
    ),
    ("queues/config.schedules", queues::config_schedules::config),
    (
        "queues/config.schedules-autocron",
        queues::config_schedules_autocron::config,
    ),
    ("relationships", relationships::config::config),
    ("sdk", sdk::config::config),
    ("select", select::config::config),
    (
        "select/config.postgreslogs",
        select::config_postgreslogs::config,
    ),
    ("server-url", server_url::config::config),
    ("sizes-to-variants", sizes_to_variants::config::config),
    ("sort", sort::config::config),
    ("storage-azure", storage_azure::config::config),
    (
        "storage-azure/client-uploads",
        storage_azure::client_uploads::config::config,
    ),
    (
        "storage-azure/publicAccess.config",
        storage_azure::public_access_config::config,
    ),
    (
        "storage-azure/streamingUploads.config",
        storage_azure::streaming_uploads_config::config,
    ),
    (
        "storage-azure/upload-sessions",
        storage_azure::upload_sessions::config::config,
    ),
    ("storage-gcs", storage_gcs::config::config),
    (
        "storage-gcs/upload-sessions",
        storage_gcs::upload_sessions::config::config,
    ),
    ("storage-r2", storage_r2::config::config),
    (
        "storage-r2/upload-sessions",
        storage_r2::upload_sessions::config::config,
    ),
    ("storage-s3", storage_s3::config::config),
    (
        "storage-s3/client-uploads",
        storage_s3::client_uploads::config::config,
    ),
    (
        "storage-s3/searchBeforeS3.config",
        storage_s3::search_before_s3_config::config,
    ),
    (
        "storage-s3/upload-sessions",
        storage_s3::upload_sessions::config::config,
    ),
    ("storage-vercel-blob", storage_vercel_blob::config::config),
    (
        "storage-vercel-blob/client-uploads",
        storage_vercel_blob::client_uploads::config::config,
    ),
    (
        "storage-vercel-blob/client-uploads/config.compositePrefixes",
        storage_vercel_blob::client_uploads::config_composite_prefixes::config,
    ),
    (
        "storage-vercel-blob/upload-sessions",
        storage_vercel_blob::upload_sessions::config::config,
    ),
    ("tags", tags::config::config),
    ("templates/blank", templates::blank::payload_config::config),
    (
        "templates/ecommerce",
        templates::ecommerce::payload_config::config,
    ),
    (
        "templates/website",
        templates::website::payload_config::config,
    ),
    (
        "templates/with-postgres",
        templates::with_postgres::payload_config::config,
    ),
    ("trailing-slash", trailing_slash::config::config),
    ("trash", trash::config::config),
    ("types", types::config::config),
    ("upload-dynamic", upload_dynamic::config::config),
    ("upload-transformers", upload_transformers::config::config),
    ("uploads", uploads::config::config),
    ("uuid-v7", uuid_v7::config::config),
    ("v4", v4::config::config),
    ("validate", validate::config::config),
    ("versions", versions::config::config),
];
