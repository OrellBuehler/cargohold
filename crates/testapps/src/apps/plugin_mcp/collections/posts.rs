use cargohold::{
    Collection, CollectionVersions, Document, Error, FieldAdmin, ReadHookArgs, Result, point,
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

// Not ported yet: plugin-mcp/collections/Posts.ts:50
//
// ({ doc, req }) => {
//   if (req.payloadAPI === 'MCP') {
//     // Handle both localized (object) and non-localized (string) title
//     if (typeof doc.title === 'object' && doc.title !== null) {
//       // Localized field - update all locale values
//       Object.keys(doc.title).forEach((locale) => {
//         doc.title[locale] = `${doc.title[locale]} (MCP Hook Override)`
//       })
//     } else if (typeof doc.title === 'string') {
//       // Non-localized field
//       doc.title = `${doc.title} (MCP Hook Override)`
//     }
//   }
//   return doc
// }
fn posts_before_read(_: ReadHookArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented("plugin-mcp/collections/Posts.ts:50"))
}
