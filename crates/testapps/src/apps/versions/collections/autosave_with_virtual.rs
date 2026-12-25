use cargohold::{
    Autosave, BeforeValidateArgs, Collection, CollectionAdmin, CollectionVersions, Document,
    Drafts, Error, Field, FieldAdmin, FieldHookArgs, FieldHookOutput, Result, array, text,
};

// Not ported yet: versions/collections/AutosaveWithVirtual.ts:5
//
// ({ siblingData }) => {
//   const { title } = siblingData
//
//   return typeof title === 'string' && title ? `derived:${title}` : ''
// }
fn derive_from_title(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "versions/collections/AutosaveWithVirtual.ts:5",
    ))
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

// Not ported yet: versions/collections/AutosaveWithVirtual.ts:57
//
// ({ data }) => {
//   if (data?.editableTitle) {
//     data.title = data.editableTitle
//     delete data.editableTitle
//   }
//
//   return data
// }
fn autosave_with_virtual_posts_before_validate(_: BeforeValidateArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented(
        "versions/collections/AutosaveWithVirtual.ts:57",
    ))
}
