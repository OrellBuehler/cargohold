use cargohold::{
    AccessArgs, BeforeChangeArgs, Collection, Document, Error, Result, Upload, document,
    js::{Header, Js},
    text,
};

pub fn videos() -> Collection {
    Collection::new("videos")
        .create_access(|args: AccessArgs| {
            args.req.user.is_some() && !args.req.headers.header("x-disallow-create").is("true")
        })
        .read_access(|_| true)
        .update_access(|args: AccessArgs| {
            args.req.user.is_some() && !args.req.headers.header("x-disallow-update").is("true")
        })
        .before_change(videos_before_change)
        .field(text("title").required())
        .upload(
            Upload::new().disable_local_storage(true).transfer(
                document! { "multipartThreshold": 6291456, "preferredSegmentSize": 5242880 },
            ),
        )
        .versions(false)
}

// Not ported yet: storage-s3/upload-sessions/collections/Videos.ts:15
//
// async ({ data }) => {
//   if (data?.title === slowSaveTitle) {
//     await waitWhileSaveIsHeld()
//   }
//
//   return data
// }
pub fn videos_before_change(_: BeforeChangeArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented(
        "storage-s3/upload-sessions/collections/Videos.ts:15",
    ))
}
