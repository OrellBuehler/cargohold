use cargohold::{
    Collection, CollectionAdmin, Error, FieldHookArgs, FieldHookOutput, Result, relationship, text,
};

pub fn virtuals() -> Collection {
    Collection::new("virtuals")
        .admin(CollectionAdmin::new().use_as_title("virtualTitleFromPost"))
        .field(text("virtualTitleFromPost").virtual_path("post.title"))
        .field(text("textField"))
        .field(
            text("virtualText")
                .virtual_field()
                .after_read(virtual_text_after_read),
        )
        .field(relationship("post", "posts"))
        .versions(false)
}

// Not ported yet: admin/collections/Virtuals.ts:26
//
// ({ siblingData }) => {
//   return `${siblingData.textField || 'no textField value'}`
// }
fn virtual_text_after_read(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented("admin/collections/Virtuals.ts:26"))
}
