use std::fs;

use cargohold::{
    BeforeChangeArgs, Collection, CollectionAdmin, Document, Error, Function, Response, Result,
    Upload, UploadHandlerArgs, checkbox,
    http::StatusCode,
    js::{Js, Prop},
    text,
};
use http::{HeaderValue, header::CONTENT_TYPE};

pub fn client_upload_temp_file_collection() -> Collection {
    Collection::new("client-upload-temp-file")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title"))
        .field(checkbox("shouldFail"))
        .before_change(client_upload_temp_file_before_change)
        .upload(
            Upload::new()
                .disable_local_storage(true)
                .handlers([Function::<_, Option<Response>>::new(
                    client_upload_temp_file_handlers,
                )])
                .mime_types(["image/*"]),
        )
        .versions(false)
}

fn client_upload_temp_file_before_change(args: BeforeChangeArgs) -> Result<Option<Document>> {
    if args.data.prop("shouldFail").is_truthy() {
        return Err(Error::api(
            "Simulated hook error in beforeChange",
            StatusCode::UNPROCESSABLE_ENTITY,
        ));
    }
    Ok(Some(args.data))
}

fn client_upload_temp_file_handlers(_: UploadHandlerArgs) -> Result<Option<Response>> {
    let image = fs::read("image.png")?;
    let mut response = Response::new(image.into());
    response
        .headers_mut()
        .insert(CONTENT_TYPE, HeaderValue::from_static("image/png"));
    Ok(Some(response))
}
