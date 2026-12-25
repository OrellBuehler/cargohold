use cargohold::{
    BeforeValidateArgs, Collection, CollectionAdmin, CollectionVersions, Document, Error, Result,
    ValidateArgs, Validity, group, text,
};

// Not ported yet: versions/collections/ErrorOnUnpublish.ts:5
//
// (value) =>
// typeof value === 'undefined' || (typeof value === 'string' && value.length > 0)
//   ? true
//   : 'Enter a value'
fn validate_submitted_nested_value(_: ValidateArgs) -> Result<Validity> {
    Err(Error::not_implemented(
        "versions/collections/ErrorOnUnpublish.ts:5",
    ))
}

pub fn error_on_unpublish() -> Collection {
    Collection::new("error-on-unpublish")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title").required())
        .field(group("group").field(text("textInGroup").validate(validate_submitted_nested_value)))
        .versions(CollectionVersions::new().drafts(true))
        .before_validate(error_on_unpublish_before_validate)
}

// Not ported yet: versions/collections/ErrorOnUnpublish.ts:38
//
// ({ data, originalDoc, req }) => {
//   const unpublishAllLocales = req.url?.includes('unpublishAllLocales=true')
//
//   if (
//     data?._status === 'draft' &&
//     originalDoc?._status === 'published' &&
//     unpublishAllLocales
//   ) {
//     throw new APIError('Custom error on unpublish', 400, {}, true)
//   }
// }
fn error_on_unpublish_before_validate(_: BeforeValidateArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented(
        "versions/collections/ErrorOnUnpublish.ts:38",
    ))
}
