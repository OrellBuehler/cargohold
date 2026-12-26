use std::{env, sync::LazyLock};

use cargohold::{
    Document, Value,
    js::{Assign, Js, Prop, encode_uri_component, search_params},
    json,
};

fn collection_prefix_map() -> &'static Value {
    static COLLECTION_PREFIX_MAP: LazyLock<Value> =
        LazyLock::new(|| json!({ "products": "/products", "pages": "" }));
    &COLLECTION_PREFIX_MAP
}

pub fn generate_preview_path(collection: Option<&Value>, slug: Option<&Value>) -> Option<Value> {
    if slug.is_undefined() || slug.is_null() {
        return Some(Value::Null);
    }
    let encoded_slug = encode_uri_component(slug);
    let encoded_params = search_params(
        Document::new()
            .with(
                "path",
                format!(
                    "{}/{}",
                    collection_prefix_map()
                        .prop(&collection.to_text())
                        .to_text(),
                    encoded_slug
                ),
            )
            .with(
                "previewSecret",
                env::var("PREVIEW_SECRET").ok().truthy_or(""),
            ),
    );
    let url = format!("/next/preview?{}", encoded_params);
    Some(Value::from(url))
}
