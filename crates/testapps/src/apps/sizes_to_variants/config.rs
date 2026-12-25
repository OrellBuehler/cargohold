use cargohold::{Collection, Config, Upload};

fn users() -> Collection {
    Collection::new("users").auth(true)
}

fn media() -> Collection {
    Collection::new("media")
        .upload(Upload::new().static_dir("media"))
        .versions(true)
}

// Not ported yet: upload.transformers, sizes-to-variants/config.ts:30
pub fn config(config: Config) -> Config {
    config.collection(users()).collection(media())
}
