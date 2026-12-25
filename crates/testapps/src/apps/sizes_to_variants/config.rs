use cargohold::{
    Collection, Config, ImageSize, SharpCollection, Upload, UploadConfig, sharp_transformer,
};

fn users() -> Collection {
    Collection::new("users").auth(true)
}

fn media() -> Collection {
    Collection::new("media")
        .upload(Upload::new().static_dir("media"))
        .versions(true)
}

pub fn config(config: Config) -> Config {
    let variants = [
        ImageSize::new("thumbnail").height(40).width(40),
        ImageSize::new("heroLarge").width(60),
    ];
    let sharp = sharp_transformer().collection("media", SharpCollection::new().variants(variants));
    config
        .collection(users())
        .collection(media())
        .upload(UploadConfig::new().transformers([sharp]))
}
