use cargohold::{
    AfterChangeArgs, Collection, CollectionAdmin, Document, Error, Result, relationship, text,
};

pub fn registrations() -> Collection {
    Collection::new("registrations")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title"))
        .field(relationship("post", "posts").required())
        .after_change(registrations_after_change)
}

// Not ported yet: trash/collections/Registrations/index.ts:29
//
// async ({ data, doc, req }) => {
//   const postID = data?.post
//
//   if (postID) {
//     await req.payload
//       .findByID({ id: postID, collection: postsSlug, req, overrideAccess: true })
//       .catch(() => null)
//   }
//
//   return doc
// }
fn registrations_after_change(_: AfterChangeArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented(
        "trash/collections/Registrations/index.ts:29",
    ))
}
