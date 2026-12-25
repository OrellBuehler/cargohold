use cargohold::{AdminConfig, Config};

use crate::apps::auth::first_user::collections::first_users;

pub fn config(config: Config) -> Config {
    config
        .admin(AdminConfig::new().auto_login(false).user("first-users"))
        .collection(first_users::first_users())
}
