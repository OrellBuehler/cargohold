use cargohold::{
    CloudCollection, CloudFile,
    storage::{S3Storage, s3::S3Collection},
};

use crate::apps::helpers::shared::storage_emulators::s3_storage;

fn on(host: &'static str) -> CloudCollection {
    CloudCollection::new().file_url(move |file: CloudFile| {
        let name = file.path();
        let name = name.rsplit('/').next().unwrap_or_default();
        Some(format!("https://{host}/{}/{name}", file.prefix))
    })
}

pub fn storage(use_composite_prefixes: bool) -> S3Storage {
    let in_folder = |prefix: &str| CloudCollection::new().prefix(prefix);
    let all = || S3Collection::from(true);
    s3_storage()
        .collection("media", all())
        .collection(
            "media-with-composite-prefixes",
            in_folder("collection-prefix"),
        )
        .collection(
            "media-with-custom-url",
            on("test-cdn.example.com")
                .disable_payload_access_control(true)
                .prefix("test-prefix"),
        )
        .collection(
            "media-with-generate-file-url",
            on("cdn-proxied.example.com").prefix("test-prefix"),
        )
        .collection("media-with-overwrite", all())
        .collection("media-with-prefix", in_folder("test-prefix"))
        .collection("media-with-throwing-hook", all())
        .collection("restricted-media", all())
        .collection("versioned-s3-media", in_folder("collection-prefix"))
        .use_composite_prefixes(use_composite_prefixes)
}
