use cargohold::{
    Config, TypescriptConfig,
    js::{Assign, Js, Prop},
    plugins::search::{BeforeSyncArgs, SearchOptions, search_plugin},
};

use crate::apps::{
    helpers::shared::storage_emulators::s3_storage,
    storage_s3::collections::{media, users},
};

pub fn config(config: Config) -> Config {
    config
        .collection(media::media())
        .collection(users::users())
        .plugin(search_plugin(
            SearchOptions::new()
                .before_sync(|args: BeforeSyncArgs| {
                    let title = args.original_doc.prop("filename").truthy_or("Untitled");
                    args.search_doc.with("title", title)
                })
                .collections(["media"]),
        ))
        .storage([s3_storage().collection("media", true)])
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
