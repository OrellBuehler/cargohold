use cargohold::{
    Collection, CollectionVersions, Document, FieldAdmin, ReadHookArgs, point, relationship, text,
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

fn posts_before_read(args: ReadHookArgs) -> Option<Document> {
    Some(args.doc)
}
