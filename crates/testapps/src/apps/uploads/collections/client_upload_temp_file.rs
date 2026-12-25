use cargohold::{
    BeforeChangeArgs, Collection, CollectionAdmin, Document, Error, Function, Response, Result,
    Upload, UploadHandlerArgs, checkbox, text,
};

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

// Not ported yet: uploads/collections/ClientUploadTempFile/index.ts:37
//
// ({ data }) => {
//   if (data?.shouldFail) {
//     throw new APIError('Simulated hook error in beforeChange', 422, undefined, true)
//   }
//   return data
// }
fn client_upload_temp_file_before_change(_: BeforeChangeArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented(
        "uploads/collections/ClientUploadTempFile/index.ts:37",
    ))
}

// Not ported yet: uploads/collections/ClientUploadTempFile/index.ts:48
//
// async () => {
//   const buffer = await fs.readFile(path.resolve(dirname, '../../image.png'))
//   return new Response(buffer, {
//     headers: { 'Content-Type': 'image/png' },
//     status: 200,
//   })
// }
fn client_upload_temp_file_handlers(_: UploadHandlerArgs) -> Result<Option<Response>> {
    Err(Error::not_implemented(
        "uploads/collections/ClientUploadTempFile/index.ts:48",
    ))
}
