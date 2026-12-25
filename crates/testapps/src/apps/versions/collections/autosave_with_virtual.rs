use cargohold::{
    Autosave, BeforeValidateArgs, Collection, CollectionAdmin, CollectionVersions, Document,
    Drafts, Field, FieldAdmin, FieldHookArgs, Value, array,
    js::{Assign, Js, Prop},
    text,
};

fn derive_from_title(args: FieldHookArgs) -> Option<Value> {
    if args.sibling_data.prop("title").type_of() == "string"
        && args.sibling_data.prop("title").is_truthy()
    {
        Some(Value::from(format!(
            "derived:{}",
            args.sibling_data.prop("title").to_text()
        )))
    } else {
        Some(Value::from(""))
    }
}

fn virtual_derived_title() -> Field {
    text("titleDerived")
        .admin(FieldAdmin::new().read_only(true))
        .after_read(derive_from_title)
        .virtual_field()
        .into()
}

pub fn autosave_with_virtual() -> Collection {
    Collection::new("autosave-with-virtual-posts")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title").required())
        .field(virtual_derived_title())
        .field(
            text("editableTitle")
                .admin(FieldAdmin::new().read_only(false))
                .virtual_field(),
        )
        .field(
            array("array")
                .field(text("title"))
                .field(virtual_derived_title()),
        )
        .before_validate(autosave_with_virtual_posts_before_validate)
        .versions(
            CollectionVersions::new().drafts(Drafts::new().autosave(Autosave {
                interval: Some(100),
                ..Autosave::default()
            })),
        )
}

fn autosave_with_virtual_posts_before_validate(mut args: BeforeValidateArgs) -> Option<Document> {
    if args.data.prop("editableTitle").is_truthy() {
        let value = args.data.prop("editableTitle").cloned();
        args.data.assign("title", value);
        args.data.shift_remove("editableTitle");
    }
    Some(args.data)
}
