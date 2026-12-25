use cargohold::{AdminConfig, Config, Localization};

use crate::apps::auth::jwt::collections::{jwt_users, restricted_relationships};

pub fn config(config: Config) -> Config {
    config
        .admin(AdminConfig::new().auto_login(false).user("jwt-users"))
        .collection(jwt_users::jwt_users())
        .collection(restricted_relationships::restricted_relationships())
        .localization(Localization::new(vec!["en".into(), "fr".into()], "en"))
}
