use cargohold::{
    Api, Collection, CollectionVersions, Document, FieldAdmin, ReadHookArgs,
    js::{Assign, Js, Prop, keys},
    point, relationship, text,
};

pub fn posts() -> Collection {
    Collection::new("posts")
        .field(
            text("title")
                .admin(FieldAdmin::new().description("The title of the post"))
                .localized()
                .required(),
        )
        .field(
            text("content")
                .admin(FieldAdmin::new().description("The content of the post"))
                .default_value("Hello World.")
                .localized(),
        )
        .field(
            relationship("author", "users")
                .admin(FieldAdmin::new().description("The author of the post")),
        )
        .field(
            point("location")
                .admin(FieldAdmin::new().description("Geographic location coordinates")),
        )
        .field(
            text("computedTitle")
                .virtual_field()
                .admin(FieldAdmin::new().description(
                    "A virtual field that is computed and not stored in the database",
                )),
        )
        .before_read(posts_before_read)
        .versions(CollectionVersions::new().drafts(true))
}

fn posts_before_read(mut args: ReadHookArgs) -> Option<Document> {
    if args.req.api == Api::Mcp {
        if args.doc.prop("title").type_of() == "object" && !args.doc.prop("title").is_null() {
            for locale in keys(args.doc.prop("title")).list().into_iter().flatten() {
                let value = format!(
                    "{} (MCP Hook Override)",
                    args.doc.prop("title").prop(&locale.to_text()).to_text()
                );
                args.doc.assign_at(&["title", &locale.to_text()], value);
            }
        } else if args.doc.prop("title").type_of() == "string" {
            let value = format!("{} (MCP Hook Override)", args.doc.prop("title").to_text());
            args.doc.assign("title", value);
        }
    }
    Some(args.doc)
}
