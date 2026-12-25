use cargohold::{
    Access, AccessArgs, BeforeChangeArgs, Collection, Document, Error, Result, Upload, document,
    text,
};

pub fn videos() -> Collection {
    Collection::new("videos")
        .create_access(videos_create_access)
        .read_access(|_| true)
        .update_access(videos_update_access)
        .before_change(videos_before_change)
        .field(text("title").required())
        .upload(
            Upload::new().disable_local_storage(true).transfer(
                document! { "multipartThreshold": 6291456, "preferredSegmentSize": 5242880 },
            ),
        )
        .versions(false)
}

// Not ported yet: storage-s3/upload-sessions/collections/Videos.ts:9
//
// ({ req }) => Boolean(req.user) && req.headers.get('x-disallow-create') !== 'true'
pub fn videos_create_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "storage-s3/upload-sessions/collections/Videos.ts:9",
    ))
}

// Not ported yet: storage-s3/upload-sessions/collections/Videos.ts:11
//
// ({ req }) => Boolean(req.user) && req.headers.get('x-disallow-update') !== 'true'
pub fn videos_update_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "storage-s3/upload-sessions/collections/Videos.ts:11",
    ))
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
