use std::sync::LazyLock;

use cargohold::{
    Collection, CollectionAdmin, Value,
    js::Assign,
    json, number,
    plugins::import_export::{FieldTransformArgs, ImportExportField},
    text,
};

pub fn export_rename_map() -> &'static Value {
    static EXPORT_RENAME_MAP: LazyLock<Value> = LazyLock::new(
        || json!({ "title": "Post Title", "excerpt": "Summary", "count": "View Count" }),
    );
    &EXPORT_RENAME_MAP
}

pub fn import_rename_map() -> &'static Value {
    static IMPORT_RENAME_MAP: LazyLock<Value> = LazyLock::new(
        || json!({ "Post Title": "title", "Summary": "excerpt", "View Count": "count" }),
    );
    &IMPORT_RENAME_MAP
}

pub fn posts_with_column_map() -> Collection {
    Collection::new("posts-with-column-map")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title").required())
        .field(text("excerpt"))
        .field(number("count"))
        .field(text("sharedName").before_export(shared_name_before_export))
        .versions(false)
}

fn shared_name_before_export(args: FieldTransformArgs) -> Option<Value> {
    args.sibling_data.assign("Display Name", args.value);
    None
}
