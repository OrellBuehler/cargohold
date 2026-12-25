use cargohold::{AdminConfig, Config, Localization};

use crate::apps::auth_api_key::collections::{
    api_keys, restricted_revealable_keys, revealable_keys, tenant_revealable_keys, users,
};

pub fn config(config: Config) -> Config {
    config
        .admin(AdminConfig::new().user("users"))
        .collection(users::users())
        .collection(api_keys::api_keys())
        .collection(revealable_keys::revealable_keys())
        .collection(restricted_revealable_keys::restricted_revealable_keys())
        .collection(tenant_revealable_keys::tenant_revealable_keys())
        .localization(Localization::new(vec!["en".into(), "fr".into()], "en"))
}
