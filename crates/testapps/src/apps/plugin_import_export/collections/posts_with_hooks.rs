use cargohold::{
    Collection, CollectionAdmin, number, plugins::import_export::ImportExportField, text,
};

use super::posts_with_field_hooks::in_lower_case;

pub fn posts_with_hooks() -> Collection {
    Collection::new("posts-with-hooks")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title").required())
        .field(text("secret"))
        .field(number("count"))
        .field(text("email").before_import(in_lower_case))
        .versions(false)
}
