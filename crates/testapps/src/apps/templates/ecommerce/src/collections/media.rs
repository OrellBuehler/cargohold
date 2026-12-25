use cargohold::{
    Collection, CollectionAdmin, Upload, rich_text,
    richtext::{fixed_toolbar_feature, inline_toolbar_feature, lexical},
    text,
};

use crate::apps::templates::ecommerce::src::access::admin_only;

pub fn media() -> Collection {
    Collection::new("media")
        .admin(CollectionAdmin::new().group("Content"))
        .create_access(admin_only::admin_only)
        .delete_access(admin_only::admin_only)
        .read_access(|_| true)
        .update_access(admin_only::admin_only)
        .field(text("alt").required())
        .field(rich_text("caption").editor(lexical().features_with(|args| {
            let mut features = args.root_features;
            features.extend([fixed_toolbar_feature().into(), inline_toolbar_feature()]);
            features
        })))
        .upload(Upload::new().static_dir("../public/media"))
}
