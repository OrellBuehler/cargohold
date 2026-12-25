use cargohold::{Collection, Config, Global, GlobalVersions, TypescriptConfig, text};

fn users() -> Collection {
    Collection::new("users").auth(true)
}

fn posts() -> Collection {
    Collection::new("posts").field(text("title"))
}

fn menu() -> Global {
    Global::new("menu")
        .versions(GlobalVersions::new().drafts(true))
        .field(text("title").default_value("Default menu title"))
}

pub fn config(config: Config) -> Config {
    config
        .collection(users())
        .collection(posts())
        .global(menu())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
