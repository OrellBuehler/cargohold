use cargohold::{AdminConfig, Config, Localization};

use crate::apps::auth::api_key::collections::{
    admins, api_keys, restricted_api_keys, restricted_relationships,
};

pub fn config(config: Config) -> Config {
    config
        .admin(AdminConfig::new().auto_login(false).user("admin-users"))
        .collection(admins::admins())
        .collection(api_keys::api_keys())
        .collection(restricted_api_keys::restricted_api_keys())
        .collection(restricted_relationships::restricted_relationships())
        .localization(Localization::new(vec!["en".into(), "fr".into()], "en"))
}
