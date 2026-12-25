use cargohold::{AdminConfig, Auth, Collection, Config};

fn users() -> Collection {
    Collection::new("users").auth(Auth::new().refresh_tokens(true))
}

pub fn config(config: Config) -> Config {
    config
        .admin(AdminConfig::new().user("users"))
        .collection(users())
}
