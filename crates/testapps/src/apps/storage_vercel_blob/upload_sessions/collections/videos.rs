use cargohold::{Access, AccessArgs, Collection, Error, Result, Upload, document, text};

pub fn videos() -> Collection {
    Collection::new("videos")
        .create_access(videos_create_access)
        .read_access(|_| true)
        .update_access(videos_update_access)
        .field(text("title").required())
        .upload(
            Upload::new().disable_local_storage(true).transfer(
                document! { "multipartThreshold": 6291456, "preferredSegmentSize": 5242880 },
            ),
        )
        .versions(false)
}

// Not ported yet: storage-vercel-blob/upload-sessions/collections/Videos.ts:8
//
// ({ req }) => Boolean(req.user)
fn videos_create_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "storage-vercel-blob/upload-sessions/collections/Videos.ts:8",
    ))
}

// Not ported yet: storage-vercel-blob/upload-sessions/collections/Videos.ts:10
//
// ({ req }) => Boolean(req.user)
fn videos_update_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "storage-vercel-blob/upload-sessions/collections/Videos.ts:10",
    ))
}
