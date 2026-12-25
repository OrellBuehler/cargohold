use cargohold::{Collection, Config, relationship};

fn media() -> Collection {
    Collection::new("media")
        .field(relationship("team", "teams"))
        .versions(false)
}

fn teams() -> Collection {
    Collection::new("teams")
        .field(relationship("organization", "organizations"))
        .versions(false)
}

fn organizations() -> Collection {
    Collection::new("organizations")
        .field(relationship("image", "media"))
        .versions(false)
}

pub fn config(config: Config) -> Config {
    config
        .collection(media())
        .collection(teams())
        .collection(organizations())
}
