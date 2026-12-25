use cargohold::{AdminConfig, Config, TypescriptConfig, document};

use crate::apps::form_state::collections::{
    autosave, autosave_reorder_corruption, conditions, posts,
};

pub fn config(config: Config) -> Config {
    config
        .admin(AdminConfig::new().components(document! {
            "views": {
                "ClientValidation": {
                    "Component": "./components/ClientValidationView/index.js#ClientValidationView",
                    "path": "/client-validation",
                },
            },
        }))
        .collection(autosave_reorder_corruption::autosave_reorder_corruption())
        .collection(posts::posts_collection())
        .collection(autosave::autosave_posts_collection())
        .collection(conditions::conditions_collection())
        .collection(autosave::draft_posts_collection())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
