use cargohold::{
    Access, AccessArgs, Collection, CollectionAdmin, Field, FieldAdmin, array, field,
    js::{Js, Prop},
    relationship, row, text,
};

pub fn categories() -> Collection {
    Collection::new("categories")
        .read_access(|args: AccessArgs| {
            if args.req.user.prop("email").is("user@payloadcms.com") {
                Access::Where(field("name").not_equals("Archive"))
            } else {
                Access::Allow
            }
        })
        .admin(CollectionAdmin::new().use_as_title("name"))
        .field(text("name").required())
        .field(
            array("categorization")
                .localized()
                .admin(FieldAdmin::new().read_only(true).description("custom"))
                .field(
                    relationship("doc", "categories")
                        .admin(FieldAdmin::new().disabled(true))
                        .max_depth(0),
                )
                .field(
                    row()
                        .field(
                            text("url")
                                .admin(FieldAdmin::new().width("50%"))
                                .label("URL"),
                        )
                        .field(text("label").admin(FieldAdmin::new().width("50%"))),
                )
                .field(test()),
        )
        .field(
            relationship("owner", "categories")
                .admin(FieldAdmin::new().description("custom"))
                .max_depth(1),
        )
        .versions(false)
}

fn test() -> Field {
    text("test").into()
}
