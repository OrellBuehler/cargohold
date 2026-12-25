use cargohold::{AdminConfig, Collection, Config, Localization, json, select, text};

fn users() -> Collection {
    Collection::new("users")
        .auth(true)
        .field(text("localizedField").localized().required())
        .field(
            select("roles", ["admin", "editor", "moderator", "user", "viewer"])
                .default_value(json!(["user"]))
                .has_many(true)
                .label("Role")
                .required()
                .save_to_jwt(),
        )
        .versions(false)
}

pub fn config(config: Config) -> Config {
    config
        .admin(AdminConfig::new().user("users"))
        .localization(Localization::new(vec!["en".into(), "pl".into()], "en"))
        .collection(users())
        .debug(true)
}
