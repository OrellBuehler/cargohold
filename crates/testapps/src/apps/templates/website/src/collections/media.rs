use cargohold::{
    Collection, FieldAdmin, FieldComponents, Position, Upload, document, relationship, rich_text,
    richtext::{fixed_toolbar_feature, inline_toolbar_feature, lexical},
    text,
};

use crate::apps::templates::website::src::access::authenticated;

pub fn media() -> Collection {
    Collection::new("media")
        .create_access(authenticated::authenticated)
        .delete_access(authenticated::authenticated)
        .read_access(|_| true)
        .update_access(authenticated::authenticated)
        .field(text("alt"))
        .field(
            relationship("_h_folders", "folders")
                .admin(
                    FieldAdmin::new()
                        .position(Position::Sidebar)
                        .components(FieldComponents {
                            field: Some("@payloadcms/ui#NullField".into()),
                            ..FieldComponents::default()
                        }),
                )
                .custom(document! { "hierarchy": { "injectHeaderButton": true } })
                .has_many(false)
                .index()
                .label("Folder"),
        )
        .field(rich_text("caption").editor(lexical().features_with(|args| {
            let mut features = args.root_features;
            features.extend([fixed_toolbar_feature().into(), inline_toolbar_feature()]);
            features
        })))
        .upload(
            Upload::new()
                .static_dir("../public/media")
                .admin_thumbnail("thumbnail"),
        )
}
