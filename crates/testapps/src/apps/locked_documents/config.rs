use cargohold::{Config, TypescriptConfig};

use crate::apps::locked_documents::{
    collections::{
        autosave, pages, posts, server_components, simple, simple_with_versions, tests, users,
    },
    globals::{admin, autosave_global, global_with_versions, menu},
};

pub fn config(config: Config) -> Config {
    config
        .collection(autosave::autosave_collection())
        .collection(pages::pages_collection())
        .collection(posts::posts_collection())
        .collection(server_components::server_components_collection())
        .collection(simple::simple_collection())
        .collection(simple_with_versions::simple_with_versions_collection())
        .collection(tests::tests_collection())
        .collection(users::users())
        .global(admin::admin_global())
        .global(autosave_global::autosave_global())
        .global(global_with_versions::global_with_versions())
        .global(menu::menu_global())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
