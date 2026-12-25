use cargohold::{
    Access, AccessArgs, Collection, CollectionAdmin, Error, Result, relationship, text,
};

pub fn text_collection() -> Collection {
    Collection::new("text")
        .read_access(text_read_access)
        .admin(CollectionAdmin::new().use_as_title("text"))
        .field(text("text").required())
        .field(relationship("owner", "users"))
        .versions(false)
}

// Not ported yet: versions/collections/Text.ts:8
//
// ({ req: { user } }) => {
//   if (!user) {
//     return false
//   }
//
//   return {
//     or: [
//       {
//         owner: {
//           equals: user.id,
//         },
//       },
//       {
//         owner: {
//           exists: false,
//         },
//       },
//     ],
//   }
// }
fn text_read_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("versions/collections/Text.ts:8"))
}
