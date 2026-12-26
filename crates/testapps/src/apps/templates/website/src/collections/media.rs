use cargohold::{
    Collection, FieldAdmin, FieldComponents, ImageSize, Position, SharpCollection, Upload,
    document, relationship, rich_text,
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

pub fn media_sharp_options() -> SharpCollection {
    let wide = |name: &str, width| ImageSize::new(name).width(width);
    SharpCollection::new().focal_point(true).variants([
        wide("thumbnail", 300),
        wide("square", 500).height(500),
        wide("small", 600),
        wide("medium", 900),
        wide("large", 1400),
        wide("xlarge", 1920),
        wide("og", 1200).height(630).crop("center"),
    ])
}
