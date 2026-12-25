use cargohold::{
    Collection, CollectionAdmin, CollectionSpecific, Config, Global, Hierarchy, TypescriptConfig,
    document, text,
};

use crate::apps::folders::collections::{media, posts, translated_labels};

fn payload_folders() -> Collection {
    Collection::new("payload-folders")
        .admin(
            CollectionAdmin::new()
                .components(document! {
                    "Icon": {
                        "clientProps": { "color": "var(--theme-success-400)" },
                        "path": "./components/ColoredFolderIcon.tsx#ColoredFolderIcon",
                    },
                })
                .use_as_title("name"),
        )
        .field(text("name").required())
        .field(text("folderSlug"))
        .folders(
            Hierarchy::new()
                .collection_specific(CollectionSpecific {
                    field_name: Some("folderType".into()),
                })
                .parent_field_name("folder"),
        )
        .versions(false)
}

fn global() -> Global {
    Global::new("global").field(text("title")).versions(false)
}

pub fn config(config: Config) -> Config {
    config
        .collection(payload_folders())
        .collection(posts::posts())
        .collection(media::media())
        .collection(translated_labels::translated_labels())
        .global(global())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
