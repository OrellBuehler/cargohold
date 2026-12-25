use cargohold::{
    BeforeValidateArgs, Collection, CollectionAdmin, CollectionVersions, Document, Error, Result,
    ValidateArgs, Validity, group, js::Js, text,
};

fn validate_submitted_nested_value(args: ValidateArgs) -> Validity {
    if args.value.is_undefined()
        || args.value.type_of() == "string" && args.value.length().to_number() > 0.0
    {
        Validity::Valid
    } else {
        Validity::from("Enter a value")
    }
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
