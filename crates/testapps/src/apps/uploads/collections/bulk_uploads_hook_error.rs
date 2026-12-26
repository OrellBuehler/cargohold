use cargohold::{
    BeforeChangeArgs, Collection, CollectionAdmin, Document, Error, Result, Upload, checkbox,
    http::StatusCode,
    js::{Js, Prop},
    text,
};

pub fn bulk_uploads_hook_error_collection() -> Collection {
    Collection::new("bulk-uploads-hook-error")
        .upload(Upload::new().static_dir("media"))
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title"))
        .field(checkbox("shouldFail"))
        .before_change(bulk_uploads_hook_error_before_change)
        .versions(false)
}

fn bulk_uploads_hook_error_before_change(args: BeforeChangeArgs) -> Result<Option<Document>> {
    if args.data.prop("shouldFail").is_truthy() {
        return Err(Error::api(
            "Simulated hook error in beforeChange",
            StatusCode::UNPROCESSABLE_ENTITY,
        ));
    }
    Ok(Some(args.data))
}
