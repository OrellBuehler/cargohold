use cargohold::{
    Collection, CollectionAdmin, number,
    plugins::import_export::{FieldTransformArgs, ImportExportField},
    text,
};

pub const EXPORT_RENAME_MAP: [(&str, &str); 3] = [
    ("title", "Post Title"),
    ("excerpt", "Summary"),
    ("count", "View Count"),
];

pub fn posts_with_column_map() -> Collection {
    Collection::new("posts-with-column-map")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title").required())
        .field(text("excerpt"))
        .field(number("count"))
        .field(
            text("sharedName").before_export(|args: FieldTransformArgs| {
                args.sibling_data
                    .insert("Display Name".into(), args.value.clone());
            }),
        )
        .versions(false)
}
