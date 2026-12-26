use cargohold::{
    Collection, CollectionAdmin, Value,
    js::Js,
    number,
    plugins::import_export::{FieldTransformArgs, ImportExportField},
    text,
};

pub fn posts_with_hooks() -> Collection {
    Collection::new("posts-with-hooks")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title").required())
        .field(text("secret"))
        .field(number("count"))
        .field(text("email").before_import(email_before_import))
        .versions(false)
}

fn email_before_import(args: FieldTransformArgs) -> Option<Value> {
    if args.value.type_of() == "string" {
        return args.value.lower_case().to_json();
    }
    args.value.to_json()
}
