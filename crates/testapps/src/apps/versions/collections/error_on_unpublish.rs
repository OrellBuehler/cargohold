use cargohold::{
    BeforeValidateArgs, Collection, CollectionAdmin, CollectionVersions, Error, Result,
    ValidateArgs, Validity, group,
    js::{Js, Prop},
    text,
};
use http::StatusCode;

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

fn error_on_unpublish_before_validate(args: BeforeValidateArgs) -> Result<()> {
    let query = args.req.uri.query().unwrap_or_default();
    if args.data.prop("_status").is("draft")
        && args.original_doc.prop("_status").is("published")
        && query.contains("unpublishAllLocales=true")
    {
        return Err(Error::api(
            "Custom error on unpublish",
            StatusCode::BAD_REQUEST,
        ));
    }
    Ok(())
}
