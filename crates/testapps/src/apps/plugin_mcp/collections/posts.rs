use cargohold::{
    Api, Collection, CollectionVersions, Document, FieldAdmin, ReadHookArgs, Value, js::Js, point,
    relationship, text,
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

fn posts_before_read(args: ReadHookArgs) -> Document {
    let ReadHookArgs { mut doc, req, .. } = args;
    if req.api != Api::Mcp {
        return doc;
    }
    let marked = |title: &str| Value::from(format!("{title} (MCP Hook Override)"));
    match doc.get_mut("title") {
        Some(Value::Object(title)) => {
            for (_, title) in title.iter_mut() {
                *title = marked(&title.to_text());
            }
        }
        Some(Value::String(title)) => {
            let title = marked(title);
            doc.insert("title".into(), title);
        }
        _ => {}
    }
    doc
}
