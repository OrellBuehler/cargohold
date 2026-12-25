use cargohold::{
    Access, AccessArgs, Collection, CollectionAdmin, Error, Field, FieldAdmin, Result, array,
    relationship, row, text,
};

pub fn categories() -> Collection {
    Collection::new("categories")
        .read_access(categories_read_access)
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

// Not ported yet: plugin-nested-docs/collections/Categories.ts:9
//
// ({ req }) =>
// req.user?.email === regularUser.email ? { name: { not_equals: 'Archive' } } : true
fn categories_read_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "plugin-nested-docs/collections/Categories.ts:9",
    ))
}

fn test() -> Field {
    text("test").into()
}
