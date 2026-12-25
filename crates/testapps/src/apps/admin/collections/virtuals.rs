use cargohold::{
    Collection, CollectionAdmin, FieldHookArgs, Value,
    js::{Js, Prop},
    relationship, text,
};

pub fn virtuals() -> Collection {
    Collection::new("virtuals")
        .admin(CollectionAdmin::new().use_as_title("virtualTitleFromPost"))
        .field(text("virtualTitleFromPost").virtual_path("post.title"))
        .field(text("textField"))
        .field(
            text("virtualText")
                .virtual_field()
                .after_read(|args: FieldHookArgs| {
                    Some(Value::from(
                        args.sibling_data
                            .prop("textField")
                            .truthy_or("no textField value")
                            .to_text(),
                    ))
                }),
        )
        .field(relationship("post", "posts"))
        .versions(false)
}
